// The extension: one container, four views, one debugger.
//
// The container is the machine: a memory map you can walk, the roadmap, the report page and the
// signal trace. The debugger is the ROM under the ISA simulator, which is why the trace window
// and the variables pane are looking at the same step.
//
// Nothing here formats a fact or names a colour — the model comes from the soc crate, and the
// pages inherit the editor's palette through the role block the model carries.

import * as vscode from "vscode";

import { CrawdadSession, type Report } from "./debug";
import { LayoutTree } from "./layout-tree";
import { Source } from "./model";
import { PlanTree } from "./plan-tree";
import { openReport, ReportView } from "./report";
import { TraceView } from "./trace";

/** The launch configuration the debugger offers. */
const LAUNCH: vscode.DebugConfiguration = {
  type: "crawdad",
  request: "launch",
  name: "Crawdad: run the ROM",
  stopOnEntry: true,
};

export function activate(context: vscode.ExtensionContext): void {
  const root = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
  const output = vscode.window.createOutputChannel("Crawdad");
  const status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 90);
  context.subscriptions.push(output, status);

  const source = new Source(root ?? process.cwd());
  const layout = new LayoutTree(async () => (await source.load()).model.regions);
  const plan = new PlanTree();
  const report = new ReportView(context, source);
  const trace = new TraceView(context);

  const refresh = async (regenerate: boolean): Promise<void> => {
    const { model } = await source.load(regenerate);
    plan.refresh(model.plan);
    layout.refresh();
    await report.refresh(regenerate);
  };

  /** The debugger's step, into the windows that draw it. */
  const onStop = async (update: Report): Promise<void> => {
    const { model } = await source.load();
    await trace.show({
      css: model.css,
      steps: update.steps,
      console: update.state.console,
      pc: update.state.pc,
      pcHex: update.state.pcHex,
      instr: update.state.instr,
      cycles: update.state.cycles,
      retired: update.state.retired,
      halted: update.state.halted,
      trap: update.state.trap,
    });
    status.text = `$(circuit-board) ${update.state.pcHex} · ${update.state.retired} instructions`;
    status.tooltip = update.state.instr;
    status.command = "crawdad.signals.focus";
    status.show();
  };

  const newSession = (): CrawdadSession =>
    new CrawdadSession({
      root: root ?? process.cwd(),
      log: (message) => output.appendLine(message),
      report: (update) => void onStop(update),
    });

  context.subscriptions.push(
    // The container: the page, the trace, and two trees.
    vscode.window.registerWebviewViewProvider("crawdad.layout", report),
    vscode.window.registerWebviewViewProvider("crawdad.signals", trace),
    vscode.window.registerTreeDataProvider("crawdad.regions", layout),
    vscode.window.registerTreeDataProvider("crawdad.plan", plan),

    vscode.commands.registerCommand("crawdad.report", () => openReport(context, source, false)),
    vscode.commands.registerCommand("crawdad.refresh", () => refresh(true)),
    vscode.commands.registerCommand("crawdad.region.copy", async (address?: string) => {
      if (address !== undefined) {
        await vscode.env.clipboard.writeText(address);
        void vscode.window.setStatusBarMessage(`Crawdad: copied ${address}`, 2000);
      }
    }),
    vscode.commands.registerCommand("crawdad.debug.start", async () => {
      const folder = vscode.workspace.workspaceFolders?.[0];
      await vscode.debug.startDebugging(folder, LAUNCH);
    }),

    // The debugger: a type, a launch config, and an adapter that lives in this process.
    vscode.debug.registerDebugConfigurationProvider("crawdad", {
      provideDebugConfigurations: () => [LAUNCH],
    }),
    vscode.debug.registerDebugAdapterDescriptorFactory("crawdad", {
      createDebugAdapterDescriptor: () =>
        new vscode.DebugAdapterInlineImplementation(newSession()),
    }),
  );

  // The trees and the page have something to say before a debug session exists.
  void refresh(false).catch((error: unknown) => output.appendLine(String(error)));

  // F5 should land on the machine, not on an empty window hunting the palette.
  if (context.extensionMode === vscode.ExtensionMode.Development) {
    void vscode.commands.executeCommand("crawdad.layout.focus");
  }
}

export function deactivate(): void {
  // Every disposable is in `context.subscriptions`; the adapter kills its own child.
}
