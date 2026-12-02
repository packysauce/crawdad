interface SimulatorExports extends WebAssembly.Exports {
  memory: WebAssembly.Memory;
  input_capacity(): number;
  input_ptr(): number;
  execute(length: number): number;
  output_ptr(): number;
  output_len(): number;
}

interface Model {
  regions: Region[];
}

interface Region {
  base: number;
  end: number;
  name: string;
  live: boolean;
  kind: string;
  registers: Register[];
}

interface Register {
  address: number;
  addressHex: string;
  name: string;
  width: number;
}

interface MachineState {
  trap: string | null;
  halted: number | null;
  pc: number;
  pcHex: string;
  instr: string;
  cycles: number;
  retired: number;
  regs: number[];
  console: string;
}

interface MemoryWord {
  hex: string;
  wordHex: string;
}

interface Disassembly {
  instructions: Array<{ addrHex: string; wordHex: string; text: string }>;
}

interface Trace {
  steps: Array<{
    cycle: number;
    pcHex: string;
    instr: string;
    wrote: boolean;
    jumped: boolean;
  }>;
}

interface Elements {
  reset: HTMLButtonElement;
  step: HTMLButtonElement;
  run: HTMLButtonElement;
  set: HTMLButtonElement;
  read: HTMLButtonElement;
  report: HTMLIFrameElement;
  budget: HTMLInputElement;
  breakpoints: HTMLInputElement;
  register: HTMLInputElement;
  value: HTMLInputElement;
  address: HTMLInputElement;
  status: HTMLElement;
  observation: HTMLElement;
  state: HTMLElement;
  registers: HTMLElement;
  devices: HTMLElement;
  disassembly: HTMLElement;
  trace: HTMLElement;
  console: HTMLElement;
  memory: HTMLElement;
}

function byId<K extends keyof Elements>(id: K): Elements[K] {
  const element = document.getElementById(id);
  if (!element) throw new Error(`Missing page element: ${id}`);
  return element as Elements[K];
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const controls = ["reset", "step", "run", "set", "read"] as const;
const abi = [
  "zero",
  "ra",
  "sp",
  "gp",
  "tp",
  "t0",
  "t1",
  "t2",
  "s0",
  "s1",
  "a0",
  "a1",
  "a2",
  "a3",
  "a4",
  "a5",
  "a6",
  "a7",
  "s2",
  "s3",
  "s4",
  "s5",
  "s6",
  "s7",
  "s8",
  "s9",
  "s10",
  "s11",
  "t3",
  "t4",
  "t5",
  "t6",
];
let wasm: SimulatorExports;
let model: Model;
let state: MachineState | undefined;

function command<T>(line: string): T {
  const bytes = encoder.encode(line);
  if (bytes.length > wasm.input_capacity()) throw new Error("Command is too long");
  const input = wasm.input_ptr();
  new Uint8Array(wasm.memory.buffer, input, bytes.length).set(bytes);
  if (!wasm.execute(bytes.length)) throw new Error("Simulator rejected the command");
  const output = wasm.output_ptr();
  const length = wasm.output_len();
  return JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, output, length))) as T;
}

function address(text: string): string {
  const trimmed = text.trim();
  if (!/^(?:0x[0-9a-f]+|[0-9]+)$/i.test(trimmed))
    throw new Error(`Invalid address or value: ${text}`);
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value > 0xffffffff) throw new Error(`Out of range: ${text}`);
  return `0x${value.toString(16)}`;
}

function paintReport() {
  const current = state;
  if (!current) return;
  const region = model.regions.find((item) => current.pc >= item.base && current.pc <= item.end);
  byId("report").contentWindow?.postMessage(
    {
      type: "live",
      live: { active: true, ...current, region: region?.name ?? null },
    },
    location.origin,
  );
}

function deviceValue(register: Register): string {
  const words = [];
  for (let offset = 0; offset < register.width; offset += 32) {
    const word = command<MemoryWord>(
      `mem 0x${(register.address + offset / 8).toString(16)}`,
    ).wordHex;
    words.unshift(word.slice(2));
  }
  return `0x${words.join("")}`;
}

function refresh(next: MachineState): void {
  const previous = state;
  state = next;
  byId("status").textContent = state.trap
    ? `Trap: ${state.trap}`
    : state.halted !== null
      ? `Exited: ${state.halted}`
      : "Ready";
  byId("state").textContent =
    `PC ${state.pcHex}  ${state.instr}\nCycles ${state.cycles}  Retired ${state.retired}`;
  if (previous) {
    const changed = state.regs
      .map((value, i) => (value !== previous.regs[i] ? `x${i} (${abi[i]})` : null))
      .filter((name): name is string => name !== null);
    const count = state.retired - previous.retired;
    byId("observation").textContent =
      count < 0
        ? "Back at the beginning. Step once to see what changed."
        : `${count} instruction${count === 1 ? "" : "s"} retired. PC: ${previous.pcHex} → ${state.pcHex}. ${
            changed.length ? `Changed: ${changed.join(", ")}.` : "No registers changed."
          }`;
  }
  byId("registers").textContent = state.regs
    .map(
      (value, i) =>
        `x${String(i).padStart(2)} ${abi[i].padEnd(4)}  0x${value.toString(16).padStart(8, "0")}`,
    )
    .join("\n");
  byId("devices").textContent = model.regions
    .filter((region) => region.live && region.kind === "mmio")
    .flatMap((region) =>
      region.registers.map(
        (register) =>
          `${region.name}.${register.name} (${register.addressHex})  ${deviceValue(register)}`,
      ),
    )
    .join("\n");
  byId("disassembly").textContent = command<Disassembly>(`disasm ${state.pcHex} 12`)
    .instructions.map((item) => `${item.addrHex}  ${item.wordHex}  ${item.text}`)
    .join("\n");
  byId("trace").textContent =
    command<Trace>("trace")
      .steps.slice()
      .reverse()
      .map(
        (item) =>
          `${item.cycle}  ${item.pcHex}  ${item.instr}${item.wrote ? " · store" : ""}${item.jumped ? " · jump" : ""}`,
      )
      .join("\n") || "No instructions yet.";
  byId("console").textContent = state.console;
  paintReport();
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function action(fn: () => void): void {
  try {
    fn();
  } catch (error) {
    byId("status").textContent = `Error: ${errorMessage(error)}`;
  }
}

async function start(): Promise<void> {
  const [wasmResponse, modelResponse] = await Promise.all([
    fetch("simulator.wasm"),
    fetch("model.json"),
  ]);
  if (!wasmResponse.ok || !modelResponse.ok) throw new Error("Could not load simulator or model");
  const [module, loadedModel] = await Promise.all([
    WebAssembly.instantiate(await wasmResponse.arrayBuffer(), {}),
    modelResponse.json() as Promise<Model>,
  ]);
  wasm = module.instance.exports as SimulatorExports;
  model = loadedModel;
  byId("report").addEventListener("load", paintReport);
  byId("reset").addEventListener("click", () =>
    action(() => {
      refresh(command("reset"));
      byId("observation").textContent = "Back at the beginning. Step once to see what changed.";
    }),
  );
  byId("step").addEventListener("click", () => action(() => refresh(command("step"))));
  byId("run").addEventListener("click", () =>
    action(() => {
      const budget = Number(byId("budget").value);
      if (!Number.isInteger(budget) || budget < 1 || budget > 100000) {
        throw new Error("Budget must be between 1 and 100000");
      }
      const points = byId("breakpoints")
        .value.split(",")
        .map((point) => point.trim())
        .filter(Boolean)
        .map(address);
      refresh(command<MachineState>(`run ${budget} ${points.join(" ")}`));
    }),
  );
  byId("set").addEventListener("click", () =>
    action(() => {
      const register = Number(byId("register").value);
      if (!Number.isInteger(register) || register < 1 || register > 31) {
        throw new Error("Register must be between 1 and 31");
      }
      refresh(command<MachineState>(`set ${register} ${address(byId("value").value)}`));
    }),
  );
  byId("read").addEventListener("click", () =>
    action(() => {
      const location = address(byId("address").value);
      if (Number(location) % 4 !== 0) throw new Error("Word address must be four-byte aligned");
      const word = command<MemoryWord>(`mem ${location}`);
      byId("memory").textContent = `${word.hex}  ${word.wordHex}`;
    }),
  );
  refresh(command<MachineState>("state"));
  for (const id of controls) byId(id).disabled = false;
}

start().catch((error: unknown) => {
  byId("status").textContent = `Simulator failed to load: ${errorMessage(error)}`;
});
