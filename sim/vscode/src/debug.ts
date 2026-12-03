// The debug adapter: DAP in, one instruction at a time out.
//
// VS Code brings the toolbar, the variables pane, the call stack and the keyboard shortcuts; all
// this file has to do is answer. There is no source to map, so a frame is an instruction and a
// breakpoint is an address — which is exactly what a machine with a ROM and no loader has.

import {
  ExitedEvent,
  InitializedEvent,
  LoggingDebugSession,
  OutputEvent,
  Scope,
  Source,
  StackFrame,
  StoppedEvent,
  TerminatedEvent,
  Thread,
  Variable,
} from "@vscode/debugadapter";
import { DebugProtocol } from "@vscode/debugprotocol";

import { Engine, type ProtectionBackend, type State, type Step, type Word } from "./engine";
import { hex32, registerLabel, watchLabel } from "./workbench";

export interface LaunchArguments extends DebugProtocol.LaunchRequestArguments {
  /** Stop before the first instruction, the way a debugger usually starts. */
  stopOnEntry?: boolean;
  /** Addresses to stop at, for a config run outside the editor's own breakpoints. */
  breakpoints?: number[];
  /** How many instructions `continue` may run before it gives up and reports. */
  budget?: number;
  /** A debugger-only backend; no option installs hardware protection. */
  protectionBackend?: ProtectionBackend;
}

/** A device register the table declares, so the adapter can read it after every stop. */
export interface Watch {
  region: string;
  name: string;
  address: number;
  addressHex: string;
  width: number;
}

/** What a watch read: the word itself, already formatted, because a 64-bit one is not a number. */
export interface Reading extends Watch {
  hex: string;
}

/** Everything the session saw, for the windows and the status bar. */
export interface Report {
  state: State;
  steps: Step[];
  devices: Reading[];
  /** The words at the pc: what the machine is about to do, not only what it did. */
  code: Word[];
  /** Register indices whose value differs from the previous stop. */
  changed: number[];
}

export interface SessionHooks {
  root: string;
  log: (message: string) => void;
  report: (report: Report) => void;
  /** The table's device registers, read on every stop. */
  watches: Watch[];
  /** Where the image came from, from the model — the console says which program it is running. */
  image: string;
}

const REGISTER = 1;
const CORE = 2;
const DEVICES = 3;
const PROTECTION = 4;

/** Enough code to see the next few instructions after the one the pc is on. */
const CODE_LINES = 10;

export class CrawdadSession extends LoggingDebugSession {
  private engine?: Engine;
  private state?: State;
  private steps: Step[] = [];
  private breakpoints = new Set<number>();
  private stopRequested = false;
  private running = false;
  private budget = 10_000;
  /** The register file at the previous stop, so a change is visible rather than inferred. */
  private previous: number[] = [];
  /** Console characters already sent, so only the new ones are output again. */
  private emitted = 0;
  /** The exit is announced once; a halted machine answers every step with the same state. */
  private exited = false;
  /** The last stop line written to the console, so a re-publish does not repeat it. */
  private announced?: string;

  constructor(private readonly hooks: SessionHooks) {
    super("crawdad-dap.log");
    this.setDebuggerLinesStartAt1(true);
    this.setDebuggerColumnsStartAt1(true);
  }

  protected initializeRequest(
    response: DebugProtocol.InitializeResponse,
    _args: DebugProtocol.InitializeRequestArguments,
  ): void {
    response.body = {
      supportsConfigurationDoneRequest: true,
      supportsEvaluateForHovers: true,
      supportsTerminateRequest: true,
      supportsRestartRequest: true,
      supportsInstructionBreakpoints: true,
      supportsReadMemoryRequest: true,
      supportsDisassembleRequest: true,
      supportsSetVariable: true,
      // The only granularity this machine has is the instruction; saying so puts the control in
      // the toolbar and stops "step over" from being a lie.
      supportsSteppingGranularity: true,
      supportsExceptionInfoRequest: true,
      supportsSingleThreadExecutionRequests: false,
    };
    this.sendResponse(response);
    this.sendEvent(new InitializedEvent());
  }

  protected async launchRequest(
    response: DebugProtocol.LaunchResponse,
    args: LaunchArguments,
  ): Promise<void> {
    if (args.protectionBackend !== undefined && !isProtectionBackend(args.protectionBackend)) {
      this.sendErrorResponse(response, 1001, "invalid debugger backend");
      return;
    }
    try {
      this.engine = new Engine(this.hooks.root, this.hooks.log);
      this.breakpoints = new Set(args.breakpoints ?? []);
      this.budget = args.budget ?? 10_000;
      this.state = await this.engine.reset();
      if (args.protectionBackend !== undefined) {
        this.state = await this.engine.protection(args.protectionBackend);
      }
      // The entry state is the baseline: nothing has changed, nothing said, not exited.
      this.previous = [...this.state.regs];
      this.emitted = 0;
      this.exited = false;
      this.announced = undefined;
      this.banner();
      await this.publish();
      this.sendResponse(response);
      if (args.stopOnEntry ?? true) {
        this.stopped("entry");
      } else {
        await this.resume(this.budget);
      }
    } catch (error) {
      this.sendErrorResponse(response, 1001, String(error));
    }
  }

  protected async restartRequest(response: DebugProtocol.RestartResponse): Promise<void> {
    const engine = this.engine;
    if (engine === undefined) {
      this.sendErrorResponse(response, 1002, "no session");
      return;
    }
    try {
      this.state = await engine.reset();
      this.previous = [...this.state.regs];
      this.emitted = 0;
      this.exited = false;
      this.announced = undefined;
      this.stopRequested = false;
      this.banner();
      await this.publish();
      this.sendResponse(response);
      this.stopped("restart");
    } catch (error) {
      this.sendErrorResponse(response, 1005, String(error));
    }
  }

  protected configurationDoneRequest(
    response: DebugProtocol.ConfigurationDoneResponse,
    _args: DebugProtocol.ConfigurationDoneArguments,
  ): void {
    this.sendResponse(response);
  }

  protected setInstructionBreakpointsRequest(
    response: DebugProtocol.SetInstructionBreakpointsResponse,
    args: DebugProtocol.SetInstructionBreakpointsArguments,
  ): void {
    this.breakpoints.clear();
    response.body = {
      breakpoints: args.breakpoints.map((breakpoint) => {
        const address = Number(breakpoint.instructionReference) + (breakpoint.offset ?? 0);
        this.breakpoints.add(address);
        return { verified: true, instructionReference: `0x${address.toString(16)}` };
      }),
    };
    this.sendResponse(response);
  }

  protected threadsRequest(response: DebugProtocol.ThreadsResponse): void {
    response.body = { threads: [new Thread(1, "crawdad")] };
    this.sendResponse(response);
  }

  protected stackTraceRequest(
    response: DebugProtocol.StackTraceResponse,
    _args: DebugProtocol.StackTraceArguments,
  ): void {
    const state = this.state;
    if (state === undefined) {
      this.sendErrorResponse(response, 1002, "no session");
      return;
    }
    const frame = new StackFrame(
      1,
      `${state.pcHex}  ${state.instr}`,
      new Source("rom", "program"),
      0,
      0,
    );
    // The pointer is what makes "step into" and instruction breakpoints addressable.
    frame.instructionPointerReference = state.pcHex;
    response.body = { stackFrames: [frame], totalFrames: 1 };
    this.sendResponse(response);
  }

  protected scopesRequest(
    response: DebugProtocol.ScopesResponse,
    _args: DebugProtocol.ScopesArguments,
  ): void {
    const scopes = [new Scope("Core", CORE, false), new Scope("Registers", REGISTER, false)];
    // The table declared some device registers and the adapter read them; offer them where a
    // debugger usually keeps things you watch.
    if (this.hooks.watches.length > 0) {
      scopes.push(new Scope("Devices", DEVICES, false));
    }
    scopes.push(new Scope("Protection", PROTECTION, false));
    response.body = { scopes };
    this.sendResponse(response);
  }

  protected async variablesRequest(
    response: DebugProtocol.VariablesResponse,
    args: DebugProtocol.VariablesArguments,
  ): Promise<void> {
    const state = this.state;
    if (state === undefined) {
      response.body = { variables: [] };
      this.sendResponse(response);
      return;
    }

    if (args.variablesReference === REGISTER) {
      const variables = state.regs.map(
        (value, index) => new Variable(registerLabel(index), hex32(value)),
      );
      response.body = { variables };
      this.sendResponse(response);
      return;
    }

    if (args.variablesReference === DEVICES) {
      const variables = [];
      for (const watch of this.hooks.watches) {
        variables.push(new Variable(watchLabel(watch), await this.reading(watch)));
      }
      response.body = { variables };
      this.sendResponse(response);
      return;
    }

    if (args.variablesReference === PROTECTION) {
      const protection = state.protection;
      const location = (value: number | null | undefined): string => value == null ? "unknown" : hex32(value);
      const variables = [
        new Variable("scope", protection?.scope ?? "unknown"),
        new Variable("backend", protection?.backend === null ? "not-installed" : protection?.backend ?? "unknown"),
        new Variable("availability", protection?.availability ?? "unknown"),
        new Variable("backend enforcement", protection?.enforcement ?? "unknown"),
        new Variable("fault", state.fault === null ? "none" : state.fault === undefined ? "unknown" :
          `${state.fault.access ?? "unknown"} ${location(state.fault.address)} cause ${state.fault.cause ?? "unknown"} at ${location(state.fault.pc)}`),
      ];
      if (protection?.error !== undefined) variables.push(new Variable("error", protection.error));
      variables.push(new Variable("result snapshot", protection?.snapshot ?? "unknown"));
      if (protection?.complete === false) variables.push(new Variable("effective areas complete", "no"));
      if (protection?.failureEffect !== undefined) variables.push(new Variable("failure effect", protection.failureEffect));
      if (protection?.failureObserved) {
        const area = protection.failureObserved;
        variables.push(new Variable("failure observed", `${location(area.base)} + ${area.size ?? "unknown"}: ${area.rights ?? "unknown"} (${area.context ?? "unknown"})`));
      } else if (protection?.failureEffect !== undefined) {
        variables.push(new Variable("failure observed", protection.failureEffect === "not-applied" ? "none" : "unknown"));
      }
      if (protection?.requested == null) variables.push(new Variable("requested areas", "unknown"));
      else if (protection.requested.length === 0) variables.push(new Variable("requested areas", "none"));
      else for (const area of protection.requested) {
        variables.push(new Variable(`requested ${area.name ?? "unknown"}`, `${location(area.base)} + ${area.size ?? "unknown"}: ${area.requestedRights ?? "unknown"}`));
      }
      if (protection?.effective == null) {
        variables.push(new Variable("effective areas", protection?.effective === null ? "not available" : "unknown"));
      } else {
        for (const area of protection.effective) {
          const label = protection.backend === "recording" ? "recorded" : "effective at install";
          variables.push(new Variable(`${label} ${location(area.base)}`, `${area.size ?? "unknown"}: ${area.rights ?? "unknown"} (${area.context ?? "unknown"})`));
        }
        if (protection.effective.length === 0) variables.push(new Variable("effective areas", "none"));
      }
      if (protection?.pmp?.entries == null) variables.push(new Variable("simulator PMP", "unknown"));
      else for (const entry of protection.pmp.entries) {
        variables.push(new Variable(`simulator PMP ${entry.index ?? "unknown"}`, `config ${location(entry.config)} address CSR ${location(entry.address)}`));
      }
      response.body = { variables };
      this.sendResponse(response);
      return;
    }

    const variables = [
      new Variable("pc", state.pcHex),
      new Variable("instruction", state.instr),
      new Variable("cycles", String(state.cycles)),
      new Variable("retired", String(state.retired)),
      new Variable("halted", state.halted === null ? "no" : String(state.halted)),
      new Variable("trap", state.trap ?? "no"),
      new Variable("console", JSON.stringify(state.console)),
    ];
    response.body = { variables };
    this.sendResponse(response);
  }

  /** The hex viewer's data: any byte range, read a word at a time from the bus. */
  protected async readMemoryRequest(
    response: DebugProtocol.ReadMemoryResponse,
    args: DebugProtocol.ReadMemoryArguments,
  ): Promise<void> {
    const engine = this.engine;
    if (engine === undefined) {
      this.sendErrorResponse(response, 1002, "no session");
      return;
    }
    try {
      const count = args.count;
      if (count <= 0 || count > 1 << 16) {
        throw new Error(`cannot read ${count} bytes at once`);
      }
      const at = address(args.memoryReference) + (args.offset ?? 0);
      // The bus answers in words, so the read is padded out to word boundaries and cut back.
      const start = at - (at % 4);
      const bytes = new Uint8Array(count);
      for (let wordAt = start; wordAt < at + count; wordAt += 4) {
        const { word } = await engine.peek(wordAt);
        for (let i = 0; i < 4; i++) {
          const target = wordAt + i - at;
          if (target >= 0 && target < count) {
            bytes[target] = (word >>> (8 * i)) & 0xff;
          }
        }
      }
      response.body = {
        address: `0x${at.toString(16)}`,
        data: Buffer.from(bytes).toString("base64"),
      };
      this.sendResponse(response);
    } catch (error) {
      this.sendErrorResponse(response, 1003, String(error));
    }
  }

  /** The editor's disassembly view, decoded by the same table the hardware uses. */
  protected async disassembleRequest(
    response: DebugProtocol.DisassembleResponse,
    args: DebugProtocol.DisassembleArguments,
  ): Promise<void> {
    const engine = this.engine;
    if (engine === undefined) {
      this.sendErrorResponse(response, 1002, "no session");
      return;
    }
    try {
      const at = address(args.memoryReference) + (args.offset ?? 0);
      const start = at + (args.instructionOffset ?? 0) * 4;
      const { instructions } = await engine.disassemble(start, args.instructionCount ?? CODE_LINES);
      response.body = {
        instructions: instructions.map((instruction) => ({
          address: instruction.addrHex,
          instruction: instruction.text,
          instructionBytes: instruction.wordHex.slice(2),
        })),
      };
      this.sendResponse(response);
    } catch (error) {
      this.sendErrorResponse(response, 1003, String(error));
    }
  }

  protected async evaluateRequest(
    response: DebugProtocol.EvaluateResponse,
    args: DebugProtocol.EvaluateArguments,
  ): Promise<void> {
    const state = this.state;
    const engine = this.engine;
    if (state === undefined || engine === undefined) {
      this.sendErrorResponse(response, 1002, "no session");
      return;
    }

    const text = args.expression.trim();
    const backend = /^protection (none|recording|unsupported|pocket-pmp-sim)$/.exec(text);
    const pmp = /^pmp (address|config) (\d+) (0x[0-9a-f]+|[0-9]+)$/i.exec(text);
    if (backend !== null || pmp !== null) {
      try {
        if (backend !== null) {
          const selection = backend[1];
          if (!isProtectionBackend(selection)) throw new Error("invalid debugger backend");
          this.state = await engine.protection(selection);
        } else if (pmp !== null) {
          const bank = pmp[1].toLowerCase() === "address" ? "address" : "config";
          this.state = await engine.pmp(bank, Number(pmp[2]), pmp[3]);
        }
        await this.publish();
        this.say(response, "simulator protection updated");
      } catch (error) {
        this.sendErrorResponse(response, 1003, String(error));
      }
      return;
    }
    const register = /^x(\d{1,2})$/.exec(text);
    if (register !== null) {
      const value = state.regs[Number(register[1])] ?? 0;
      this.answer(response, hex32(value), value);
      return;
    }
    if (text === "pc") {
      this.answer(response, state.pcHex, state.pc);
      return;
    }

    // A device register the table declares, by name — so `mtime` in the Watch pane reads the
    // machine instead of a copy of it. The value is the device's own formatting, not a number.
    const watch = this.hooks.watches.find(
      (candidate) => candidate.name === text || `${candidate.region}.${candidate.name}` === text,
    );
    if (watch !== undefined) {
      response.body = { result: await this.reading(watch), type: "device", variablesReference: 0 };
      this.sendResponse(response);
      return;
    }

    // `help` and the two verbs that are easier to type than to click.
    if (text === "help") {
      this.say(
        response,
        "xN · pc · mem[0xADDR] · <device register> · regs · disasm [n]",
      );
      return;
    }
    if (text === "regs") {
      const rows: string[] = [];
      for (let at = 0; at < 32; at += 4) {
        rows.push(
          state.regs
            .slice(at, at + 4)
            .map((value, i) => `x${at + i}=${hex32(value)}`)
            .join(" "),
        );
      }
      this.say(response, rows.join("\n"));
      return;
    }
    if (text === "disasm" || text.startsWith("disasm ")) {
      const asked = Number(text.slice("disasm".length).trim() || "8");
      const count = Number.isFinite(asked) ? asked : 8;
      try {
        const { instructions } = await engine.disassemble(state.pc, count);
        this.say(
          response,
          instructions.map((word) => `${word.addrHex}  ${word.text}`).join("\n"),
        );
      } catch (error) {
        this.sendErrorResponse(response, 1003, String(error));
      }
      return;
    }

    // `mem[0x8000_0000]`, `*0x80000000`, or a bare address.
    const address = /^(?:mem\[|\\*)?\s*(0x[0-9a-fA-F_]+|\d+)\s*\]?$/.exec(text);    if (address !== null) {
      const at = Number(address[1].replaceAll("_", ""));
      try {
        const { word, wordHex } = await engine.peek(at);
        this.answer(response, wordHex, word);
      } catch (error) {
        this.sendErrorResponse(response, 1003, String(error));
      }
      return;
    }

    this.sendErrorResponse(response, 1004, `crawdad: cannot evaluate "${text}"`);
  }

  private answer(response: DebugProtocol.EvaluateResponse, result: string, value: number): void {
    response.body = { result, type: "word", variablesReference: 0, memoryReference: String(value) };
    this.sendResponse(response);
  }

  protected async continueRequest(response: DebugProtocol.ContinueResponse): Promise<void> {
    this.sendResponse(response);
    await this.resume(this.budget);
  }

  protected async nextRequest(response: DebugProtocol.NextResponse): Promise<void> {
    await this.stepOnce(response);
  }

  protected async stepInRequest(response: DebugProtocol.StepInResponse): Promise<void> {
    await this.stepOnce(response);
  }

  protected async stepOutRequest(response: DebugProtocol.StepOutResponse): Promise<void> {
    await this.stepOnce(response);
  }

  /** One instruction, whatever verb asked for it: there are no frames to step in or out of. */
  private async stepOnce(response: DebugProtocol.Response): Promise<void> {
    try {
      const engine = this.engine;
      if (engine === undefined) {
        this.sendErrorResponse(response, 1002, "no session");
        return;
      }
      this.state = await engine.step();
      this.sendResponse(response);
      await this.publish();
      this.stopped(reasonAfter(this.state));
    } catch (error) {
      this.sendErrorResponse(response, 1005, String(error));
    }
  }

  /** Write a register. The variables pane makes every name editable, so the write is honoured. */
  protected async setVariableRequest(
    response: DebugProtocol.SetVariableResponse,
    args: DebugProtocol.SetVariableArguments,
  ): Promise<void> {
    const engine = this.engine;
    if (engine === undefined) {
      this.sendErrorResponse(response, 1002, "no session");
      return;
    }
    if (args.variablesReference !== REGISTER) {
      this.sendErrorResponse(response, 1007, "crawdad: only the register file can be written");
      return;
    }
    const register = /^x(\d{1,2})/.exec(args.name);
    const value = Number(args.value.trim());
    if (register === null || !Number.isFinite(value)) {
      this.sendErrorResponse(response, 1008, `crawdad: cannot write ${args.name} = ${args.value}`);
      return;
    }
    const index = Number(register[1]);
    try {
      this.state = await engine.set(index, value >>> 0);
      response.body = { value: hex32(this.state.regs[index] ?? 0) };
      this.sendResponse(response);
      await this.publish();
    } catch (error) {
      this.sendErrorResponse(response, 1005, String(error));
    }
  }

  /** What trapped, for the editor's exception pane. There is exactly one kind: a trap. */
  protected exceptionInfoRequest(
    response: DebugProtocol.ExceptionInfoResponse,
    _args: DebugProtocol.ExceptionInfoArguments,
  ): void {
    const trap = this.state?.trap;
    if (trap === null || trap === undefined) {
      this.sendErrorResponse(response, 1009, "crawdad: the machine is not trapping");
      return;
    }
    response.body = {
      exceptionId: "trap",
      description: trap,
      breakMode: "always",
      details: { message: trap, typeName: "Trap" },
    };
    this.sendResponse(response);
  }

  protected pauseRequest(response: DebugProtocol.PauseResponse): void {
    this.stopRequested = true;
    this.sendResponse(response);
  }

  protected async disconnectRequest(response: DebugProtocol.DisconnectResponse): Promise<void> {
    this.engine?.kill();
    this.engine = undefined;
    this.sendResponse(response);
    this.sendEvent(new TerminatedEvent());
  }

  protected terminateRequest(response: DebugProtocol.TerminateResponse): void {
    this.engine?.kill();
    this.engine = undefined;
    this.sendResponse(response);
    this.sendEvent(new TerminatedEvent());
  }

  /** Run in slices so a pause, a breakpoint or a halt can interrupt a long continue. */
  private async resume(budget: number): Promise<void> {
    const engine = this.engine;
    if (engine === undefined || this.running) {
      return;
    }
    this.running = true;
    this.stopRequested = false;
    let left = budget;
    try {
      while (left > 0 && !this.stopRequested) {
        const slice = Math.min(2000, left);
        const state = await engine.run(slice, [...this.breakpoints]);
        this.state = state;
        left -= state.ran ?? 0;
        if (state.halted !== null) {
          await this.publish();
          this.stopped("exited");
          return;
        }
        if (state.trap !== null) {
          await this.publish();
          this.stopped("exception");
          return;
        }
        if (this.breakpoints.has(state.pc) || (state.ran ?? 0) < slice) {
          await this.publish();
          this.stopped("breakpoint");
          return;
        }
      }
      await this.publish();
      this.stopped(this.stopRequested ? "pause" : "step");
    } finally {
      this.running = false;
    }
  }

  /** What the Debug Console accepts, said once when the machine starts. */
  private banner(): void {
    this.sendEvent(
      new OutputEvent(
        // Which program, then the verbs. Both sentences are the model's and the adapter's: the
        // image line is the same string the RAM view prints, so a stale one is impossible.
        `Crawdad: running ${this.hooks.image}\n` +
          "  xN · pc · mem[0x0] · <device register> · regs · disasm [n]\n",
        "console",
      ),
    );
  }

  /** An answer that is text, not a word: `help`, `regs`, a disassembly. */
  private say(response: DebugProtocol.EvaluateResponse, text: string): void {
    response.body = { result: text, type: "text", variablesReference: 0 };
    this.sendResponse(response);
  }

  private stopped(reason: string): void {    // The machine stopping *is* the exit: tell the editor the code before the stop, so the
    // console and the toolbar say "exited with 0" instead of "paused".
    if (reason === "exited" && this.state?.halted !== null && this.state?.halted !== undefined) {
      if (!this.exited) {
        this.exited = true;
        this.sendEvent(new ExitedEvent(this.state.halted));
      }
    }
    const stopped = new StoppedEvent(reason, 1);
    (stopped.body as DebugProtocol.StoppedEvent["body"]).allThreadsStopped = true;
    this.sendEvent(stopped);
  }

  /** One device register, read the way the device answers: 32 bits, or two words for 64. */
  private async reading(watch: Watch): Promise<string> {
    const engine = this.engine;
    if (engine === undefined) {
      return "—";
    }
    try {
      const low = await engine.peek(watch.address);
      if (watch.width <= 32) {
        return low.wordHex;
      }
      const high = await engine.peek(watch.address + 4);
      const value = (BigInt(high.word) << 32n) | BigInt(low.word);
      return `0x${value.toString(16).padStart(16, "0")}`;
    } catch {
      return "—";
    }
  }

  private async readWatches(): Promise<Reading[]> {
    return Promise.all(
      this.hooks.watches.map(async (watch) => ({ ...watch, hex: await this.reading(watch) })),
    );
  }

  /** Hand the state, the trace, the devices and the code to whoever is listening. */
  private async publish(): Promise<void> {
    if (this.state === undefined || this.engine === undefined) {
      return;
    }
    const state = this.state;
    // The console is output, so it leaves as output: the Debug Console shows a program print
    // as it happens instead of an array re-read on every stop. It is `stdout`, not `console`: the
    // two channels are different facts — what the *program* said, and what the *debugger* is
    // narrating — and a harness or a log filter can tell them apart without parsing prose.
    if (state.console.length > this.emitted) {
      this.sendEvent(new OutputEvent(state.console.slice(this.emitted), "stdout"));
      this.emitted = state.console.length;
    }
    // …and the console is also the run log: one line per stop, so the console reads as a
    // history of where the machine has been. A re-publish of the same stop says nothing.
    const line = `${state.pcHex}  ${state.instr}   · ${state.retired} retired`;
    if (line !== this.announced) {
      this.announced = line;
      this.sendEvent(new OutputEvent(`${line}\n`, "console"));
    }
    try {
      this.steps = (await this.engine.trace()).steps;
    } catch {
      this.steps = [];
    }
    let code: Word[] = [];
    try {
      code = (await this.engine.disassemble(state.pc, CODE_LINES)).instructions;
    } catch {
      code = [];
    }
    const changed = state.regs
      .map((value, index) => (this.previous[index] === value ? -1 : index))
      .filter((index) => index >= 0);
    this.previous = [...state.regs];
    this.hooks.report({
      state,
      steps: this.steps,
      devices: await this.readWatches(),
      code,
      changed,
    });
  }
}

/** A stop is named by what it stopped on: an exit and a trap are not a step. */
function reasonAfter(state: State | undefined): string {
  if (state?.halted !== null && state?.halted !== undefined) {
    return "exited";
  }

  if (state?.trap !== null && state?.trap !== undefined) {
    return "exception";
  }
  return "step";
}

function isProtectionBackend(value: string): value is ProtectionBackend {
  return value === "none" || value === "recording" || value === "unsupported" || value === "pocket-pmp-sim";
}

/** A DAP memory reference is a decimal or `0x` string, and it is the editor's to choose. */
function address(reference: string): number {
  const value = Number(reference.trim());
  if (!Number.isFinite(value)) {
    throw new Error(`crawdad: cannot read "${reference}" as an address`);
  }
  return value;
}
