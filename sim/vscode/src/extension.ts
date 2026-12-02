// The extension: one container, the manifest's worth of commands, one debugger.
//
// The container is native — memory map, clocks and trace are all trees the editor draws
// itself — because a panel is the answer to "nothing here can say this", and everything here is a
// list with columns. The debugger is the ROM under the ISA simulator: the variables, the
// disassembly, the hex viewer and the console come from the editor's own debug UI, driven by the
// adapter in `debug.ts`.
//
// Registration goes through `registry.ts`, which walks `package.json` and refuses to start when
// the manifest and the implementations disagree. So this file names what exists once, next to the
// thing that implements it, and nothing here formats a fact or names a colour.

import * as vscode from "vscode";

import { KERNEL } from "./build";
import { ClockTree } from "./clocks-tree";
import { CrawdadSession, type Report } from "./debug";
import { LayoutTree } from "./layout-tree";
import { Source, type Model } from "./model";
import { registerAll } from "./registry";
import { openReport, ReportPanel } from "./report";
import { KernelBuild } from "./tasks";
import { TraceTree } from "./trace-tree";
import { openTutorial } from "./tutorial";
import { liveOf, watchesOf, type Live } from "./workbench";

/** The launch configuration the debugger offers. */
const LAUNCH: vscode.DebugConfiguration = {
  type: "crawdad",
  request: "launch",
  // The name is the answer to "what program?" — the image the kernel builds, or the built-in one
  // when it has not been built. It does not name a file: that fact belongs to the model.
  name: "Crawdad: run the image (os/kernel)",
  // F5 builds the image before it loads it. A compile error fails the task and no session starts,
  // which is the whole point: the debugger used to run whatever `kernel.bin` was last on disk.
  preLaunchTask: KERNEL.label,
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
    tree("crawdad.trace").description =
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

  let saidHow = false;
  const refresh = async (regenerate: boolean): Promise<void> => {
    const { model } = await source.load(regenerate);
    if (!saidHow) {
      saidHow = true;
      output.appendLine(
        `model: ${source.mode === "native" ? "in-process" : "cargo run"} · ${model.regions.length} regions`,
      );
    }
    apply(model);
    layout.refresh();
    await push(last);
  };

  /** The static side of the container: what the table says, before anything runs. */
  const apply = (model: Model): void => {
    // The header is the page's own tagline, formatted in Rust, not a count assembled here.
    tree("crawdad.regions").description = model.tagline;
    clockTree.refresh(model.clocks, model.interrupts);
  };

  const newSession = (model: Model): CrawdadSession =>
    new CrawdadSession({
      root: root ?? process.cwd(),
      log: (message) => output.appendLine(message),
      report: (update) => void push(update),
      watches: watchesOf(model),
      image: model.image,
    });

  // Everything the manifest promises, and the one place each promise is kept.
  const registered = registerAll(context, {
    commands: {
      "crawdad.report": () => {
        openReport(context, source, live);
      },
      "crawdad.refresh": () => refresh(true),
      "crawdad.region.copy": async (address?: string) => {
        if (address !== undefined) {
          await vscode.env.clipboard.writeText(address);
          void vscode.window.setStatusBarMessage(`Crawdad: copied ${address}`, 2000);
        }
      },
      "crawdad.debug.start": async () => {
        const folder = vscode.workspace.workspaceFolders?.[0];
        await vscode.debug.startDebugging(folder, LAUNCH);
      },
      "crawdad.tutorial": () => openTutorial(context),
    },
    trees: {
      "crawdad.regions": layout,
      "crawdad.clocks": clockTree,
      "crawdad.trace": trace,
    },
    webviews: {},
    tasks: {
      [KERNEL.type]: new KernelBuild(),
    },
  });

  const tree = (id: string): vscode.TreeView<unknown> => {
    const view = registered.trees.get(id);
    if (view === undefined) {
      throw new Error(`crawdad: no tree view ${id}`);
    }
    return view;
  };

  context.subscriptions.push(
    ...registered.disposables,

    // The debugger is not a contribution: a type, a launch config, and an adapter in-process.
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
