// Activate the extension with no editor, and check what it told the editor it registered.
//
// `scripts/check.mjs` compares the manifest with the source text; this compares it with what
// actually ran. It also proves activation does not throw and that the adapter factory builds a
// session from the model — the two failures a screenshot cannot show, because the extension
// "loads" fine and shows nothing.
//
//   node scripts/activate.mjs

import assert from "node:assert/strict";
import Module from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { readFile } from "node:fs/promises";

const here = dirname(fileURLToPath(import.meta.url));
const extension = join(here, "..");
const root = join(extension, "..", "..");
process.env.CRAWDAD_ROOT = root;

// The editor's module is resolved to the stub, so `require("vscode")` inside `out/` finds it.
const stub = join(here, "vscode-stub.cjs");
const resolve = Module._resolveFilename;
Module._resolveFilename = function (request, ...rest) {
  return request === "vscode" ? stub : resolve.call(this, request, ...rest);
};

const vscode = await import(stub);
const { activate } = await import(join(extension, "out", "extension.js"));
const { Source } = await import(join(extension, "out", "model.js"));
const pkg = JSON.parse(await readFile(join(extension, "package.json"), "utf8"));

const context = {
  subscriptions: [],
  extensionPath: extension,
  extensionMode: 1,
  extension: { id: "packysauce.crawdad", packageJSON: pkg },
  workspaceState: { get: () => undefined, update: async () => {} },
};
activate(context);

const record = vscode.default.record;
const contributed = pkg.contributes;

assert.deepEqual(
  [...record.commands].sort(),
  contributed.commands.map((command) => command.command).sort(),
  "every contributed command was registered",
);
assert.deepEqual(
  [...record.views.map(([id]) => id), ...record.trees.map(([id]) => id)].sort(),
  Object.values(contributed.views).flat().map((view) => view.id).sort(),
  "every contributed view has a provider",
);

const type = contributed.debuggers[0].type;
assert.deepEqual(record.factories.map(([id]) => id), [type], "one adapter factory, for the debug type");
assert.deepEqual(record.configs.map(([id]) => id), [type], "one configuration provider, for the debug type");

// Every contributed task definition must have a provider, and the task it offers must be the one
// a launch configuration names — a task that exists but is not offered never runs, and a
// `preLaunchTask` that names nothing starts the session without building at all.
assert.deepEqual(
  record.tasks.map(([definition]) => definition).sort(),
  (contributed.taskDefinitions ?? []).map((definition) => definition.type).sort(),
  "every contributed task definition has a provider",
);

const offered = [];
for (const [, provider] of record.tasks) {
  offered.push(...(await provider.provideTasks()));
}
const byLabel = new Map(offered.map((task) => [task.name, task]));
const { KERNEL } = await import(join(extension, "out", "build.js"));
const kernel = byLabel.get(KERNEL.label);
assert.ok(kernel !== undefined, `no task is named ${KERNEL.label}`);

// The task is the Makefile's shim, run where `make` would have run it, with rustc's matcher.
assert.equal(kernel.execution.options.cwd, root, "the task runs in the workspace root");
assert.deepEqual(kernel.execution.args, [...KERNEL.args], "the task runs the generator's kernel job");
assert.deepEqual(kernel.problemMatchers, [`$${KERNEL.matcher}`], "and names the contributed matcher");

// Both halves of the launch configuration the extension offers — the manifest's copies, and the
// one `provideDebugConfigurations` hands the debug view — must name that task.
const launchConfigs = [
  ...contributed.debuggers[0].initialConfigurations,
  ...contributed.debuggers[0].configurationSnippets.map((snippet) => snippet.body),
  ...(await record.configs[0][1].provideDebugConfigurations?.()),
];
assert.ok(launchConfigs.length >= 3, "the debugger offers launch configurations");
for (const config of launchConfigs) {
  assert.ok(byLabel.has(config.preLaunchTask), `${config.name} names a task no provider offers`);
}

// Every tree must be able to draw its first level. Registering a provider proves the editor was
// told about a view; calling it proves the view has something to show, which is the difference
// between "loads" and "loads but shows nothing".
const drawn = [];
for (const [id, provider] of record.trees) {
  const top = await provider.getChildren();
  assert.ok(top.length > 0, `${id} draws something`);
  for (const entry of top) {
    const item = provider.getTreeItem(entry);
    assert.ok(item !== undefined && item.label !== undefined, `${id} names its items`);
    drawn.push([id, String(item.label)]);
  }
}

// The model the windows draw comes from the crate; if that runs, the pages have something to say.
const source = new Source(root);
const { model } = await source.load();
assert.ok(model.regions.length > 0, "the model loaded");
assert.equal(source.mode, "native", "the model came from the binding, not a subprocess");

// The editor asks the factory for a session the moment F5 is pressed.
const descriptor = await record.factories[0][1].createDebugAdapterDescriptor();
assert.equal(descriptor.type, "implementation", "the adapter lives in this process");
assert.ok(descriptor.implementation !== undefined, "the descriptor carries a session");
descriptor.implementation.dispose();

assert.ok(context.subscriptions.length >= 10, "every disposable is owned by the extension");

// Count before the drift simulation below registers a few throwaway views.
const contributedCount = record.views.length + record.trees.length;

// The inventory runs both ways, so neither half can drift quietly.
const { registerAll } = await import(join(extension, "out", "registry.js"));
assert.throws(
  () => registerAll(context, { commands: {}, trees: {}, webviews: {}, tasks: {} }),
  /crawdad\.regions is contributed as a tree with no provider/,
  "refuses a contribution with no implementation",
);

const noop = () => {};
const viewIds = Object.values(contributed.views).flat().map((view) => view.id);
const handlers = Object.fromEntries(contributed.commands.map((command) => [command.command, noop]));
const honest = Object.fromEntries(viewIds.map((id) => [id, { getChildren: () => [], getTreeItem: () => ({}) }]));
const tasks = { [KERNEL.type]: { provideTasks: () => [], resolveTask: () => undefined } };
assert.ok(
  registerAll(context, { commands: handlers, trees: honest, webviews: {}, tasks }).disposables.length > 0,
  "a manifest with every implementation registers",
);
const providers = { ...honest, "crawdad.ghost": { getChildren: () => [], getTreeItem: () => ({}) } };
assert.throws(
  () => registerAll(context, { commands: handlers, trees: providers, webviews: {}, tasks }),
  /crawdad\.ghost has a provider but is not contributed/,
  "refuses an implementation nothing asked for",
);

// A task definition with no provider is the same drift in the other direction: the manifest
// promises a task the launch configuration can name, and nothing would ever offer it.
assert.throws(
  () => registerAll(context, { commands: handlers, trees: honest, webviews: {}, tasks: {} }),
  /is contributed as a task with no provider/,
  "refuses a task definition with no provider",
);
assert.throws(
  () => registerAll(context, { commands: handlers, trees: honest, webviews: {}, tasks: { ...tasks, extra: tasks[KERNEL.type] } }),
  /extra has a task provider but is not contributed/,
  "refuses a task provider nothing asked for",
);

console.log(`activate: ok (${contributed.commands.length} commands, ${contributedCount} views, ${drawn.length} rows drawn)`);
process.exit(0);
