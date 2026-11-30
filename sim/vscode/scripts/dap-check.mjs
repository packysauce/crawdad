// The debugger's harness: a real DAP conversation with no editor in the way.
//
// The adapter is a class in this process that speaks DAP over two streams, so it can be driven
// from Node exactly as VS Code drives it — initialize, launch, break, inspect, step, continue,
// disconnect. That covers the parts a screenshot cannot: that a stop is a stop, that a frame
// points at the instruction, and that the registers are the machine's.
//
//   node scripts/dap-check.mjs

import assert from "node:assert/strict";
import { PassThrough } from "node:stream";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const extension = join(here, "..");
const root = join(extension, "..", "..");

const { CrawdadSession } = await import(join(extension, "out", "debug.js"));

// --- transport ------------------------------------------------------------------------------
let sequence = 0;
const inbox = [];
const frames = new PassThrough();

// DAP is framed by *bytes*, and the variables carry a middle dot, so the buffer stays a Buffer:
// slicing a decoded string by a byte count silently eats the next frame.
let buffer = Buffer.alloc(0);
frames.on("data", (chunk) => {
  buffer = Buffer.concat([buffer, chunk]);
  for (;;) {
    const header = buffer.indexOf("\r\n\r\n");
    if (header < 0) return;
    const length = Number(/Content-Length: (\d+)/.exec(buffer.subarray(0, header).toString("utf8"))[1]);
    const start = header + 4;
    if (buffer.length < start + length) return;
    inbox.push(JSON.parse(buffer.subarray(start, start + length).toString("utf8")));
    buffer = buffer.subarray(start + length);
  }
});

const input = new PassThrough();
const seen = [];
let reports = [];

const session = new CrawdadSession({
  root,
  log: (message) => seen.push(message),
  report: (update) => reports.push(update),
});
session.start(input, frames);

function send(command, args) {
  const message = JSON.stringify({ seq: ++sequence, type: "request", command, arguments: args });
  input.write(`Content-Length: ${Buffer.byteLength(message)}\r\n\r\n${message}`);
}

/** Wait for a message of a kind, or fail with what did arrive. */
async function expect(predicate, what) {
  for (let i = 0; i < 400; i++) {
    const at = inbox.findIndex(predicate);
    if (at >= 0) {
      return inbox.splice(at, 1)[0];
    }
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  throw new Error(`no ${what}; saw ${JSON.stringify(inbox.map((m) => m.event ?? m.command))}`);
}

const response = (command) => expect((m) => m.type === "response" && m.command === command, `response to ${command}`);
const event = (name) => expect((m) => m.type === "event" && m.event === name, `${name} event`);

// --- the conversation -----------------------------------------------------------------------
// `pathFormat` is not optional: the adapter library rejects an initialize without it, and VS
// Code always sends "path". A harness that guesses here tests a request the editor never makes.
send("initialize", {
  adapterID: "crawdad",
  linesStartAt1: true,
  columnsStartAt1: true,
  pathFormat: "path",
});
const initialize = await response("initialize");
assert.equal(initialize.success, true, initialize.message);
assert.equal(initialize.body.supportsConfigurationDoneRequest, true);
assert.equal(initialize.body.supportsInstructionBreakpoints, true);
await event("initialized");

send("launch", { stopOnEntry: true });
await response("launch");
const entry = await event("stopped");
assert.equal(entry.body.reason, "entry");

send("threads");
const threads = await response("threads");
assert.equal(threads.body.threads[0].name, "crawdad");

send("stackTrace", { threadId: 1 });
const stack = await response("stackTrace");
assert.match(stack.body.stackFrames[0].name, /^0x00000000\s+lui x1, 0x80000$/);
assert.equal(stack.body.stackFrames[0].instructionPointerReference, "0x00000000");

send("scopes", { frameId: 1 });
const scopes = await response("scopes");
assert.deepEqual(
  scopes.body.scopes.map((scope) => scope.name),
  ["Core", "Registers"],
);
const registersScope = scopes.body.scopes.find((scope) => scope.name === "Registers");

send("variables", { variablesReference: registersScope.variablesReference });
const registers = await response("variables");
assert.equal(registers.body.variables.length, 32, "x0..x31");
assert.equal(registers.body.variables[0].value, "0x00000000", "x0 is zero");

send("evaluate", { expression: "mem[0x0]", frameId: 1, context: "repl" });
const peek = await response("evaluate");
assert.equal(peek.body.result, "0x800000b7", "the first instruction word");

// One instruction: the frame moves, and the report hook fires so the trace window can draw.
send("next", { threadId: 1 });
await response("next");
const stepped = await event("stopped");
assert.equal(stepped.body.reason, "step");
assert.ok(reports.length >= 2, "the trace window is told about every stop");
assert.equal(reports.at(-1).state.pc, 4);

// Continue to the halt: the ROM writes `Hi\n` and stops with zero.
send("continue", { threadId: 1 });
await response("continue");
const exit = await event("stopped");
assert.equal(exit.body.reason, "exited");
const final = reports.at(-1).state;
assert.equal(final.console, "Hi\n");
assert.equal(final.halted, 0);
assert.ok(final.trap === null);
assert.ok(reports.at(-1).steps.length >= 9, "the trace carries the run");

send("disconnect", {});
await response("disconnect");
await event("terminated");

console.log(`dap checks: ok (${seen.length} engine lines, ${reports.length} reports)`);
process.exit(0);
