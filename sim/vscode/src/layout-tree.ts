// The memory map as a tree: a region is a node, its registers are its children.
//
// This is the shape the editor already knows how to draw — collapsing, keyboard navigation,
// icons, a description column — which is why the same facts are worth reading twice: the page
// for reading, the tree for walking. The region the pc is in is marked while a session runs, so
// the map answers "where am I" without opening a panel.

import * as vscode from "vscode";

import type { Register, Region } from "./model";

export type Entry =
  | { kind: "region"; region: Region }
  | { kind: "register"; region: Region; register: Register };

export class LayoutTree implements vscode.TreeDataProvider<Entry> {
  private readonly changed = new vscode.EventEmitter<void>();
  readonly onDidChangeTreeData = this.changed.event;
  /** The region holding the pc, while a session is running. */
  private live?: string;

  constructor(private readonly regions: () => Promise<Region[]>) {}

  refresh(): void {
    this.changed.fire();
  }

  /** The debugger's step: one region lights up, and the previous one goes out. */
  setLive(region?: string): void {
    if (this.live === region) {
      return;
    }
    this.live = region;
    this.changed.fire();
  }

  async getChildren(entry?: Entry): Promise<Entry[]> {
    if (entry === undefined) {
      const regions = await this.regions();
      return regions.map((region) => ({ kind: "region" as const, region }));
    }
    if (entry.kind === "region") {
      return entry.region.registers.map((register) => ({
        kind: "register" as const,
        region: entry.region,
        register,
      }));
    }
    return [];
  }

  getTreeItem(entry: Entry): vscode.TreeItem {
    if (entry.kind === "register") {
      const item = new vscode.TreeItem(entry.register.name, vscode.TreeItemCollapsibleState.None);
      item.description = `${entry.register.offset} · ${entry.register.width} bits`;
      item.iconPath = new vscode.ThemeIcon("symbol-field");
      item.tooltip = `${entry.region.name}.${entry.register.name} at ${entry.register.addressHex}`;
      item.command = {
        command: "crawdad.region.copy",
        title: "Copy address",
        arguments: [entry.register.addressHex],
      };
      return item;
    }

    const { region } = entry;
    const here = this.live === region.name;
    const item = new vscode.TreeItem(
      region.name,
      region.registers.length > 0
        ? vscode.TreeItemCollapsibleState.Collapsed
        : vscode.TreeItemCollapsibleState.None,
    );
    // The size and the base are what you scan the tree for; the pc marker is the one thing
    // that changes while the machine runs.
    item.description = `${region.size} · ${region.baseHex}${here ? " · pc" : ""}`;
    item.id = region.name;
    item.iconPath = here
      ? new vscode.ThemeIcon("debug-breakpoint", new vscode.ThemeColor("charts.orange"))
      : new vscode.ThemeIcon(
          !region.live ? "circle-slash" : region.kind === "ram" ? "database" : "circuit-board",
        );
    const tooltip = new vscode.MarkdownString(
      `**${region.name}** — ${region.baseHex} .. ${region.endHex}\n\n${region.doc}\n\n` +
        `_${region.device ?? "nothing answers here"} · ${region.kind === "ram" ? "memory" : "registers"} · ${region.size}_`,
    );
    item.tooltip = tooltip;
    item.contextValue = region.live ? "region.live" : "region.dark";
    item.command = {
      command: "crawdad.region.copy",
      title: "Copy address",
      arguments: [region.baseHex],
    };
    return item;
  }
}
