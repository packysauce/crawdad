// The roadmap as a tree: what is built, and what is described and waiting.
//
// The two groups are the page's two columns; here they are collapsible, and the slice's change
// id lands in the description where you can copy it into `jj edit`.

import * as vscode from "vscode";

import type { Slice } from "./model";

type Entry = { kind: "group"; title: string; note: string } | { kind: "slice"; slice: Slice };

export class PlanTree implements vscode.TreeDataProvider<Entry> {
  private readonly changed = new vscode.EventEmitter<void>();
  readonly onDidChangeTreeData = this.changed.event;
  private slices: Slice[] = [];

  refresh(slices: Slice[]): void {
    this.slices = slices;
    this.changed.fire();
  }

  getChildren(entry?: Entry): Entry[] {
    if (entry === undefined) {
      return [
        { kind: "group", title: "Recent", note: "what is built, newest last" },
        { kind: "group", title: "Upcoming", note: "empty slices on the plans bookmark" },
      ];
    }
    if (entry.kind === "group") {
      const built = entry.title === "Recent";
      return this.slices
        .filter((slice) => slice.built === built)
        .map((slice) => ({ kind: "slice" as const, slice }));
    }
    return [];
  }

  getTreeItem(entry: Entry): vscode.TreeItem {
    if (entry.kind === "group") {
      const item = new vscode.TreeItem(entry.title, vscode.TreeItemCollapsibleState.Expanded);
      item.description = entry.note;
      item.iconPath = new vscode.ThemeIcon(entry.title === "Recent" ? "history" : "milestone");
      item.id = entry.title;
      return item;
    }

    const { slice } = entry;
    const item = new vscode.TreeItem(slice.title, vscode.TreeItemCollapsibleState.None);
    item.description = slice.built
      ? `${slice.change} · ${slice.files} files · +${slice.added} −${slice.removed}`
      : slice.change;
    item.iconPath = new vscode.ThemeIcon(slice.built ? "check" : "circle-outline");
    item.tooltip = `${slice.title}\n\nchange ${slice.change}`;
    item.contextValue = slice.built ? "slice.built" : "slice.ahead";
    return item;
  }
}
