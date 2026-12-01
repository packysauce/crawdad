// The report, in two places: a view in the Crawdad container and a tab in the editor.
//
// Same document either way — the container's view is the narrow column, the tab is the wide
// page — because both are the same model drawn by the same app. The only difference is where
// the editor puts it. While a debug session runs, both also take the live value: the page folds
// it into its first paint and then updates the map in place, so the region the pc is in lights
// up without the tab being rebuilt.

import * as vscode from "vscode";

import { pageFor, type PageFiles } from "./assets";
import type { Source } from "./model";
import { nonce, webviewDocument } from "./webview";
import type { Live } from "./workbench";

const TITLE = "Crawdad";

/** The page's three parts: the shared IR renderer, the app, and the model's own stylesheet. */
const PAGE: PageFiles = { app: "app.js", entry: "crawdadRender", lib: "ir-app.js" };

/** The rendered document, from the model the extension already holds. */
async function document(
  context: vscode.ExtensionContext,
  source: Source,
  live: Live | undefined,
  refresh: boolean,
): Promise<string> {
  const { raw } = await source.load(refresh);
  return webviewDocument(
    await pageFor(context.extensionPath, withLive(raw, live), PAGE),
    nonce(),
  );
}

/** Fold the live value into the model text, so the first paint already knows the pc. */
function withLive(raw: string, live: Live | undefined): string {
  const model = JSON.parse(raw) as Record<string, unknown>;
  model["live"] = live ?? null;
  return JSON.stringify(model);
}

export class ReportView implements vscode.WebviewViewProvider {
  private view?: vscode.WebviewView;
  private live?: Live;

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
      this.view.webview.html = await document(this.context, this.source, this.live, refresh);
    } catch (error) {
      this.view.webview.html = `<pre>${String(error)}</pre>`;
    }
  }

  /** The debugger's latest step: the map follows the pc. */
  async update(live: Live): Promise<void> {
    this.live = live;
    await this.view?.webview.postMessage({ type: "live", live });
  }
}

/** The same page, as an editor tab — one tab, revealed rather than opened again. */
export class ReportPanel {
  private static current?: ReportPanel;
  private live?: Live;

  static open(context: vscode.ExtensionContext, source: Source, live?: Live): ReportPanel {
    if (ReportPanel.current !== undefined) {
      const existing = ReportPanel.current;
      existing.panel.reveal();
      if (live !== undefined) {
        void existing.update(live);
      }
      return existing;
    }
    const panel = vscode.window.createWebviewPanel(
      "crawdad.report",
      TITLE,
      vscode.ViewColumn.Active,
      { enableScripts: true, localResourceRoots: [], retainContextWhenHidden: true },
    );
    ReportPanel.current = new ReportPanel(panel, context, source, live);
    return ReportPanel.current;
  }

  /** The open tab, if there is one; the refresh command cares and the palette does not. */
  static existing(): ReportPanel | undefined {
    return ReportPanel.current;
  }

  private constructor(
    private readonly panel: vscode.WebviewPanel,
    private readonly context: vscode.ExtensionContext,
    private readonly source: Source,
    live?: Live,
  ) {
    this.live = live;
    panel.webview.onDidReceiveMessage(
      (message: unknown) => {
        if (message === "refresh") {
          void this.refresh(true);
        }
      },
      undefined,
      context.subscriptions,
    );
    panel.onDidDispose(() => {
      ReportPanel.current = undefined;
    });
    void this.refresh(false).catch((error: unknown) => {
      panel.dispose();
      void vscode.window.showErrorMessage(`Crawdad: ${String(error)}`);
    });
  }

  async refresh(refresh: boolean): Promise<void> {
    try {
      this.panel.webview.html = await document(this.context, this.source, this.live, refresh);
    } catch (error) {
      this.panel.dispose();
      void vscode.window.showErrorMessage(`Crawdad: ${String(error)}`);
    }
  }

  async update(live: Live): Promise<void> {
    this.live = live;
    await this.panel.webview.postMessage({ type: "live", live });
  }
}

/** The command's entry point: open it, or show the one already open. */
export function openReport(
  context: vscode.ExtensionContext,
  source: Source,
  live?: Live,
): ReportPanel {
  return ReportPanel.open(context, source, live);
}
