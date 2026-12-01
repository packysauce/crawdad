// The tutorial: the loop in four steps, as a walkthrough the editor already knows how to show.
//
// It is `contributes.walkthroughs`, not a page we draw: VS Code opens it on first install,
// tracks which steps you have done (`onView:`, `onCommand:` events), and reopens it from the
// command palette. The prose lives in `package.json` with the steps, so this file is only the
// command that opens it and the id it needs.
//
// Two things make the id: the extension's own id, and the walkthrough id from the manifest. The
// extension id comes from the editor rather than the publisher field, because that is the id the
// editor keys every contribution by — and an id it does not know makes `openWalkthrough` fall
// back to the plain Welcome page, which looks like "the command opened the welcome" rather than
// "the walkthrough is missing".

import * as vscode from "vscode";

/** The walkthrough this extension contributes: `<extension id>#<walkthrough id>`. */
export function walkthroughId(context: vscode.ExtensionContext): string {
  return `${context.extension.id}#crawdad.start`;
}

/** Open it at the first step, or show where you got to. */
export function openTutorial(context: vscode.ExtensionContext): Thenable<unknown> {
  return vscode.commands.executeCommand(
    "workbench.action.openWalkthrough",
    walkthroughId(context),
    false,
  );
}
