// The debugger's harness: a real DAP conversation with no editor in the way.
//
// The adapter is a class in this process that speaks DAP over two streams, so it can be driven
// from Node exactly as VS Code drives it — initialize, launch, break, inspect, step, read memory,
// disassemble, continue, restart, disconnect. That covers the parts a screenshot cannot: that a
// stop is a stop, that a frame points at the instruction, that the registers are the machine's,
// and that the device registers come from the table rather than from a list in this file.
//
//   node scripts/dap-check.mjs

import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { PassThrough } from "node:stream";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const run = promisify(execFile);
const here = dirname(fileURLToPath(import.meta.url));
const extension = join(here, "..");
const root = join(extension, "..", "..");

const { CrawdadSession } = await import(join(extension, "out", "debug.js"));
const { watchesOf } = await import(join(extension, "out", "workbench.js"));

// The device registers the adapter watches come from the table, the same call the extension makes.
const { stdout: modelJson } = await run(
  "cargo",
  ["run", "--quiet", "--manifest-path", join(root, "riscv", "soc", "Cargo.toml"), "--", "--json"],
  { cwd: root, env: { ...process.env, CARGO_TARGET_DIR: join(root, "riscv", "build", "soc") } },
);
const watches = watchesOf(JSON.parse(modelJson));
assert.deepEqual(
  watches.map((watch) => `${watch.region}.${watch.name}`),
  ["timer.mtime", "timer.mtimecmp"],
  "the table declares two readable device registers",
);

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
  watches,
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
assert.equal(initialize.body.supportsReadMemoryRequest, true);
assert.equal(initialize.body.supportsDisassembleRequest, true);
assert.equal(initialize.body.supportsRestartRequest, true);
assert.equal(initialize.body.supportsSetVariable, true);
assert.equal(initialize.body.supportsSteppingGranularity, true);
assert.equal(initialize.body.supportsExceptionInfoRequest, true);
await event("initialized");

send("launch", { stopOnEntry: true });
await response("launch");
const entry = await event("stopped");
assert.equal(entry.body.reason, "entry");

// The console says what it accepts, and then one line per stop.
const banner = await expect(
  (m) => m.event === "output" && m.body.output.startsWith("Crawdad:"),
  "the console banner",
);
assert.ok(banner.body.output.includes("mem["), banner.body.output);
const entryLine = await expect(
  (m) => m.event === "output" && m.body.output.includes("0x00000000"),
  "the entry stop line",
);
assert.ok(entryLine.body.output.includes("retired"), entryLine.body.output);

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
  ["Core", "Registers", "Devices"],
);
const registersScope = scopes.body.scopes.find((scope) => scope.name === "Registers");
const devicesScope = scopes.body.scopes.find((scope) => scope.name === "Devices");

send("variables", { variablesReference: registersScope.variablesReference });
const registers = await response("variables");
assert.equal(registers.body.variables.length, 32, "x0..x31");
assert.equal(registers.body.variables[0].name, "x0 · zero", "the ABI name is in the pane");
assert.equal(registers.body.variables[0].value, "0x00000000", "x0 is zero");

send("variables", { variablesReference: devicesScope.variablesReference });
const devices = await response("variables");
assert.deepEqual(
  devices.body.variables.map((variable) => variable.name),
  ["timer · mtime", "timer · mtimecmp"],
);
assert.equal(devices.body.variables[0].value, "0x0000000000000000", "64 bits, at reset");

// A device register by name, so the Watch pane reads the machine and not a copy of it.
send("evaluate", { expression: "help", frameId: 1, context: "repl" });
const help = await response("evaluate");
assert.ok(help.body.result.includes("mem["), help.body.result);

send("evaluate", { expression: "regs", frameId: 1, context: "repl" });
const regs = await response("evaluate");
assert.ok(regs.body.result.includes("x31="), regs.body.result);
assert.equal(regs.body.result.split("\n").length, 8, "four registers a row");

send("evaluate", { expression: "disasm 2", frameId: 1, context: "repl" });
const lines = await response("evaluate");
assert.equal(lines.body.result.split("\n").length, 2);
assert.ok(lines.body.result.startsWith("0x00000000"), lines.body.result);

send("evaluate", { expression: "mtime", frameId: 1, context: "repl" });
const mtime = await response("evaluate");
assert.equal(mtime.body.result, "0x0000000000000000", "64 bits, at reset");

// The variables pane writes, and x0 is not a register.
send("setVariable", { variablesReference: registersScope.variablesReference, name: "x5 · t0", value: "0x2a" });
const wrote = await response("setVariable");
assert.equal(wrote.success, true, wrote.message);
assert.equal(wrote.body.value, "0x0000002a");
send("variables", { variablesReference: registersScope.variablesReference });
const after = await response("variables");
assert.equal(after.body.variables[5].value, "0x0000002a", "the machine took the write");

// Not trapping, so there is nothing to describe.
send("exceptionInfo", { threadId: 1 });
const noTrap = await response("exceptionInfo");
assert.equal(noTrap.success, false, "a running machine has no exception to describe");

send("evaluate", { expression: "mem[0x0]", frameId: 1, context: "repl" });
const peek = await response("evaluate");
assert.equal(peek.body.result, "0x800000b7", "the first instruction word");

// The hex viewer's request: the bus answers words, the adapter cuts them into the byte range.
send("readMemory", { memoryReference: "0x0", count: 8, offset: 0 });
const memory = await response("readMemory");
assert.equal(memory.body.address, "0x0");
const bytes = Buffer.from(memory.body.data, "base64");
assert.equal(bytes.length, 8);
assert.equal(bytes.readUInt32LE(0), 0x800000b7, "the first word, little endian");

// The disassembly view's request, decoded by the table's own decoder.
send("disassemble", { memoryReference: "0x00000000", instructionCount: 2 });
const window = await response("disassemble");
assert.equal(window.body.instructions.length, 2);
assert.equal(window.body.instructions[0].address, "0x00000000");
assert.equal(window.body.instructions[0].instruction, "lui x1, 0x80000");
assert.equal(window.body.instructions[0].instructionBytes, "800000b7");
assert.equal(window.body.instructions[1].address, "0x00000004");

// One instruction: the frame moves, and the report hook fires so the windows can draw.
send("next", { threadId: 1 });
await response("next");
const stepped = await event("stopped");
assert.equal(stepped.body.reason, "step");
assert.ok(reports.length >= 2, "the windows are told about every stop");
assert.equal(reports.at(-1).state.pc, 4);
const steppedLine = await expect(
  (m) => m.event === "output" && m.body.output.includes("0x00000004"),
  "the stop line for the new pc",
);
assert.ok(steppedLine.body.output.includes("retired"), steppedLine.body.output);
assert.ok(reports.at(-1).changed.includes(1), "x1 changed: that is what the last step wrote");
assert.equal(reports.at(-1).code[0].addrHex, "0x00000004", "the code window starts at the pc");

// Continue to the halt: the ROM writes `Hi\n` and stops with zero.
send("continue", { threadId: 1 });
await response("continue");
// The program\x27s console writes come out as output, and the halt is an exit with a code.
const printed = await expect(
  (m) => m.event === "output" && m.body.output.includes("Hi"),
  "the program\x27s own output",
);
assert.equal(printed.body.category, "console");
const exited = await event("exited");
assert.equal(exited.body.exitCode, 0);
const exit = await event("stopped");
assert.equal(exit.body.reason, "exited");
const final = reports.at(-1);
assert.equal(final.state.console, "Hi\n");
assert.equal(final.state.halted, 0);
assert.ok(final.state.trap === null);
assert.ok(final.steps.length >= 9, "the trace carries the run");
assert.ok(final.changed.includes(1), "the run loaded the exit address into x1");
assert.notEqual(final.devices[0].hex, "0x0000000000000000", "mtime advanced with the run");

// Restart puts the machine back at the reset vector without a new session.
send("restart");
await response("restart");
const restarted = await event("stopped");
assert.equal(restarted.body.reason, "restart");
assert.equal(reports.at(-1).state.pc, 0);
assert.equal(reports.at(-1).state.console, "");

send("disconnect", {});
await response("disconnect");
await event("terminated");

console.log(`dap checks: ok (${seen.length} engine lines, ${reports.length} reports)`);
process.exit(0);
