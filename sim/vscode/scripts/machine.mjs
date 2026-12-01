// Render the machine window outside VS Code, from a real run of the engine.
//
// The payload is the same one the adapter builds on every stop: the state, the code at the pc,
// the device registers the table declares, and the registers the last few instructions changed.
// So this script drives `sim/dap` the way the adapter does and hands the answer to the same
// payload builder, the same stylesheet and the same app.
//
//   node scripts/machine.mjs            # -> preview-machine.html
//   node scripts/machine.mjs --dark     # with a dark editor palette stubbed in

import { spawn } from "node:child_process";
import { readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { execFile } from "node:child_process";

import { withPalette } from "./palette.mjs";

const run = promisify(execFile);
const here = dirname(fileURLToPath(import.meta.url));
const extension = join(here, "..");
const root = join(extension, "..", "..");
const dark = process.argv.includes("--dark");

await run("npx", ["tsc", "-p", "tsconfig.json"], { cwd: extension });
await run("npx", ["tsc", "-p", "tsconfig.machine.json"], { cwd: extension });

const { webviewDocument, nonce } = await import(join(extension, "out", "webview.js"));
const { machinePayload } = await import(join(extension, "out", "workbench.js"));

// The engine answers one line per command, in order; the adapter relies on the same thing.
const engine = spawn("cargo", [
  "run",
  "--quiet",
  "--manifest-path",
  join(root, "sim", "dap", "Cargo.toml"),
  "--",
]);
const inbox = [];
let buffer = "";
let waiting;
engine.stdout.on("data", (chunk) => {
  buffer += chunk.toString("utf8");
  for (let at = buffer.indexOf("\n"); at >= 0; at = buffer.indexOf("\n")) {
    inbox.push(buffer.slice(0, at));
    buffer = buffer.slice(at + 1);
  }
  while (waiting !== undefined && inbox.length > 0) {
    const take = waiting;
    waiting = undefined;
    take(JSON.parse(inbox.shift()));
  }
});

const ask = (command) =>
  new Promise((resolve) => {
    waiting = resolve;
    engine.stdin.write(`${command}\n`);
  });

const { stdout: modelJson } = await run(
  "cargo",
  ["run", "--quiet", "--manifest-path", join(root, "riscv", "soc", "Cargo.toml"), "--", "--json"],
  { cwd: root, env: { ...process.env, CARGO_TARGET_DIR: join(root, "riscv", "build", "soc") } },
);
const model = JSON.parse(modelJson);

const before = await ask("reset");
const state = await ask("run 6");
const { steps } = await ask("trace");
const code = (await ask(`disasm ${state.pcHex} 10`)).instructions;

const watches = model.regions
  .filter((region) => region.live && region.kind === "mmio")
  .flatMap((region) =>
    region.registers.map((register) => ({
      region: region.name,
      name: register.name,
      address: register.address,
      addressHex: register.addressHex,
      width: register.width,
    })),
  );

const devices = [];
for (const watch of watches) {
  const low = await ask(`mem ${watch.addressHex}`);
  let hex = low.wordHex;
  if (watch.width > 32) {
    const high = await ask(`mem 0x${(watch.address + 4).toString(16)}`);
    const value = (BigInt(high.word) << 32n) | BigInt(low.word);
    hex = `0x${value.toString(16).padStart(16, "0")}`;
  }
  devices.push({ ...watch, hex });
}

const changed = state.regs
  .map((value, index) => (before.regs[index] === value ? -1 : index))
  .filter((index) => index >= 0);

engine.stdin.end();

const stylesheet = await readFile(join(extension, "media", "machine.css"), "utf8");
const app = await readFile(join(extension, "out", "machine-app.js"), "utf8");
const payload = machinePayload(model, { state, steps, devices, code, changed });

const html = withPalette(
  webviewDocument(
    {
      model: JSON.stringify(payload),
      css: `${model.css}\n${stylesheet}`,
      app,
      entry: "crawdadMachine",
    },
    nonce(),
  ),
  dark,
);

const out = join(extension, dark ? "preview-machine-dark.html" : "preview-machine.html");
await writeFile(out, html);
console.log(`wrote ${out}`);
