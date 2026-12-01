// The signal trace: what the machine did, last few hundred instructions.
//
// A waveform needs a scope and a clock; a debugger window needs the shape of the last steps —
// where the pc went, which instructions wrote, which ones jumped — and the console, because on
// this machine the console is the print statement. The debugger pushes a state in; the view
// rebuilds. Small enough that rebuilding is cheaper than diffing.

import * as vscode from "vscode";

import { pageFor } from "./assets";
import type { Report } from "./debug";
import type { Source } from "./model";
import { errorDocument, nonce, webviewDocument } from "./webview";
import { traceState } from "./workbench";

export class TraceView implements vscode.WebviewViewProvider {
  private view?: vscode.WebviewView;
  private report?: Report;

  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly source: Source,
  ) {}

  async resolveWebviewView(view: vscode.WebviewView): Promise<void> {
    this.view = view;
    view.webview.options = { enableScripts: true, localResourceRoots: [] };
    await this.draw();
  }

  /** The debugger's latest state; nothing at all clears the window. */
  async show(report?: Report): Promise<void> {
    this.report = report;
    await this.draw();
  }

  private async draw(): Promise<void> {
    if (this.view === undefined) {
      return;
    }
    try {
      const { model } = await this.source.load();
      const page = await pageFor(
        this.context.extensionPath,
        JSON.stringify(traceState(model.css, this.report)),
        { app: "trace-app.js", entry: "crawdadTrace", css: "trace.css" },
      );
      this.view.webview.html = webviewDocument(page, nonce());
    } catch (error) {
      this.view.webview.html = errorDocument(String(error), nonce());
    }
  }
}
