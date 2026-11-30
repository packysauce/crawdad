// The signal trace: what the machine did, last few hundred instructions.
//
// A waveform needs a scope and a clock; a debugger window needs the shape of the last steps —
// where the pc went, which instructions wrote, which ones jumped — and the console, because on
// this machine the console is the print statement. The debugger pushes a state in; the view
// rebuilds. Small enough that rebuilding is cheaper than diffing.

import * as vscode from "vscode";

import { pageFor } from "./assets";
import { nonce, webviewDocument } from "./webview";

export interface Step {
  pc: number;
  pcHex: string;
  cycle: number;
  instr: string;
  wrote: boolean;
  jumped: boolean;
}

export interface TraceState {
  /** The role block, so the window inherits the theme like every other page. */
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

export class TraceView implements vscode.WebviewViewProvider {
  private view?: vscode.WebviewView;
  private state?: TraceState;

  constructor(private readonly context: vscode.ExtensionContext) {}

  async resolveWebviewView(view: vscode.WebviewView): Promise<void> {
    this.view = view;
    view.webview.options = { enableScripts: true, localResourceRoots: [] };
    await this.draw();
  }

  /** The debugger's latest state; nothing at all clears the window. */
  async show(state?: TraceState): Promise<void> {
    this.state = state;
    await this.draw();
  }

  private async draw(): Promise<void> {
    if (this.view === undefined) {
      return;
    }
    const empty: TraceState = {
      css: this.state?.css ?? "",
      steps: [],
      console: "",
      pc: 0,
      pcHex: "0x00000000",
      instr: "no session",
      cycles: 0,
      retired: 0,
      halted: null,
      trap: null,
    };
    const state = this.state ?? empty;
    try {
      const page = await pageFor(
        this.context.extensionPath,
        JSON.stringify(state),
        "trace.css",
        "trace-app.js",
        "crawdadTrace",
      );
      this.view.webview.html = webviewDocument(page, nonce());
    } catch (error) {
      this.view.webview.html = `<pre>${String(error)}</pre>`;
    }
  }
}
