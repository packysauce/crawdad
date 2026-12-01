// The model, once per refresh.
//
// Every view in this extension — the trees, the panel, the trace window — asks this for the
// report rather than running the generator itself, so opening five views is still one `cargo
// run`. The JSON text is kept as well as the parsed value: the webview page wants it verbatim,
// the trees want it typed.

import { execFile } from "node:child_process";
import { join } from "node:path";
import { promisify } from "node:util";

import { resolveCargo } from "./cargo";
import { native } from "./native";

const run = promisify(execFile);

/** The crate that owns the table. */
export const CRATE = join("riscv", "soc", "Cargo.toml");

export interface Register {
  name: string;
  offset: string;
  /** `base + offset`, so nothing adds two hex strings to find a device. */
  address: number;
  addressHex: string;
  width: number;
}

export interface Region {
  name: string;
  kind: string;
  base: number;
  end: number;
  baseHex: string;
  endHex: string;
  size: string;
  live: boolean;
  device: string | null;
  doc: string;
  registers: Register[];
}

export interface Clock {
  name: string;
  mhz: string;
  source: string;
  doc: string;
  pll: boolean;
}

export interface Field {
  name: string;
  bits: number;
  note: string;
}

export interface Irq {
  name: string;
  code: number;
}

export interface Slice {
  title: string;
  change: string;
  built: boolean;
  files: number;
  added: number;
  removed: number;
}

export interface Counts {
  regions: number;
  devices: number;
  clocks: number;
  interrupts: number;
  built: number;
  ahead: number;
  spadeFiles: number;
  spadeLines: number;
  drift: number;
}

export interface Model {
  name: string;
  tagline: string;
  css: string;
  space: number;
  busBits: number;
  counts: Counts;
  regions: Region[];
  clocks: Clock[];
  interrupts: Irq[];
  fields: Field[];
  plan: Slice[];
}

export class Source {
  /** How the last load reached the table: in-process, or through `cargo run`. */
  mode?: "native" | "cargo";
  private cached?: { raw: string; model: Model };

  constructor(private readonly root: string) {}

  /** The report, from the generator unless a fresh copy is asked for. */
  async load(refresh = false): Promise<{ raw: string; model: Model }> {
    if (this.cached !== undefined && !refresh) {
      return this.cached;
    }
    // In-process when the binding is built; a subprocess when it is not.
    const inProcess = native();
    if (inProcess !== undefined) {
      const stdout = inProcess.modelJson(this.root);
      const model = JSON.parse(stdout) as Model;
      this.mode = "native";
      this.cached = { raw: stdout, model };
      return this.cached;
    }
    this.mode = "cargo";

    const { stdout } = await run(
      resolveCargo(),
      ["run", "--quiet", "--manifest-path", CRATE, "--", "--json"],
      {
        cwd: this.root,
        env: { ...process.env, CARGO_TARGET_DIR: join("riscv", "build", "soc") },
        maxBuffer: 8 * 1024 * 1024,
      },
    );
    const model = JSON.parse(stdout) as Model;
    this.cached = { raw: stdout, model };
    return this.cached;
  }
}
