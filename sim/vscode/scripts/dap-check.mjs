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
const { Engine } = await import(join(extension, "out", "engine.js"));
const { registerLabel, watchLabel, watchesOf } = await import(
  join(extension, "out", "workbench.js")
);

// Every expectation below is a *relation*: the model's declarations, or two views of the same
// machine agreeing with each other. Nothing here spells a device name, an address or an
// instruction, because those are the table's to say — and a harness that repeats them is a second
// place they can be wrong.
const { stdout: modelJson } = await run(
  "cargo",
  ["run", "--quiet", "--manifest-path", join(root, "riscv", "soc", "Cargo.toml"), "--", "--json"],
  { cwd: root, env: { ...process.env, CARGO_TARGET_DIR: join(root, "riscv", "build", "soc") } },
);
const model = JSON.parse(modelJson);
const watches = watchesOf(model);
assert.ok(watches.length > 0, "the model declares device registers to watch");
assert.deepEqual(
  watches,
  model.regions
    .filter((region) => region.live && region.kind === "mmio")
    .flatMap((region) =>
      region.registers.map((register) => ({
        region: region.name,
        name: register.name,
        address: register.address,
        addressHex: register.addressHex,
        width: register.width,
      })),
    ),
  "the watches are the model's readable registers, taken straight from it",
);

// --- transport ------------------------------------------------------------------------------
let sequence = 0;
const inbox = [];
/** Every message that arrived, kept when `expect` consumes one from the inbox. */
const transcript = [];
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
    const message = JSON.parse(buffer.subarray(start, start + length).toString("utf8"));
    transcript.push(message);
    inbox.push(message);
    buffer = buffer.subarray(start + length);
  }
});

let input = new PassThrough();
const seen = [];
let reports = [];

const session = new CrawdadSession({
  root,
  log: (message) => seen.push(message),
  report: (update) => reports.push(update),
  watches,
  image: model.image,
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

send("launch", { stopOnEntry: true, protectionBackend: "recording" });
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
const frame = stack.body.stackFrames[0];
assert.equal(frame.instructionPointerReference, reports.at(-1).state.pcHex);
assert.ok(
  frame.name.includes(reports.at(-1).state.instr),
  `the frame names the instruction the report is on: ${frame.name}`,
);

send("scopes", { frameId: 1 });
const scopes = await response("scopes");
assert.deepEqual(
  scopes.body.scopes.map((scope) => scope.name),
  ["Core", "Registers", "Devices", "Protection"],
);
const registersScope = scopes.body.scopes.find((scope) => scope.name === "Registers");
const devicesScope = scopes.body.scopes.find((scope) => scope.name === "Devices");
const protectionScope = scopes.body.scopes.find((scope) => scope.name === "Protection");

send("variables", { variablesReference: protectionScope.variablesReference });
const protection = await response("variables");
assert.equal(protection.body.variables.find((variable) => variable.name === "backend").value, "recording");
assert.equal(protection.body.variables.find((variable) => variable.name === "backend enforcement").value, "not-installed");
assert.ok(protection.body.variables.some((variable) => variable.name.includes("requested")));
assert.ok(protection.body.variables.some((variable) => variable.name.includes("recorded")));

send("variables", { variablesReference: registersScope.variablesReference });
const registers = await response("variables");
assert.equal(registers.body.variables.length, 32, "x0..x31");
assert.equal(registers.body.variables[0].name, registerLabel(0), "the ABI name is in the pane");
assert.equal(registers.body.variables[0].value, "0x00000000", "x0 is zero");

send("variables", { variablesReference: devicesScope.variablesReference });
const devices = await response("variables");
assert.deepEqual(
  devices.body.variables.map((variable) => variable.name),
  watches.map(watchLabel),
  "one variable per watch, named by the pane's own rule",
);
assert.equal(devices.body.variables[0].value.length, 18, "a 64-bit register, at reset");
assert.ok(devices.body.variables[0].value.endsWith("0"), "and zero before anything ran");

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

// A device register by the name the table gave it, so the pane reads the machine and no copy.
send("evaluate", { expression: watches[0].name, frameId: 1, context: "repl" });
const mtime = await response("evaluate");
assert.equal(mtime.body.result.length, 18, "a 64-bit register");

send("evaluate", { expression: watches[0].name, frameId: 1, context: "repl" });
assert.equal((await response("evaluate")).body.result.length, 18, "and it is stable");

// The variables pane writes, and x0 is not a register.
send("setVariable", { variablesReference: registersScope.variablesReference, name: registerLabel(5), value: "0x2a" });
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

// The hex viewer's request: the bus answers words, the adapter cuts them into the byte range.
send("readMemory", { memoryReference: "0x0", count: 8, offset: 0 });
const memory = await response("readMemory");
assert.equal(memory.body.address, "0x0");
const bytes = Buffer.from(memory.body.data, "base64");
assert.equal(bytes.length, 8);
// The two views of the same word — the REPL and the hex viewer — must be the same word.
const first = bytes.readUInt32LE(0);
assert.equal(peek.body.result, `0x${first.toString(16).padStart(8, "0")}`);

// The disassembly view's request, decoded by the table's own decoder.
send("disassemble", { memoryReference: "0x00000000", instructionCount: 2 });
const window = await response("disassemble");
assert.equal(window.body.instructions.length, 2);
assert.equal(window.body.instructions[0].address, reports.at(-1).state.pcHex);
assert.equal(
  window.body.instructions[0].instruction,
  reports.at(-1).state.instr,
  "the window and the stop line read the same word the same way",
);
assert.equal(
  window.body.instructions[0].instructionBytes,
  first.toString(16).padStart(8, "0"),
  "and the bytes are the word the memory holds",
);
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
assert.ok(
  reports.at(-1).changed.every((index) => Number.isInteger(index) && index >= 0 && index < 32),
  "the changed registers are register numbers",
);
assert.equal(reports.at(-1).code[0].addrHex, "0x00000004", "the code window starts at the pc");

// Continue to the halt: whatever image is in the RAM runs to its exit device.
//
// A continue is *budgeted* — it reports back after `budget` instructions instead of running a
// program forever — so reaching the end may take more than one, which is exactly what a person
// pressing Continue twice does. The kernel renders a text screen before it exits, so this is no
// longer one window: the harness drives until the machine says it left, and says how many
// windows it took.
send("continue", { threadId: 1 });
await response("continue");
let windows = 1;
let exit;
for (;;) {
  const stopped = await event("stopped");
  if (stopped.body.reason === "exited") {
    exit = stopped;
    break;
  }
  // A budgeted continue reports the machine back at the stop it reached; anything other than
  // "still running" is a failure to explain, and a trap is the one worth naming.
  assert.notEqual(stopped.body.reason, "exception", "the image trapped instead of exiting");
  windows += 1;
  assert.ok(windows < 100, "the image never reached its exit device");
  send("continue", { threadId: 1 });
  await response("continue");
}
// The program's console writes come out as output, and the halt is an exit with a code.
const printed = await expect(
  (m) => m.event === "output" && m.body.category === "stdout" && m.body.output.length > 0,
  "the program's own output",
);
const exited = await event("exited");
assert.equal(exited.body.exitCode, 0);
assert.equal(exit.body.reason, "exited");
const final = reports.at(-1);
// The console the debugger printed is the console the machine holds — one fact, two views.
const consoleEvents = transcript
  .filter((m) => m.event === "output" && m.body.category === "stdout")
  .map((m) => m.body.output)
  .join("");
assert.equal(final.state.console, consoleEvents, "output and state agree");
assert.ok(final.state.console.length > 0, "the image said something");
const consoleLines = final.state.console.trimEnd().split("\n");
const foreground = consoleLines.filter((line) => line !== "tick");
assert.deepEqual(foreground.slice(0, 6), ["Hi", "beat", "Hi", "Hi", "beat", "beat"]);
assert.equal(foreground.length, 7, "heartbeat output does not split a foreground line");
assert.match(foreground[6], /^ran \d+ edges, \d+ polls$/);
assert.ok(consoleLines.filter((line) => line === "tick").length >= 3, "timer interrupts reach the console");
assert.ok(final.state.console.endsWith("\n"), "the last console line is complete");
assert.equal(final.state.halted, exited.body.exitCode, "the exit event is the machine's halt");
assert.ok(final.state.trap === null);
assert.ok(final.steps.length > 0, "the trace carries the run");
assert.ok(
  final.devices.some((device) => !/^0x0+$/.test(device.hex)),
  "a device register moved while the run happened",
);

// Restart puts the machine back at the reset vector without a new session.
send("restart");
await response("restart");
const restarted = await event("stopped");
assert.equal(restarted.body.reason, "restart");
assert.equal(reports.at(-1).state.pc, 0);
assert.equal(reports.at(-1).state.console, "");

send("evaluate", { expression: "protection pocket-pmp-sim", context: "repl" });
assert.equal((await response("evaluate")).success, true);
send("variables", { variablesReference: protectionScope.variablesReference });
const pocket = await response("variables");
assert.equal(pocket.body.variables.find((variable) => variable.name === "backend enforcement").value, "simulator");
assert.equal(pocket.body.variables.find((variable) => variable.name === "effective areas complete").value, "no");
assert.equal(pocket.body.variables.find((variable) => variable.name === "error").value, "UnrepresentableRights");
assert.ok(pocket.body.variables.some((variable) => variable.name.startsWith("effective at install")));
send("restart");
await response("restart");
await event("stopped");
send("variables", { variablesReference: protectionScope.variablesReference });
assert.equal((await response("variables")).body.variables.find((variable) => variable.name === "backend").value, "not-installed");

send("evaluate", { expression: "protection unsupported", context: "repl" });
assert.equal((await response("evaluate")).success, true);
send("variables", { variablesReference: protectionScope.variablesReference });
const unsupported = await response("variables");
assert.equal(unsupported.body.variables.find((variable) => variable.name === "availability").value, "unsupported");
assert.equal(unsupported.body.variables.find((variable) => variable.name === "effective areas").value, "not available");

send("evaluate", { expression: "pmp config 999 0", context: "repl" });
assert.equal((await response("evaluate")).success, false, "invalid PMP indices are reported");
for (const expression of ["pmp address 0 0", "pmp config 0 0x90"]) {
  send("evaluate", { expression, context: "repl" });
  assert.equal((await response("evaluate")).success, true, expression);
}
send("next", { threadId: 1 });
assert.equal((await response("next")).success, true);
assert.equal((await event("stopped")).body.reason, "exception");
send("variables", { variablesReference: protectionScope.variablesReference });
const fault = await response("variables");
assert.match(fault.body.variables.find((variable) => variable.name === "fault").value, /execute .*cause 1/);
send("exceptionInfo", { threadId: 1 });
assert.match((await response("exceptionInfo")).body.description, /InstructionAccessFault/);

send("disconnect", {});
await response("disconnect");
await event("terminated");

// Exercise an older or incomplete engine response through the actual DAP session.
const originalReset = Engine.prototype.reset;
Engine.prototype.reset = async function () {
  const state = await originalReset.call(this);
  state.fault = { address: null };
  state.protection = { requested: null, pmp: { entries: [{ config: null }] }, failureEffect: "possibly-partial", failureObserved: null };
  return state;
};
input = new PassThrough();
const incomplete = new CrawdadSession({
  root,
  log: (message) => seen.push(message),
  report: (update) => reports.push(update),
  watches,
  image: model.image,
});
incomplete.start(input, frames);
send("initialize", { adapterID: "crawdad", pathFormat: "path", linesStartAt1: true, columnsStartAt1: true });
assert.equal((await response("initialize")).success, true);
await event("initialized");
send("launch", { stopOnEntry: true });
assert.equal((await response("launch")).success, true);
await event("stopped");
send("variables", { variablesReference: protectionScope.variablesReference });
const unknown = await response("variables");
assert.equal(unknown.body.variables.find((variable) => variable.name === "backend").value, "unknown");
assert.equal(unknown.body.variables.find((variable) => variable.name === "requested areas").value, "unknown");
assert.match(unknown.body.variables.find((variable) => variable.name === "fault").value, /unknown/);
assert.match(unknown.body.variables.find((variable) => variable.name === "simulator PMP unknown").value, /unknown/);
assert.equal(unknown.body.variables.find((variable) => variable.name === "failure observed").value, "unknown");
send("disconnect", {});
await response("disconnect");
await event("terminated");
Engine.prototype.reset = originalReset;

console.log(`dap checks: ok (${seen.length} engine lines, ${reports.length} reports)`);
process.exit(0);
