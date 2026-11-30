// The extension: one command, one panel.
//
// It runs the same generator `make report` runs, and shows what it wrote. No second renderer,
// no duplicated facts — the panel is the file.

import { execFile } from "node:child_process";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { promisify } from "node:util";
import * as vscode from "vscode";

import { nonce, webviewDocument } from "./webview";

const run = promisify(execFile);

/** Where the report lands, relative to the repository root. */
const REPORT = join("docs", "11-progress.html");

/** The crate that writes it. */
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
    // The page is self-contained: no local resources, no remote loads.
    { enableScripts: true, localResourceRoots: [] },
  );

  const render = async (): Promise<void> => {
    panel.webview.html = webviewDocument(await generate(root), nonce());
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
 * Regenerate the page and return its text.
 *
 * The generator writes a file rather than a stdout stream because it also writes the Spade and
 * Kernel views; `--report` limits it to the one page that reads the working copy's history.
 */
async function generate(root: string): Promise<string> {
  await run("cargo", ["run", "--quiet", "--manifest-path", CRATE, "--", "--report"], {
    cwd: root,
    env: { ...process.env, CARGO_TARGET_DIR: join("riscv", "build", "soc") },
  });
  return readFile(join(root, REPORT), "utf8");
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
