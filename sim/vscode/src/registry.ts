// The manifest is the inventory.
//
// VS Code reads `contributes` before our code exists and has no way to see what we register
// afterwards, so the two halves drift silently: a view with no provider is an empty box, a
// command with no handler is a palette entry that does nothing, and a task definition with no
// provider is a `preLaunchTask` that never runs. There is no inventory API — so this walks the
// manifest the editor handed us, finds each implementation by id, and refuses to activate if
// either side has something the other does not know about.
//
// That inverts the usual direction: `package.json` says what exists, and a provider or handler
// that is not in it is a bug rather than dead code.

import * as vscode from "vscode";

type Handler = (...args: never[]) => unknown;

/** What this extension can answer for, by the id the manifest promised. */
export interface Implementations {
  commands: Record<string, Handler>;
  /** Trees, including the trace: a provider plus the view the editor makes from it. */
  trees: Record<string, vscode.TreeDataProvider<unknown>>;
  webviews: Record<string, vscode.WebviewViewProvider>;
  /** Task providers, by the definition type the manifest promises. */
  tasks: Record<string, vscode.TaskProvider>;
}

export interface Registered {
  disposables: vscode.Disposable[];
  /** The created views, so a caller can set a description or a badge. */
  trees: Map<string, vscode.TreeView<unknown>>;
}

interface ContributedView {
  id: string;
  type?: string;
}

function contributes(context: vscode.ExtensionContext): {
  commands: { command: string }[];
  views: Record<string, ContributedView[]>;
  taskDefinitions: { type: string }[];
} {
  const packageJSON = context.extension.packageJSON as {
    contributes?: {
      commands?: { command: string }[];
      views?: Record<string, ContributedView[]>;
      taskDefinitions?: { type: string }[];
    };
  };
  return {
    commands: packageJSON.contributes?.commands ?? [],
    views: packageJSON.contributes?.views ?? {},
    taskDefinitions: packageJSON.contributes?.taskDefinitions ?? [],
  };
}

/** Register everything, in both directions, and say which side is missing what. */
export function registerAll(
  context: vscode.ExtensionContext,
  implementations: Implementations,
): Registered {
  const manifest = contributes(context);
  const disposables: vscode.Disposable[] = [];
  const trees = new Map<string, vscode.TreeView<unknown>>();
  const seen = new Set<string>();

  for (const view of Object.values(manifest.views).flat()) {
    const webview = view.type === "webview";
    if (webview) {
      const provider = implementations.webviews[view.id];
      if (provider === undefined) {
        throw new Error(`crawdad: ${view.id} is contributed as a webview with no provider`);
      }
      disposables.push(vscode.window.registerWebviewViewProvider(view.id, provider));
    } else {
      const provider = implementations.trees[view.id];
      if (provider === undefined) {
        throw new Error(`crawdad: ${view.id} is contributed as a tree with no provider`);
      }
      const created = vscode.window.createTreeView(view.id, {
        treeDataProvider: provider,
        showCollapseAll: true,
      });
      trees.set(view.id, created);
      disposables.push(created);
    }
    seen.add(view.id);
  }

  for (const id of [...Object.keys(implementations.trees), ...Object.keys(implementations.webviews)]) {
    if (!seen.has(id)) {
      throw new Error(`crawdad: ${id} has a provider but is not contributed`);
    }
  }

  const handled = new Set<string>();
  for (const { command } of manifest.commands) {
    const handler = implementations.commands[command];
    if (handler === undefined) {
      throw new Error(`crawdad: ${command} is contributed with no handler`);
    }
    disposables.push(vscode.commands.registerCommand(command, handler));
    handled.add(command);
  }
  for (const id of Object.keys(implementations.commands)) {
    if (!handled.has(id)) {
      throw new Error(`crawdad: ${id} has a handler but is not contributed`);
    }
  }

  // Tasks are named by a launch configuration, not by a click, so a definition with no provider
  // is F5 that builds nothing — the failure is a stale image, not a missing item in a list.
  const defined = new Set(manifest.taskDefinitions.map((definition) => definition.type));
  for (const type of defined) {
    const provider = implementations.tasks[type];
    if (provider === undefined) {
      throw new Error(`crawdad: ${type} is contributed as a task with no provider`);
    }
    disposables.push(vscode.tasks.registerTaskProvider(type, provider));
  }
  for (const type of Object.keys(implementations.tasks)) {
    if (!defined.has(type)) {
      throw new Error(`crawdad: ${type} has a task provider but is not contributed`);
    }
  }

  return { disposables, trees };
}
