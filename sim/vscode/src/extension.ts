// The extension: one container, four trees, one debugger.
//
// The container is native — the memory map, the clocks, the trace and the roadmap are all trees
// the editor draws itself — because a panel is the answer to "nothing here can say this", and
// almost everything here is a list with columns. The debugger is the ROM under the ISA
// simulator: the variables, the disassembly, the hex viewer and the console come from the
// editor's own debug UI, driven by the adapter in `debug.ts`.
//
// Nothing here formats a fact or names a colour.

import * as vscode from "vscode";

import { ClockTree } from "./clocks-tree";
import { CrawdadSession, type Report } from "./debug";
import { LayoutTree } from "./layout-tree";
import { Source, type Model } from "./model";
import { PlanTree } from "./plan-tree";
import { openReport, ReportPanel } from "./report";
import { TraceTree } from "./trace-tree";
import { openTutorial } from "./tutorial";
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
  const trace = new TraceTree();
  const plan = new PlanTree();

  // `createTreeView` rather than `registerTreeDataProvider` for the views that carry a summary:
  // the header is the page's own tagline, formatted in Rust, not a count assembled here.
  const regions = vscode.window.createTreeView("crawdad.regions", {
    treeDataProvider: layout,
    showCollapseAll: true,
  });
  const clocks = vscode.window.createTreeView("crawdad.clocks", {
    treeDataProvider: clockTree,
    showCollapseAll: true,
  });
  const steps = vscode.window.createTreeView("crawdad.trace", {
    treeDataProvider: trace,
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
    trace.show(update);
    steps.description =
      update === undefined ? undefined : `${update.steps.length} instructions seen`;
    await ReportPanel.existing()?.update(current);

    if (current.active) {
      status.text = `$(debug-alt) ${current.pcHex} · ${current.retired} instructions`;
      status.tooltip = `${current.instr}${current.region === null ? "" : ` · in ${current.region}`}`;
      status.command = "workbench.view.debug";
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
    // The container: four trees, all native.
    regions,
    clocks,
    steps,
    vscode.window.registerTreeDataProvider("crawdad.plan", plan),

    vscode.commands.registerCommand("crawdad.report", () => {
      openReport(context, source, live);
    }),
    vscode.commands.registerCommand("crawdad.refresh", () => refresh(true)),
    vscode.commands.registerCommand("crawdad.tutorial", () => openTutorial(context)),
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

    // F5 opens the debug view: variables, disassembly and the console are the inspection UI,
    // and the container is what you read between runs.
    vscode.debug.onDidStartDebugSession((session) => {
      if (session.type === "crawdad") {
        void vscode.commands.executeCommand("workbench.view.debug");
      }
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

  // A dev host is a first run: the tutorial opens once per folder, then the container does.
  // (An installed extension gets this from the editor's own "first install" behaviour.)
  if (context.extensionMode === vscode.ExtensionMode.Development) {
    void (async () => {
      if (context.workspaceState.get("crawdad.tutorialShown") !== true) {
        await context.workspaceState.update("crawdad.tutorialShown", true);
        await openTutorial(context);
      } else {
        // F5 should land on the machine, not on an empty window hunting the palette.
        await vscode.commands.executeCommand("crawdad.regions.focus");
      }
    })();
  }
}

export function deactivate(): void {
  // Every disposable is in `context.subscriptions`; the adapter kills its own child.
}
