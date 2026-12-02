// The build, as a task the editor runs before it launches.
//
// A launch configuration names a `preLaunchTask`, so pressing F5 builds the image and then debugs
// *that* image; a compile error fails the task and no session starts, instead of a session on the
// previous `kernel.bin`. The label lives in `build.ts`, next to the command, because the manifest
// and the launch configurations all name the same task — `scripts/check.mjs` and
// `scripts/activate.mjs` compare every copy against it rather than trusting three copies of a
// string.

import * as vscode from "vscode";

import { KERNEL } from "./build";
import { resolveCargo } from "./cargo";

function kernelTask(): vscode.Task {
  const folder = vscode.workspace.workspaceFolders?.[0];
  // The workspace root is where `make` would have run, and `soc` finds the repository from there.
  const execution = new vscode.ProcessExecution(resolveCargo(), [...KERNEL.args], {
    cwd: folder?.uri.fsPath ?? process.cwd(),
  });
  const task = new vscode.Task(
    { type: KERNEL.type, job: KERNEL.job },
    folder ?? vscode.TaskScope.Workspace,
    KERNEL.label,
    KERNEL.type,
    execution,
    [`$${KERNEL.matcher}`],
  );
  task.group = vscode.TaskGroup.Build;
  task.detail = "the image `Crawdad: run the image` starts from";
  return task;
}

export class KernelBuild implements vscode.TaskProvider {
  provideTasks(): vscode.Task[] {
    return [kernelTask()];
  }

  /** A `tasks.json` entry of this type is the same task, built from the same facts. */
  resolveTask(task: vscode.Task): vscode.Task | undefined {
    const definition = task.definition as { type?: string; job?: string };
    const ours = definition.type === KERNEL.type && (definition.job ?? KERNEL.job) === KERNEL.job;
    return ours ? kernelTask() : undefined;
  }
}
