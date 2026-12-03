// Compare the published WebAssembly engine with the native line protocol.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFile, readdir } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const site = resolve(root, "riscv/build/site");
const bytes = await readFile(resolve(site, "simulator.wasm"));
const { instance } = await WebAssembly.instantiate(bytes, {});
interface SimulatorExports extends WebAssembly.Exports {
  memory: WebAssembly.Memory;
  input_capacity(): number;
  input_ptr(): number;
  execute(length: number): number;
  output_ptr(): number;
  output_len(): number;
}
const wasm = instance.exports as SimulatorExports;
const encoder = new TextEncoder();
const decoder = new TextDecoder();
function command<T = unknown>(line: string): T {
  const input = encoder.encode(line);
  assert.ok(input.length <= wasm.input_capacity());
  const inputPtr = wasm.input_ptr();
  new Uint8Array(wasm.memory.buffer, inputPtr, input.length).set(input);
  assert.equal(wasm.execute(input.length), 1);
  const outputPtr = wasm.output_ptr();
  const length = wasm.output_len();
  return JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, outputPtr, length))) as T;
}
const commands = [
  "state",
  "run 100 0x4",
  "step",
  "set 5 0x2a",
  "mem 0x0",
  "disasm 0x0 4",
  "trace",
  "reset",
  "protection recording",
  "protection unsupported",
  "protection pocket-pmp-sim",
  "reset",
  "protection none",
  "pmp address 0 0",
  "pmp config 0 0x90",
  "step",
  "reset",
  "run 200000",
];
const native = execFileSync("cargo", ["run", "--quiet", "--manifest-path", "sim/dap/Cargo.toml"], {
  cwd: root,
  input: `${commands.join("\n")}\n`,
  encoding: "utf8",
})
  .trim()
  .split("\n")
  .map((line) => JSON.parse(line));
for (const [index, line] of commands.entries())
  assert.deepEqual(command(line), native[index], line);
const denied = native[commands.indexOf("step", commands.indexOf("pmp config 0 0x90"))];
assert.deepEqual(denied.fault, { access: "execute", address: 0, cause: 1, pc: 0 });
assert.equal(native[commands.indexOf("protection recording")].protection.availability, "recording");
assert.equal(native[commands.indexOf("protection unsupported")].protection.effective, null);
assert.equal(command<{ pc: number }>("reset").pc, 0);
assert.equal(wasm.execute(wasm.input_capacity() + 1), 0);
const index = await readFile(resolve(site, "index.html"), "utf8");
for (const name of ["debugger.html", "library.html", "14-zoom.html", "02-pipeline.html"]) {
  assert.ok(index.includes(`href="${name}"`), `${name} is missing from the index`);
  await readFile(resolve(site, name));
}
const library = await readFile(resolve(site, "library.html"), "utf8");
for (const name of ["report.html", "11-progress.html", "15-timeline.html", "CPU.html"]) {
  assert.ok(library.includes(`href="${name}"`), `${name} is missing from the library`);
  await readFile(resolve(site, name));
}
for (const name of await readdir(resolve(root, "docs"))) {
  if (!name.endsWith(".html") && (!name.endsWith(".md") || name.endsWith(".tmpl.md"))) continue;
  const target = name.replace(/\.md$/, ".html");
  assert.ok(library.includes(`href="${target}"`), `${name} is missing from the library`);
  const page = await readFile(resolve(site, target), "utf8");
  assert.ok(page.includes('class="document-guide"'), `${target} has no learning guide`);
  assert.ok(page.includes('href="library.html"'), `${target} cannot return to the library`);
  const next = /class="document-next"[\s\S]*?href="([^"]+)"/.exec(page)?.[1];
  assert.ok(next, `${target} has no next step`);
  await readFile(resolve(site, next));
}
for (const name of [
  "01-timing.html",
  "02-pipeline.html",
  "03-verification.html",
  "10-spade.html",
]) {
  const page = await readFile(resolve(site, name), "utf8");
  assert.match(page, /Historical|Hypothetical|Exploratory/, `${name} needs its provenance`);
}
const machine = await readFile(resolve(site, "09-machine.html"), "utf8");
const model = JSON.parse(await readFile(resolve(site, "model.json"), "utf8")) as {
  regions: { name: string; base: number; end: number; baseHex: string; requestedRights: string }[];
};
assert.deepEqual(
  native[0].protection.requested,
  model.regions.map((region) => ({
    name: region.name,
    base: region.base,
    size: region.end - region.base + 1,
    requestedRights: region.requestedRights,
  })),
);
for (const region of model.regions) {
  assert.ok(machine.includes(region.name), `${region.name} is absent from the machine page`);
  assert.ok(machine.includes(region.baseHex), `${region.name} has no generated base address`);
}
const lab = await readFile(resolve(site, "debugger.html"), "utf8");
for (const id of [
  "step",
  "run",
  "reset",
  "observation",
  "trace",
  "registers",
  "report",
  "protection",
]) {
  assert.ok(lab.includes(`id="${id}"`), `${id} is missing from the lab`);
}
console.log("browser simulator matches the native engine; learning paths and library exist");
execFileSync(process.execPath, [resolve(root, "sim/vscode/scripts/web-check.mjs")], {
  cwd: root,
  stdio: "inherit",
});
