// The extension: one command, one panel, and no renderer of its own.
//
// It asks the soc crate for the model (`--json`), hands it to the webview with the app that
// draws it, and never touches the page again. Regenerating is re-running the generator, which is
// the same thing `make report` does — so the panel and the published page cannot disagree.

import { execFile } from "node:child_process";
import { join } from "node:path";
import { promisify } from "node:util";
import * as vscode from "vscode";

import { page } from "./assets";
import { nonce, webviewDocument } from "./webview";

const run = promisify(execFile);

/** The crate that owns the table. */
const CRATE = join("riscv", "soc", "Cargo.toml");

export function activate(context: vscode.ExtensionContext): void {
  context.subscriptions.push(
    vscode.commands.registerCommand("crawdad.report", () => showReport(context)),
  );

  // F5 should land on the page, not on an empty window hunting the palette. Only in a
  // development host: an installed extension waits to be asked.
  if (context.extensionMode === vscode.ExtensionMode.Development) {
    void showReport(context);
  }
}

async function showReport(context: vscode.ExtensionContext): Promise<void> {
  const root = workspaceRoot();
  if (root === undefined) {
    void vscode.window.showErrorMessage("Crawdad: open the crawdad repository first.");
    return;
  }

  const panel = vscode.window.createWebviewPanel(
    "crawdad.report",
    "Crawdad",
    vscode.ViewColumn.Active,
    // The document is self-contained: no local resources, no remote loads, nothing to allow.
    { enableScripts: true, localResourceRoots: [] },
  );

  const render = async (): Promise<void> => {
    const model = await generate(root);
    panel.webview.html = webviewDocument(
      await page(context.extensionPath, model),
      nonce(),
    );
  };

  panel.webview.onDidReceiveMessage(
    (message: unknown) => {
      if (message === "refresh") {
        void render();
      }
    },
    undefined,
    context.subscriptions,
  );

  try {
    await render();
  } catch (error) {
    panel.dispose();
    void vscode.window.showErrorMessage(`Crawdad: ${String(error)}`);
  }
}

/**
 * Ask the crate for the model.
 *
 * Stdout rather than a file: a page generated into the tree can go stale, and this one is only
 * ever as old as the panel showing it.
 */
async function generate(root: string): Promise<string> {
  const { stdout } = await run(
    "cargo",
    ["run", "--quiet", "--manifest-path", CRATE, "--", "--json"],
    {
      cwd: root,
      env: { ...process.env, CARGO_TARGET_DIR: join("riscv", "build", "soc") },
      maxBuffer: 8 * 1024 * 1024,
    },
  );
  return stdout;
}

function workspaceRoot(): string | undefined {
  const folders = vscode.workspace.workspaceFolders;
  if (folders === undefined || folders.length === 0) {
    return undefined;
  }
  return folders[0].uri.fsPath;
}

export function deactivate(): void {
  // Nothing to release: the panel owns its resources.
}
