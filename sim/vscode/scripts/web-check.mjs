// Drive the built web app through its event handlers and the real WebAssembly engine.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const site = resolve(root, "riscv/build/site");
const html = await readFile(resolve(site, "debugger.html"), "utf8");
const code = await readFile(resolve(site, "debugger.js"), "utf8");
const bytes = await readFile(resolve(site, "simulator.wasm"));
const model = JSON.parse(await readFile(resolve(site, "model.json"), "utf8"));
const elements = new Map();
for (const [, id] of html.matchAll(/\bid="([^"]+)"/g)) {
  elements.set(id, {
    textContent: "",
    value: "",
    disabled: true,
    listeners: {},
    contentWindow: { postMessage() {} },
    addEventListener(name, callback) { this.listeners[name] = callback; },
    click() { this.listeners.click?.(); },
  });
}
const context = vm.createContext({
  document: { getElementById: (id) => elements.get(id) },
  location: { origin: "http://localhost" },
  TextEncoder,
  TextDecoder,
  WebAssembly,
  fetch: async (url) => url === "simulator.wasm"
    ? { ok: true, arrayBuffer: async () => bytes }
    : { ok: true, json: async () => model },
});
vm.runInContext(code, context);
for (let i = 0; i < 100 && elements.get("step").disabled; i++) {
  await new Promise((resolve) => setTimeout(resolve, 10));
}
assert.equal(elements.get("step").disabled, false, elements.get("status").textContent);
const text = () => elements.get("protection").textContent;
assert.match(text(), /Backend: not-installed/);
elements.get("backend").value = "recording";
elements.get("configure").click();
assert.match(text(), /Availability: recording/);
assert.match(text(), /Backend enforcement: not-installed/);
assert.match(text(), /Recorded /);
elements.get("backend").value = "unsupported";
elements.get("configure").click();
assert.match(text(), /Availability: unsupported/);
assert.match(text(), /Effective areas: not available/);

elements.get("backend").value = "pocket-pmp-sim";
elements.get("configure").click();
assert.match(text(), /Backend enforcement: simulator/);
assert.match(text(), /Effective areas complete: no/);
assert.match(text(), /Error: UnrepresentableRights/);
assert.match(text(), /Effective at install/);
elements.get("reset").click();
assert.match(text(), /Backend: not-installed/);

assert.ok(elements.has("pmp-bank"), "the lab exposes simulated PMP CSR controls");
elements.get("pmp-bank").value = "address";
elements.get("pmp-index").value = "999";
elements.get("pmp-value").value = "0x0";
elements.get("pmp-write").click();
assert.match(elements.get("status").textContent, /Error: expected pmp/);
elements.get("pmp-index").value = "0";
elements.get("pmp-value").value = "0x0";
elements.get("pmp-write").click();
elements.get("pmp-bank").value = "config";
elements.get("pmp-value").value = "0x90";
elements.get("pmp-write").click();
elements.get("step").click();
assert.match(text(), /Last access fault: execute 0x00000000 cause 1 at 0x00000000/);
assert.match(elements.get("status").textContent, /Trap: InstructionAccessFault/);

vm.runInContext("refresh({ ...state, protection: { requested: null, pmp: { entries: [{ config: null }] }, failureEffect: 'possibly-partial', failureObserved: null }, fault: { address: null } })", context);
assert.match(text(), /Backend: unknown/);
assert.match(text(), /Requested areas: unknown/);
assert.match(text(), /Last access fault: unknown unknown cause unknown at unknown/);
assert.match(text(), /Simulator PMP unknown: config unknown address CSR unknown/);
assert.match(text(), /Failure observed: unknown/);
console.log("web debugger: backend, denied fetch, and unknown fields ok");
