// The debug adapter: DAP in, one instruction at a time out.
//
// VS Code brings the toolbar, the variables pane, the call stack and the keyboard shortcuts; all
// this file has to do is answer. There is no source to map, so a frame is an instruction and a
// breakpoint is an address — which is exactly what a machine with a ROM and no loader has.

import {
  InitializedEvent,
  LoggingDebugSession,
  Scope,
  Source,
  StackFrame,
  StoppedEvent,
  TerminatedEvent,
  Thread,
  Variable,
} from "@vscode/debugadapter";
import { DebugProtocol } from "@vscode/debugprotocol";

import { Engine, type State, type Step } from "./engine";

export interface LaunchArguments extends DebugProtocol.LaunchRequestArguments {
  /** Stop before the first instruction, the way a debugger usually starts. */
  stopOnEntry?: boolean;
  /** Addresses to stop at, for a config run outside the editor's own breakpoints. */
  breakpoints?: number[];
  /** How many instructions `continue` may run before it gives up and reports. */
  budget?: number;
}

/** Everything the session saw, for the trace window and the status bar. */
export interface Report {
  state: State;
  steps: Step[];
}

export interface SessionHooks {
  root: string;
  log: (message: string) => void;
  report: (report: Report) => void;
}

const REGISTER = 1;
const CORE = 2;

export class CrawdadSession extends LoggingDebugSession {
  private engine?: Engine;
  private state?: State;
  private steps: Step[] = [];
  private breakpoints = new Set<number>();
  private stopRequested = false;
  private running = false;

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
      supportsInstructionBreakpoints: true,
      supportsSingleThreadExecutionRequests: false,
    };
    this.sendResponse(response);
    this.sendEvent(new InitializedEvent());
  }

  protected async launchRequest(
    response: DebugProtocol.LaunchResponse,
    args: LaunchArguments,
  ): Promise<void> {
    try {
      this.engine = new Engine(this.hooks.root, this.hooks.log);
      this.breakpoints = new Set(args.breakpoints ?? []);
      this.state = await this.engine.reset();
      await this.publish();
      this.sendResponse(response);
      if (args.stopOnEntry ?? true) {
        this.stopped("entry");
      } else {
        await this.resume(args.budget ?? 10_000);
      }
    } catch (error) {
      this.sendErrorResponse(response, 1001, String(error));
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
    response.body = {
      scopes: [
        new Scope("Core", CORE, false),
        new Scope("Registers", REGISTER, false),
      ],
    };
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
      const named = ["zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2"];
      const variables = state.regs.map((value, index) => {
        const name = index < 8 ? `x${index}` : `x${index}`;
        const alias = index < named.length ? ` · ${named[index]}` : "";
        return new Variable(`${name}${alias}`, `0x${value.toString(16).padStart(8, "0")}`);
      });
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
    const register = /^x(\d{1,2})$/.exec(text);
    if (register !== null) {
      const value = state.regs[Number(register[1])] ?? 0;
      this.answer(response, `0x${value.toString(16).padStart(8, "0")}`, value);
      return;
    }
    if (text === "pc") {
      this.answer(response, state.pcHex, state.pc);
      return;
    }

    // `mem[0x8000_0000]`, `*0x80000000`, or a bare address.
    const address = /^(?:mem\[|\\*)?\s*(0x[0-9a-fA-F_]+|\d+)\s*\]?$/.exec(text);
    if (address !== null) {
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
    await this.resume(10_000);
  }

  protected async nextRequest(response: DebugProtocol.NextResponse): Promise<void> {
    try {
      this.state = await this.engine?.step();
      this.sendResponse(response);
      await this.publish();
      this.stopped("step");
    } catch (error) {
      this.sendErrorResponse(response, 1005, String(error));
    }
  }

  protected async stepInRequest(response: DebugProtocol.StepInResponse): Promise<void> {
    await this.nextRequest(response as unknown as DebugProtocol.NextResponse);
  }

  protected async stepOutRequest(response: DebugProtocol.StepOutResponse): Promise<void> {
    await this.nextRequest(response as unknown as DebugProtocol.NextResponse);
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

  private stopped(reason: string): void {
    this.sendEvent(new StoppedEvent(reason, 1));
  }

  /** Hand the state and the trace to whoever is listening; both windows draw from it. */
  private async publish(): Promise<void> {
    if (this.state === undefined || this.engine === undefined) {
      return;
    }
    try {
      this.steps = (await this.engine.trace()).steps;
    } catch {
      this.steps = [];
    }
    this.hooks.report({ state: this.state, steps: this.steps });
  }
}
