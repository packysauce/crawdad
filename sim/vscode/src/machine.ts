// The machine window: the debugger's state, laid out to be read at a glance.
//
// The editor's own panes are one column deep — the variables tree is a list, the disassembly
// view is a list. This window is the one place where the register file, the code around the pc,
// the device registers the table declares and the console sit side by side, and where what a
// stop changed is a highlight rather than a diff in your head.
//
// It is the same document machinery as the report and the trace: a payload, a stylesheet that
// names no colour, and an app that only lays out.

import * as vscode from "vscode";

import { pageFor } from "./assets";
import type { Report } from "./debug";
import type { Source } from "./model";
import { errorDocument, nonce, webviewDocument } from "./webview";
import { machinePayload } from "./workbench";

export class MachineView implements vscode.WebviewViewProvider {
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

  /** Every stop, and the empty state: the payload is the report the adapter just published. */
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
        JSON.stringify(machinePayload(model, this.report)),
        { app: "machine-app.js", entry: "crawdadMachine", css: "machine.css" },
      );
      this.view.webview.html = webviewDocument(page, nonce());
    } catch (error) {
      this.view.webview.html = errorDocument(String(error), nonce());
    }
  }
}
