// The engine, as this extension sees it: a child process and a line protocol.
//
// `sim/dap` is the machine behind a text protocol (`step 3`, `run 1000 0x10`, `trace`). This
// class owns that process, keeps the requests in order, and hands back the parsed answer. The
// adapter above it speaks DAP to the editor; nothing else knows how the machine is driven.

import { spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import { join } from "node:path";

import { resolveCargo } from "./cargo";

export interface Step {
  pc: number;
  pcHex: string;
  cycle: number;
  instr: string;
  wrote: boolean;
  jumped: boolean;
}

export interface Protection {
  scope?: string;
  backend?: string | null;
  availability?: string;
  enforcement?: string;
  error?: string;
  complete?: boolean;
  snapshot?: string;
  failureEffect?: string;
  failureObserved?: { base?: number | null; size?: number | null; rights?: string | null; context?: string | null } | null;
  requested?: Array<{ name?: string | null; base?: number | null; size?: number | null; requestedRights?: string | null }> | null;
  effective?: Array<{ base?: number | null; size?: number | null; rights?: string | null; context?: string | null }> | null;
  pmp?: { scope?: string; entries?: Array<{ index?: number | null; config?: number | null; address?: number | null }> | null } | null;
}

export type ProtectionBackend = "none" | "recording" | "unsupported" | "pocket-pmp-sim";

export interface Fault {
  access?: string | null;
  address?: number | null;
  cause?: number | null;
  pc?: number | null;
}

export interface State {
  pc: number;
  pcHex: string;
  regs: number[];
  cycles: number;
  retired: number;
  halted: number | null;
  trap: string | null;
  fault?: Fault | null;
  protection?: Protection | null;
  console: string;
  instr: string;
  ran?: number;
}

/** One decoded word: the table's decoder, not ours. */
export interface Word {
  addr: number;
  addrHex: string;
  word: number;
  wordHex: string;
  text: string;
}

export class Engine {
  private readonly child: ChildProcessWithoutNullStreams;
  private buffer = "";
  /** Answers arrive in order, so the queue can be FIFO rather than keyed. */
  private readonly pending: ((line: string) => void)[] = [];
  private readonly errors: string[] = [];

  constructor(
    root: string,
    private readonly log: (message: string) => void,
  ) {
    // Built from source on first launch: the binary is a path inside this repo, and `cargo run`
    // is the same command a reader would type.
    this.child = spawn(
      resolveCargo(),
      ["run", "--quiet", "--manifest-path", join("sim", "dap", "Cargo.toml"), "--"],
      { cwd: root },
    );
    this.child.stdout.on("data", (chunk: Buffer) => this.receive(chunk.toString("utf8")));
    this.child.stderr.on("data", (chunk: Buffer) => {
      const text = chunk.toString("utf8").trim();
      if (text.length > 0) {
        this.errors.push(text);
        this.log(text);
      }
    });
  }

  private receive(text: string): void {
    this.buffer += text;
    let at = this.buffer.indexOf("\n");
    while (at >= 0) {
      const line = this.buffer.slice(0, at);
      this.buffer = this.buffer.slice(at + 1);
      const waiter = this.pending.shift();
      if (waiter !== undefined) {
        waiter(line);
      }
      at = this.buffer.indexOf("\n");
    }
  }

  /** One command, one answer. Commands are sent one at a time. */
  private ask(command: string): Promise<string> {
    return new Promise<string>((resolve, reject) => {
      let settled = false;
      const waiter = (line: string): void => {
        settled = true;
        resolve(line);
      };
      this.pending.push(waiter);
      this.child.stdin.write(`${command}\n`, (error) => {
        if (error && !settled) {
          reject(error);
        }
      });
      setTimeout(() => {
        if (!settled) {
          reject(new Error(`the engine did not answer "${command}"${this.errors.length > 0 ? `: ${this.errors[0]}` : ""}`));
        }
      }, 20_000);
    });
  }

  async reset(): Promise<State> {
    return JSON.parse(await this.ask("reset")) as State;
  }

  async state(): Promise<State> {
    return JSON.parse(await this.ask("state")) as State;
  }

  async protection(backend: ProtectionBackend): Promise<State> {
    return JSON.parse(await this.ask(`protection ${backend}`)) as State;
  }

  async pmp(bank: "address" | "config", index: number, value: string): Promise<State> {
    const result = JSON.parse(await this.ask(`pmp ${bank} ${index} ${value}`)) as State | { error: string };
    if ("error" in result) throw new Error(result.error);
    return result;
  }

  async step(): Promise<State> {
    return JSON.parse(await this.ask("step 1")) as State;
  }

  async run(budget: number, breakpoints: number[]): Promise<State> {
    const targets = breakpoints.map((address) => `0x${address.toString(16)}`).join(" ");
    return JSON.parse(await this.ask(`run ${budget}${targets.length > 0 ? ` ${targets}` : ""}`)) as State;
  }

  async trace(): Promise<{ steps: Step[] }> {
    return JSON.parse(await this.ask("trace")) as { steps: Step[] };
  }

  /** Write a register; the machine answers with the whole state, as every command does. */
  async set(register: number, value: number): Promise<State> {
    return JSON.parse(await this.ask(`set ${register} 0x${value.toString(16)}`)) as State;
  }

  async peek(address: number): Promise<{ word: number; wordHex: string }> {
    return JSON.parse(await this.ask(`mem 0x${address.toString(16)}`)) as {
      word: number;
      wordHex: string;
    };
  }

  /** A window of decoded instructions, from the same decoder the trace uses. */
  async disassemble(address: number, count: number): Promise<{ instructions: Word[] }> {
    return JSON.parse(await this.ask(`disasm 0x${address.toString(16)} ${count}`)) as {
      instructions: Word[];
    };
  }

  kill(): void {
    this.child.kill();
  }
}
