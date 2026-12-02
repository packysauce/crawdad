// The debugger's state, named the way the views and the status bar want it.
//
// The adapter publishes one `Report` per stop; this turns it into the three things the editor
// needs to know: where the pc is and in which region, what the table's device registers say, and
// which registers the last step changed. It imports nothing from `vscode`, so the scripts that
// render pages outside the editor use the same functions.

import type { Report, Watch } from "./debug";
import type { Model, Region } from "./model";

/** The architectural names of x0..x31, in the order the register file holds them. */
export const ABI = [
  "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2",
  "s0", "s1", "a0", "a1", "a2", "a3", "a4", "a5",
  "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7",
  "s8", "s9", "s10", "s11", "t3", "t4", "t5", "t6",
];

/** How a register is named in the variables pane: the number, then the ABI's name. */
export function registerLabel(index: number): string {
  return `x${index} · ${ABI[index] ?? "?"}`;
}

/** How a device register is named: the region's key, then the register's. */
export function watchLabel(watch: Watch): string {
  return `${watch.region} · ${watch.name}`;
}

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

/**
 * The device registers the table declares. The adapter reads them after every stop, so the
 * variables pane and the trace show what the machine says, not a transcript.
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

/** The report page with the live value folded in, so the first paint already knows the pc. */
export function reportPage(raw: string, live?: Live): string {
  const model = JSON.parse(raw) as Record<string, unknown>;
  model["live"] = live ?? null;
  return JSON.stringify(model);
}

export function hex32(value: number): string {
  return `0x${value.toString(16).padStart(8, "0")}`;
}
