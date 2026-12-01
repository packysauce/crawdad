// The workbench's one live value, and the payloads its windows are drawn from.
//
// A debugger is three questions at once — where is the pc, what did it just do, and what is the
// rest of the machine doing — and every window here answers one of them from the same `Report`
// the adapter pushes on each stop. Keeping the payload builders in one place, free of `vscode`,
// is also what lets `scripts/*.mjs` render the same windows outside the editor.

import type { Report, Watch } from "./debug";
import type { Step, Word } from "./engine";
import type { Model, Region } from "./model";

/** The architectural names of x0..x31, in the order the register file holds them. */
export const ABI = [
  "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2",
  "s0", "s1", "a0", "a1", "a2", "a3", "a4", "a5",
  "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7",
  "s8", "s9", "s10", "s11", "t3", "t4", "t5", "t6",
];

/** Where the pc is, in the terms the report page already draws. */
export interface Live {
  /** False before a session exists, and after it ends. */
  active: boolean;
  pc: number;
  pcHex: string;
  instr: string;
  retired: number;
  cycles: number;
  halted: number | null;
  trap: string | null;
  /** The table's name for the region whose window contains the pc. */
  region: string | null;
}

/** The signal trace window's payload: the shape of the run, and the console. */
export interface TracePayload {
  css: string;
  steps: Step[];
  console: string;
  pc: number;
  pcHex: string;
  instr: string;
  cycles: number;
  retired: number;
  halted: number | null;
  trap: string | null;
}

export interface RegisterRow {
  name: string;
  alias: string;
  hex: string;
  /** Different from the value at the previous stop. */
  changed: boolean;
}

export interface DeviceRow {
  region: string;
  name: string;
  addressHex: string;
  hex: string;
  width: number;
}

export interface CodeRow {
  addrHex: string;
  wordHex: string;
  text: string;
  here: boolean;
}

/** The machine window's payload: the state the editor's panes cannot show side by side. */
export interface MachinePayload {
  css: string;
  live: Live;
  registers: RegisterRow[];
  devices: DeviceRow[];
  code: CodeRow[];
  console: string;
}

/**
 * The device registers the table declares. The adapter reads them after every stop, so the
 * editor's variables pane and the machine window show what the machine says, not a transcript.
 */
export function watchesOf(model: Model): Watch[] {
  const watches: Watch[] = [];
  for (const region of model.regions) {
    if (!region.live || region.kind !== "mmio") {
      continue;
    }
    for (const register of region.registers) {
      watches.push({
        region: region.name,
        name: register.name,
        address: register.address,
        addressHex: register.addressHex,
        width: register.width,
      });
    }
  }
  return watches;
}

/** The region a word lives in, from the table's own two ends. */
export function regionAt(model: Model, address: number): Region | undefined {
  return model.regions.find((region) => address >= region.base && address <= region.end);
}

export function liveOf(model: Model, report?: Report): Live {
  const state = report?.state;
  if (state === undefined) {
    return {
      active: false,
      pc: 0,
      pcHex: "0x00000000",
      instr: "no session",
      retired: 0,
      cycles: 0,
      halted: null,
      trap: null,
      region: null,
    };
  }
  return {
    active: true,
    pc: state.pc,
    pcHex: state.pcHex,
    instr: state.instr,
    retired: state.retired,
    cycles: state.cycles,
    halted: state.halted,
    trap: state.trap,
    region: regionAt(model, state.pc)?.name ?? null,
  };
}

export function traceState(css: string, report?: Report): TracePayload {
  const state = report?.state;
  return {
    css,
    steps: report?.steps ?? [],
    console: state?.console ?? "",
    pc: state?.pc ?? 0,
    pcHex: state?.pcHex ?? "0x00000000",
    instr: state?.instr ?? "no session",
    cycles: state?.cycles ?? 0,
    retired: state?.retired ?? 0,
    halted: state?.halted ?? null,
    trap: state?.trap ?? null,
  };
}

export function machinePayload(model: Model, report?: Report): MachinePayload {
  const state = report?.state;
  const changed = new Set(report?.changed ?? []);
  return {
    css: model.css,
    live: liveOf(model, report),
    registers: (state?.regs ?? []).map((value, index) => ({
      name: `x${index}`,
      alias: ABI[index] ?? "?",
      hex: hex32(value),
      changed: changed.has(index),
    })),
    devices: (report?.devices ?? []).map((reading) => ({
      region: reading.region,
      name: reading.name,
      addressHex: reading.addressHex,
      hex: reading.hex,
      width: reading.width,
    })),
    code: (report?.code ?? []).map((word: Word) => ({
      addrHex: word.addrHex,
      wordHex: word.wordHex,
      text: word.text,
      here: word.addr === state?.pc,
    })),
    console: state?.console ?? "",
  };
}

/** The report page with the live value folded in, so the first paint already knows the pc. */
export function reportPage(raw: string, live?: Live): string {
  const model = JSON.parse(raw) as Record<string, unknown>;
  model["live"] = live ?? null;
  return JSON.stringify(model);
}

export function hex32(value: number): string {
  return `0x${value.toString(16).padStart(8, "0")}`;
}
