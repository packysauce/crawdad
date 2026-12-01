// The signal trace as a tree: what the machine just did, newest first.
//
// A waveform needs a scope and a clock; a debugger window needs the shape of the last steps —
// where the pc went, which instruction wrote, which one jumped — and the console, because on
// this machine the console is the print statement. The editor draws trees, so this is a tree:
// a console group whose children are its lines, then the recent instructions.
//
// It is the debug view's companion, not a replacement: the variables and the disassembly are
// where you inspect, and this is where you see the run.

import * as vscode from "vscode";

import type { Report } from "./debug";
import type { Step } from "./engine";

/** How many instructions the window keeps. The panel is wide, so the window is wider. */
const RECENT = 40;

type Entry =
  | { kind: "console"; lines: string[] }
  | { kind: "step"; step: Step; newest: boolean }
  | { kind: "text"; text: string };

export class TraceTree implements vscode.TreeDataProvider<Entry> {
  private readonly changed = new vscode.EventEmitter<void>();
  readonly onDidChangeTreeData = this.changed.event;
  private report?: Report;

  /** The debugger's latest state; nothing at all clears the window. */
  show(report?: Report): void {
    this.report = report;
    this.changed.fire();
  }

  getChildren(entry?: Entry): Entry[] {
    const report = this.report;
    if (entry === undefined) {
      const consoleText = report?.state.console ?? "";
      const steps = this.steps();
      return [
        { kind: "console", lines: consoleText.length === 0 ? [] : consoleText.split("\n").filter((line) => line.length > 0) },
        ...(steps.length === 0 && consoleText.length === 0
          ? ([{ kind: "text", text: "nothing has run yet" }] as Entry[])
          : steps.map((step, index) => ({ kind: "step" as const, step, newest: index === 0 }))),
      ];
    }
    if (entry.kind === "console") {
      return entry.lines.map((line) => ({ kind: "text" as const, text: line }));
    }
    return [];
  }

  getTreeItem(entry: Entry): vscode.TreeItem {
    if (entry.kind === "console") {
      const item = new vscode.TreeItem(
        "Console",
        entry.lines.length > 0
          ? vscode.TreeItemCollapsibleState.Expanded
          : vscode.TreeItemCollapsibleState.None,
      );
      item.iconPath = new vscode.ThemeIcon("terminal");
      item.description =
        entry.lines.length === 0 ? "(no output)" : entry.lines[entry.lines.length - 1];
      item.tooltip = entry.lines.length === 0 ? "The console has said nothing." : entry.lines.join("\n");
      item.id = "console";
      return item;
    }

    if (entry.kind === "step") {
      const { step } = entry;
      const item = new vscode.TreeItem(step.instr, vscode.TreeItemCollapsibleState.None);
      item.description = `${step.pcHex} · cycle ${step.cycle}`;
      item.iconPath = new vscode.ThemeIcon(
        step.wrote ? "arrow-swap" : step.jumped ? "arrow-right" : "debug-stackframe-dot",
        entry.newest ? new vscode.ThemeColor("charts.orange") : undefined,
      );
      item.tooltip = `cycle ${step.cycle}\n${step.pcHex}  ${step.instr}${
        step.wrote ? "\nwrote to the bus" : ""
      }${step.jumped ? "\nchanged the pc" : ""}`;
      item.contextValue = entry.newest ? "step.now" : "step";
      return item;
    }

    // A console line, or the empty state: text, and nothing pretending to be a control.
    return new vscode.TreeItem(entry.text, vscode.TreeItemCollapsibleState.None);
  }

  /** Newest first, and only what fits: the trace keeps the tail and the tree shows less of it. */
  private steps(): Step[] {
    const steps = this.report?.steps ?? [];
    return steps.slice(-RECENT).reverse();
  }
}
