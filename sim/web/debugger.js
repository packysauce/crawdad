const byId = (id) => document.getElementById(id);
const encoder = new TextEncoder();
const decoder = new TextDecoder();
const controls = ["reset", "step", "run", "set", "read"];
const abi = [
  "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2",
  "s0", "s1", "a0", "a1", "a2", "a3", "a4", "a5",
  "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7",
  "s8", "s9", "s10", "s11", "t3", "t4", "t5", "t6",
];
let wasm;
let model;
let state;

function command(line) {
  const bytes = encoder.encode(line);
  if (bytes.length > wasm.input_capacity()) throw new Error("Command is too long");
  const input = wasm.input_ptr();
  new Uint8Array(wasm.memory.buffer, input, bytes.length).set(bytes);
  if (!wasm.execute(bytes.length)) throw new Error("Simulator rejected the command");
  const output = wasm.output_ptr();
  const length = wasm.output_len();
  return JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, output, length)));
}

function address(text) {
  const trimmed = text.trim();
  if (!/^(?:0x[0-9a-f]+|[0-9]+)$/i.test(trimmed)) throw new Error(`Invalid address or value: ${text}`);
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value > 0xffffffff) throw new Error(`Out of range: ${text}`);
  return `0x${value.toString(16)}`;
}

function paintReport() {
  if (!state) return;
  const region = model.regions.find((item) => state.pc >= item.base && state.pc <= item.end);
  byId("report").contentWindow.postMessage({
    type: "live",
    live: { active: true, ...state, region: region?.name ?? null },
  }, location.origin);
}

function deviceValue(register) {
  const words = [];
  for (let offset = 0; offset < register.width; offset += 32) {
    const word = command(`mem 0x${(register.address + offset / 8).toString(16)}`).wordHex;
    words.unshift(word.slice(2));
  }
  return `0x${words.join("")}`;
}

function refresh(next) {
  state = next;
  byId("status").textContent = state.trap ? `Trap: ${state.trap}` :
    state.halted !== null ? `Exited: ${state.halted}` : "Ready";
  byId("state").textContent = `PC ${state.pcHex}  ${state.instr}\nCycles ${state.cycles}  Retired ${state.retired}`;
  byId("registers").textContent = state.regs.map((value, i) =>
    `x${String(i).padStart(2)} ${abi[i].padEnd(4)}  0x${value.toString(16).padStart(8, "0")}`).join("\n");
  byId("devices").textContent = model.regions.filter((region) => region.live && region.kind === "mmio")
    .flatMap((region) => region.registers.map((register) =>
      `${region.name}.${register.name} (${register.addressHex})  ${deviceValue(register)}`)).join("\n");
  byId("disassembly").textContent = command(`disasm ${state.pcHex} 12`).instructions
    .map((item) => `${item.addrHex}  ${item.wordHex}  ${item.text}`).join("\n");
  byId("trace").textContent = command("trace").steps.slice().reverse()
    .map((item) => `${item.cycle}  ${item.pcHex}  ${item.instr}${item.wrote ? " · store" : ""}${item.jumped ? " · jump" : ""}`).join("\n");
  byId("console").textContent = state.console;
  paintReport();
}

function action(fn) {
  try { fn(); } catch (error) { byId("status").textContent = `Error: ${error.message}`; }
}

async function start() {
  const [wasmResponse, modelResponse] = await Promise.all([fetch("simulator.wasm"), fetch("model.json")]);
  if (!wasmResponse.ok || !modelResponse.ok) throw new Error("Could not load simulator or model");
  const [module, loadedModel] = await Promise.all([
    WebAssembly.instantiate(await wasmResponse.arrayBuffer(), {}),
    modelResponse.json(),
  ]);
  wasm = module.instance.exports;
  model = loadedModel;
  byId("report").addEventListener("load", paintReport);
  byId("reset").addEventListener("click", () => action(() => refresh(command("reset"))));
  byId("step").addEventListener("click", () => action(() => refresh(command("step"))));
  byId("run").addEventListener("click", () => action(() => {
    const budget = Number(byId("budget").value);
    if (!Number.isInteger(budget) || budget < 1 || budget > 100000) throw new Error("Budget must be between 1 and 100000");
    const points = byId("breakpoints").value.split(",").map((point) => point.trim()).filter(Boolean).map(address);
    refresh(command(`run ${budget} ${points.join(" ")}`));
  }));
  byId("set").addEventListener("click", () => action(() => {
    const register = Number(byId("register").value);
    if (!Number.isInteger(register) || register < 1 || register > 31) throw new Error("Register must be between 1 and 31");
    refresh(command(`set ${register} ${address(byId("value").value)}`));
  }));
  byId("read").addEventListener("click", () => action(() => {
    const location = address(byId("address").value);
    if (Number(location) % 4 !== 0) throw new Error("Word address must be four-byte aligned");
    const word = command(`mem ${location}`);
    byId("memory").textContent = `${word.hex}  ${word.wordHex}`;
  }));
  refresh(command("state"));
  for (const id of controls) byId(id).disabled = false;
}

start().catch((error) => { byId("status").textContent = `Simulator failed to load: ${error.message}`; });
