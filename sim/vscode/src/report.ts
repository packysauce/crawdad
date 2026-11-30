// The report, in two places: a view in the Crawdad container and a tab in the editor.
//
// Same document either way — the container's view is the narrow column, the tab is the wide
// page — because both are the same model drawn by the same app. The only difference is where
// the editor puts it.

import * as vscode from "vscode";

import { pageFor } from "./assets";
import type { Source } from "./model";
import { nonce, webviewDocument } from "./webview";

/** The rendered document, from the model the extension already holds. */
async function document(context: vscode.ExtensionContext, source: Source, refresh: boolean): Promise<string> {
  const { raw } = await source.load(refresh);
  return webviewDocument(await pageFor(context.extensionPath, raw, "report.css", "app.js"), nonce());
}

export class ReportView implements vscode.WebviewViewProvider {
  private view?: vscode.WebviewView;

  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly source: Source,
  ) {}

  async resolveWebviewView(view: vscode.WebviewView): Promise<void> {
    this.view = view;
    view.webview.options = { enableScripts: true, localResourceRoots: [] };
    await this.refresh(false);
  }

  async refresh(refresh: boolean): Promise<void> {
    if (this.view === undefined) {
      return;
    }
    try {
      this.view.webview.html = await document(this.context, this.source, refresh);
    } catch (error) {
      this.view.webview.html = `<pre>${String(error)}</pre>`;
    }
  }
}

/** The same page, as an editor tab. */
export async function openReport(
  context: vscode.ExtensionContext,
  source: Source,
  refresh: boolean,
): Promise<void> {
  const panel = vscode.window.createWebviewPanel(
    "crawdad.report",
    "Crawdad",
    vscode.ViewColumn.Active,
    { enableScripts: true, localResourceRoots: [], retainContextWhenHidden: true },
  );
  const draw = async (regenerate: boolean): Promise<void> => {
    panel.webview.html = await document(context, source, regenerate);
  };
  panel.webview.onDidReceiveMessage(
    (message: unknown) => {
      if (message === "refresh") {
        void draw(true);
      }
    },
    undefined,
    context.subscriptions,
  );
  try {
    await draw(refresh);
  } catch (error) {
    panel.dispose();
    void vscode.window.showErrorMessage(`Crawdad: ${String(error)}`);
  }
}
