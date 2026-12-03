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
  fault?: {
    access?: string | null;
    address?: number | null;
    cause?: number | null;
    pc?: number | null;
  } | null;
  protection?: {
    scope?: string;
    backend?: string | null;
    availability?: string;
    enforcement?: string;
    error?: string;
    complete?: boolean;
    snapshot?: string;
    failureEffect?: string;
    failureObserved?: {
      base?: number | null;
      size?: number | null;
      rights?: string | null;
      context?: string | null;
    } | null;
    requested?: Array<{
      name?: string | null;
      base?: number | null;
      size?: number | null;
      requestedRights?: string | null;
    }> | null;
    effective?: Array<{
      base?: number | null;
      size?: number | null;
      rights?: string | null;
      context?: string | null;
    }> | null;
    pmp?: {
      scope?: string;
      entries?: Array<{
        index?: number | null;
        config?: number | null;
        address?: number | null;
      }> | null;
    } | null;
  } | null;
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
  backend: HTMLSelectElement;
  configure: HTMLButtonElement;
  protection: HTMLElement;
  "pmp-bank": HTMLSelectElement;
  "pmp-index": HTMLInputElement;
  "pmp-value": HTMLInputElement;
  "pmp-write": HTMLButtonElement;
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
const controls = ["reset", "step", "run", "set", "read", "configure", "pmp-write"] as const;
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
  const result: unknown = JSON.parse(
    decoder.decode(new Uint8Array(wasm.memory.buffer, output, length)),
  );
  if (typeof result === "object" && result !== null && "error" in result) {
    throw new Error(String(result.error));
  }
  return result as T;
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

function hex32(value: number): string {
  return `0x${value.toString(16).padStart(8, "0")}`;
}

function protectionText(current: MachineState): string {
  const protection = current.protection;
  const location = (value: number | null | undefined): string =>
    value == null ? "unknown" : hex32(value);
  const fault =
    current.fault === null
      ? "none"
      : current.fault === undefined
        ? "unknown"
        : `${current.fault.access ?? "unknown"} ${location(current.fault.address)} cause ${current.fault.cause ?? "unknown"} at ${location(current.fault.pc)}`;
  const lines = [
    `Scope: ${protection?.scope ?? "unknown"}`,
    `Backend: ${protection?.backend === null ? "not-installed" : (protection?.backend ?? "unknown")}`,
    `Availability: ${protection?.availability ?? "unknown"}`,
    `Backend enforcement: ${protection?.enforcement ?? "unknown"}`,
    `Last access fault: ${fault}`,
  ];
  if (protection?.error !== undefined) lines.push(`Error: ${protection.error}`);
  lines.push(`Result snapshot: ${protection?.snapshot ?? "unknown"}`);
  if (protection?.complete === false) lines.push("Effective areas complete: no");
  if (protection?.failureEffect !== undefined)
    lines.push(`Failure effect: ${protection.failureEffect}`);
  if (protection?.failureObserved) {
    const area = protection.failureObserved;
    lines.push(
      `Failure observed: ${location(area.base)} + ${area.size ?? "unknown"} ${area.rights ?? "unknown"} (${area.context ?? "unknown"})`,
    );
  } else if (protection?.failureEffect !== undefined) {
    lines.push(
      `Failure observed: ${protection.failureEffect === "not-applied" ? "none" : "unknown"}`,
    );
  }
  if (protection?.requested == null) lines.push("Requested areas: unknown");
  else if (protection.requested.length === 0) lines.push("Requested areas: none");
  else
    for (const area of protection.requested) {
      lines.push(
        `Requested ${area.name ?? "unknown"}: ${location(area.base)} + ${area.size ?? "unknown"} ${area.requestedRights ?? "unknown"}`,
      );
    }
  if (protection?.effective == null)
    lines.push(`Effective areas: ${protection?.effective === null ? "not available" : "unknown"}`);
  else if (protection.effective.length === 0) lines.push("Effective areas: none");
  else
    for (const area of protection.effective) {
      const label = protection.backend === "recording" ? "Recorded" : "Effective at install";
      lines.push(
        `${label} ${location(area.base)} + ${area.size ?? "unknown"}: ${area.rights ?? "unknown"} (${area.context ?? "unknown"})`,
      );
    }
  if (protection?.pmp?.entries == null) lines.push("Simulator PMP: unknown");
  else
    for (const entry of protection.pmp.entries) {
      lines.push(
        `Simulator PMP ${entry.index ?? "unknown"}: config ${location(entry.config)} address CSR ${location(entry.address)}`,
      );
    }
  return lines.join("\n");
}

function refresh(next: MachineState): void {
  const previous = state;
  state = next;
  byId("protection").textContent = protectionText(state);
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
  byId("configure").addEventListener("click", () =>
    action(() => {
      const backend = byId("backend").value;
      if (!["none", "recording", "unsupported", "pocket-pmp-sim"].includes(backend))
        throw new Error("Invalid debugger backend");
      refresh(command<MachineState>(`protection ${backend}`));
    }),
  );
  byId("pmp-write").addEventListener("click", () =>
    action(() => {
      const bank = byId("pmp-bank").value;
      const index = Number(byId("pmp-index").value);
      if (!["address", "config"].includes(bank) || !Number.isInteger(index) || index < 0) {
        throw new Error("Invalid PMP CSR bank or index");
      }
      refresh(command<MachineState>(`pmp ${bank} ${index} ${address(byId("pmp-value").value)}`));
    }),
  );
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
