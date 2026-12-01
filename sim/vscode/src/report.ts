// The report, as an editor tab.
//
// The container's sidebar is native now — the memory map, the clocks and the roadmap are trees —
// so the page has one home: a tab, where a wide page belongs. While a debug session runs the tab
// also takes the live value, and later stops are a message rather than a rebuild, so the open
// region and the chosen tab survive.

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
      vscode.ViewColumn.Beside,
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
