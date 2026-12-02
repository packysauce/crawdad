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
const wasm = instance.exports;
const encoder = new TextEncoder();
const decoder = new TextDecoder();
function command(line) {
  const input = encoder.encode(line);
  assert.ok(input.length <= wasm.input_capacity());
  const inputPtr = wasm.input_ptr();
  new Uint8Array(wasm.memory.buffer, inputPtr, input.length).set(input);
  assert.equal(wasm.execute(input.length), 1);
  const outputPtr = wasm.output_ptr();
  const length = wasm.output_len();
  return JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, outputPtr, length)));
}
const commands = ["state", "run 100 0x4", "step", "set 5 0x2a", "mem 0x0", "disasm 0x0 4", "trace", "reset", "run 200000"];
const native = execFileSync("cargo", [
  "run", "--quiet", "--manifest-path", "sim/dap/Cargo.toml",
], { cwd: root, input: `${commands.join("\n")}\n`, encoding: "utf8" }).trim().split("\n").map(JSON.parse);
for (const [index, line] of commands.entries()) assert.deepEqual(command(line), native[index], line);
assert.equal(command("reset").pc, 0);
assert.equal(wasm.execute(wasm.input_capacity() + 1), 0);
const index = await readFile(resolve(site, "index.html"), "utf8");
for (const name of ["debugger.html", "report.html", "11-progress.html", "15-timeline.html", "CPU.html"]) {
  assert.ok(index.includes(`href="${name}"`), `${name} is missing from the index`);
  await readFile(resolve(site, name));
}
for (const name of await readdir(resolve(root, "docs"))) {
  if (!name.endsWith(".html") && (!name.endsWith(".md") || name.endsWith(".tmpl.md"))) continue;
  const target = name.replace(/\.md$/, ".html");
  assert.ok(index.includes(`href="${target}"`), `${name} is missing from the index`);
  await readFile(resolve(site, target));
}
console.log("browser simulator matches the native engine; site entry points exist");
