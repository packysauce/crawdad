// The extension: one container, five views, one debugger.
//
// The container is native: the memory map, the clocks and the roadmap are trees the editor
// already knows how to draw, and the two things that need a canvas — the machine window and the
// signal trace — are webviews. The report is a tab, where a wide page belongs.
//
// The debugger is the ROM under the ISA simulator, and every view is redrawn from the one
// `Report` the adapter publishes on each stop, which is why the trace, the registers and the map
// are never looking at different steps. Nothing here formats a fact or names a colour.

import * as vscode from "vscode";

import { ClockTree } from "./clocks-tree";
import { CrawdadSession, type Report } from "./debug";
import { LayoutTree } from "./layout-tree";
import { MachineView } from "./machine";
import { Source, type Model } from "./model";
import { PlanTree } from "./plan-tree";
import { openReport, ReportPanel } from "./report";
import { TraceView } from "./trace";
import { liveOf, watchesOf, type Live } from "./workbench";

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
  const clockTree = new ClockTree();
  const plan = new PlanTree();
  const trace = new TraceView(context, source);
  const machine = new MachineView(context, source);

  // `createTreeView` rather than `registerTreeDataProvider` for the two that carry a summary:
  // the header is the page's own tagline, formatted in Rust, not a count assembled here.
  const regions = vscode.window.createTreeView("crawdad.regions", {
    treeDataProvider: layout,
    showCollapseAll: true,
  });
  const clocks = vscode.window.createTreeView("crawdad.clocks", {
    treeDataProvider: clockTree,
    showCollapseAll: true,
  });

  /** The last thing the debugger published, so a model refresh does not blank the views. */
  let last: Report | undefined;
  let live: Live | undefined;

  /**
   * The one fan-out: the debugger's stop goes to every view, and to the editor's status bar.
   * `undefined` is the state before a session and after it ends — the views say so.
   */
  const push = async (update?: Report): Promise<void> => {
    last = update;
    const { model } = await source.load();
    const current = liveOf(model, update);
    live = current;
    layout.setLive(current.region ?? undefined);
    await Promise.all([
      trace.show(update),
      machine.show(update),
      ReportPanel.existing()?.update(current),
    ]);

    if (current.active) {
      status.text = `$(circuit-board) ${current.pcHex} · ${current.retired} instructions`;
      status.tooltip = `${current.instr}${current.region === null ? "" : ` · in ${current.region}`}`;
      status.command = "crawdad.regions.focus";
      status.show();
    } else {
      status.hide();
    }
  };

  const refresh = async (regenerate: boolean): Promise<void> => {
    const { model } = await source.load(regenerate);
    apply(model);
    plan.refresh(model.plan);
    layout.refresh();
    await ReportPanel.existing()?.refresh(regenerate);
    await push(last);
  };

  /** The static side of the container: what the table says, before anything runs. */
  const apply = (model: Model): void => {
    regions.description = model.tagline;
    clockTree.refresh(model.clocks, model.interrupts);
  };

  const newSession = (model: Model): CrawdadSession =>
    new CrawdadSession({
      root: root ?? process.cwd(),
      log: (message) => output.appendLine(message),
      report: (update) => void push(update),
      watches: watchesOf(model),
    });

  context.subscriptions.push(
    // The container: two canvases, three trees.
    vscode.window.registerWebviewViewProvider("crawdad.machine", machine),
    vscode.window.registerWebviewViewProvider("crawdad.signals", trace),
    regions,
    clocks,
    vscode.window.registerTreeDataProvider("crawdad.plan", plan),

    vscode.commands.registerCommand("crawdad.report", () => {
      openReport(context, source, live);
    }),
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
      createDebugAdapterDescriptor: async () => {
        const { model } = await source.load();
        return new vscode.DebugAdapterInlineImplementation(newSession(model));
      },
    }),

    // A finished session leaves the views showing why it finished, and the bar empty.
    vscode.debug.onDidTerminateDebugSession((session) => {
      if (session.type === "crawdad") {
        void push(undefined);
      }
    }),
  );

  // The trees have something to say before a debug session exists.
  void refresh(false).catch((error: unknown) => output.appendLine(String(error)));

  // F5 should land on the machine, not on an empty window hunting the palette.
  if (context.extensionMode === vscode.ExtensionMode.Development) {
    void vscode.commands.executeCommand("crawdad.regions.focus");
  }
}

export function deactivate(): void {
  // Every disposable is in `context.subscriptions`; the adapter kills its own child.
}
