// Clocks and interrupts as a tree: the two facts the layout page drew in its right-hand column.
//
// Native, because the editor already draws trees — grouping, keyboard, tooltips, theme icons —
// and because a clock is a name with two facts attached, which is what a tree is for. The page's
// job now is the tab: the map, the rows and the address space, side by side.

import * as vscode from "vscode";

import type { Clock, Irq } from "./model";

type Entry =
  | { kind: "group"; title: string; note: string; icon: string }
  | { kind: "clock"; clock: Clock }
  | { kind: "irq"; irq: Irq };

export class ClockTree implements vscode.TreeDataProvider<Entry> {
  private readonly changed = new vscode.EventEmitter<void>();
  readonly onDidChangeTreeData = this.changed.event;
  private clocks: Clock[] = [];
  private interrupts: Irq[] = [];

  refresh(clocks: Clock[], interrupts: Irq[]): void {
    this.clocks = clocks;
    this.interrupts = interrupts;
    this.changed.fire();
  }

  getChildren(entry?: Entry): Entry[] {
    if (entry === undefined) {
      return [
        { kind: "group", title: "Clocks", note: "what it runs on", icon: "pulse" },
        { kind: "group", title: "Interrupts", note: "what can stop it", icon: "bell" },
      ];
    }
    if (entry.kind === "group") {
      return entry.title === "Clocks"
        ? this.clocks.map((clock) => ({ kind: "clock" as const, clock }))
        : this.interrupts.map((irq) => ({ kind: "irq" as const, irq }));
    }
    return [];
  }

  getTreeItem(entry: Entry): vscode.TreeItem {
    if (entry.kind === "group") {
      const item = new vscode.TreeItem(entry.title, vscode.TreeItemCollapsibleState.Expanded);
      item.description = entry.note;
      item.iconPath = new vscode.ThemeIcon(entry.icon);
      item.id = entry.title;
      return item;
    }

    if (entry.kind === "clock") {
      const { clock } = entry;
      const item = new vscode.TreeItem(clock.name, vscode.TreeItemCollapsibleState.None);
      // Both halves are the table's: the frequency is formatted in Rust, the source is a pin or
      // a PLL branch already spelled out.
      item.description = `${clock.mhz} · ${clock.source}`;
      item.iconPath = new vscode.ThemeIcon(clock.pll ? "symbol-operator" : "symbol-ruler");
      item.tooltip = new vscode.MarkdownString(`**${clock.name}** — ${clock.mhz}\n\n${clock.doc}`);
      return item;
    }

    const { irq } = entry;
    const item = new vscode.TreeItem(irq.name, vscode.TreeItemCollapsibleState.None);
    item.description = `code ${irq.code}`;
    item.iconPath = new vscode.ThemeIcon("zap");
    item.tooltip = `${irq.name} raises mcause ${irq.code}`;
    return item;
  }
}
