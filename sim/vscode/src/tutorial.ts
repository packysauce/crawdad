// The tutorial: the loop in four steps, as a walkthrough the editor already knows how to show.
//
// It is `contributes.walkthroughs`, not a page we draw: VS Code opens it on first install,
// tracks which steps you have done (`onView:`, `onCommand:` events), and reopens it from the
// command palette. The prose lives in `package.json` with the steps, so this file is only the
// command that opens it and the id it needs.

import * as vscode from "vscode";

/** The walkthrough this extension contributes. The id is `<publisher>.<name>#<step set>`. */
export function walkthroughId(context: vscode.ExtensionContext): string {
  const pkg = context.extension.packageJSON as { publisher?: string; name?: string };
  return `${pkg.publisher ?? "packysauce"}.${pkg.name ?? "crawdad"}#crawdad.start`;
}

/** Open it at the first step, or show where you got to. */
export function openTutorial(context: vscode.ExtensionContext): Thenable<unknown> {
  return vscode.commands.executeCommand(
    "workbench.action.openWalkthrough",
    walkthroughId(context),
    false,
  );
}
