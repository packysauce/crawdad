// The extension's static checks: the things a screenshot cannot tell you.
//
// - the CSP shape, because a nonce in `style-src` silently switches `unsafe-inline` off;
// - the container is native — every contributed view is a tree, not a panel;
// - no literal colour in a renderer, because the role block is the only palette;
// - every class in the page the crate built has a rule in its stylesheet, and every class the
//   app spells has one too. A typo here is a page that looks *nearly* right;
// - the manifest and the code agree about views, commands and the debug type;
// - the task every launch configuration names exists, and runs the command `make kernel` shims
//   onto — a `preLaunchTask` that names nothing is an F5 that does not build.
//
//   node scripts/check.mjs

import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { access, readFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const run = promisify(execFile);
const here = dirname(fileURLToPath(import.meta.url));
const extension = join(here, "..");
const root = join(extension, "..", "..");
const read = (path) => readFile(join(extension, path), "utf8");
const readRoot = (path) => readFile(join(root, path), "utf8");

const { webviewDocument, errorDocument, nonce } = await import(join(extension, "out", "webview.js"));
const { classes } = await import(join(extension, "out", "ir.js"));

// --- the document ---------------------------------------------------------------------------
const token = nonce();
const page = {
  model: '{"name":"x","css":":root { --text: #000; }"}',
  css: "body { color: var(--text); }",
  app: 'window.crawdadRender = function () { return "</script>"; };',
};
const html = webviewDocument(page, token);

const csp = /content="([^"]+)"/.exec(html)?.[1] ?? "";
assert.ok(csp.includes("default-src 'none'"), "the webview starts from nothing");
assert.ok(csp.includes(`script-src 'nonce-${token}'`), "the inline scripts are allowed by nonce");
assert.ok(
  csp.includes("style-src 'unsafe-inline'") && !/style-src[^;]*nonce/.test(csp),
  "style-src must not carry a nonce, which would switch unsafe-inline off",
);
assert.ok(html.includes("crawdadRender(JSON.parse"), "the default entry is the report app");

// A raw `</script` in any inline block would end the element early; reading the blocks back
// and finding them whole is the test.
const blocks = (source) => [...source.matchAll(/<script[^>]*>([\s\S]*?)<\/script>/gi)].map((m) => m[1]);
let scripts = blocks(html);
assert.equal(scripts.length, 3, "model, app and bootstrap");
assert.equal(JSON.parse(scripts[0]).css, ":root { --text: #000; }", "the escape is invisible to JSON");
assert.ok(scripts[1].trim().endsWith("};"), "the app arrived whole");

// With a prelude, it is one more block, and it comes before the app that uses it.
const withLib = webviewDocument({ ...page, lib: 'window.crawdadIR = function () { return "</script>"; };' }, token);
scripts = blocks(withLib);
assert.equal(scripts.length, 4, "model, prelude, app and bootstrap");
assert.ok(scripts[1].includes("window.crawdadIR"), "the prelude is its own block");
assert.ok(scripts[1].trim().endsWith("};"), "the prelude arrived whole");
assert.ok(scripts[2].includes("window.crawdadRender"), "and the app follows it");

// An error is a page too: same CSP, or the editor warns about a webview it cannot trust.
const error = errorDocument("boom <b>", nonce());
assert.ok(error.includes("Content-Security-Policy"), "the error page carries the CSP");
assert.ok(error.includes("boom &lt;b&gt;"), "and the message is text, not markup");

// --- the model ------------------------------------------------------------------------------
const { stdout: modelJson } = await run(
  "cargo",
  ["run", "--quiet", "--manifest-path", join(root, "riscv", "soc", "Cargo.toml"), "--", "--json"],
  { cwd: root, env: { ...process.env, CARGO_TARGET_DIR: join(root, "riscv", "build", "soc") } },
);
const model = JSON.parse(modelJson);
const roles = new Set([...(model.css ?? "").matchAll(/--([a-z0-9-]+):/g)].map((m) => m[1]));
assert.ok(roles.size >= 13, "the model carries the role block");

// The page is a tree, and the tree is what the tab draws.
assert.equal(model.ir?.tag, "div", "the model carries the page's tree");
assert.ok(Array.isArray(model.ir.children) && model.ir.children.length > 1, "with a header and a body");
assert.match(model.css, /\.bar\s*\{/, "the model carries the page's rules too, not only the palette");

// --- the palette ----------------------------------------------------------------------------
const pageStyle = "riscv/soc/src/views/page/style.css";
const stylesheet = await readRoot(pageStyle);
for (const [name, source] of [["src/app.ts", await read("src/app.ts")], [pageStyle, stylesheet]]) {
  assert.ok(
    !/#[0-9a-fA-F]{3,8}\b/.test(source.replace(/\/\*[\s\S]*?\*\//g, "")),
    `${name} names a colour; roles live in the soc crate`,
  );
  const unknown = [...source.matchAll(/var\(--([a-z0-9-]+)/g)]
    .map((m) => m[1])
    .filter((role) => !roles.has(role));
  assert.deepEqual(unknown, [], `${name} uses roles the model does not declare: ${unknown}`);
}

// --- every class the page uses has a rule ------------------------------------------------
// The tree and the stylesheet are two halves of one page, and the compiler never sees the join.
const declared = new Set([...stylesheet.matchAll(/\.([a-z][a-z0-9-]*)/g)].map((m) => m[1]));
const missing = [...classes(model.ir)].filter((name) => !declared.has(name)).sort();
assert.deepEqual(missing, [], `the page uses classes with no rule: ${missing}`);

// The app's own chrome — tabs, the live badge — spells its classes in `el(...)` calls.
const spelled = [...(await read("src/app.ts")).matchAll(/el\(\s*"[a-z0-9]+"\s*,\s*"([^"]+)"/g)]
  .flatMap((m) => m[1].split(/\s+/))
  .filter((name) => !name.includes("$"));
const stray = [...new Set(spelled.filter((name) => !declared.has(name)))].sort();
assert.deepEqual(stray, [], `app.ts spells classes the page stylesheet does not have: ${stray}`);

// --- one tsconfig per webview script --------------------------------------------------------
// The scripts are plain, not modules: two in one `tsc` project share a scope, and wrapping them
// breaks `Window` merging. So each is its own project and the host project excludes it.
const SCRIPTS = [
  { file: "src/app.ts", entry: "crawdadRender", out: "app.js", project: "tsconfig.app.json" },
  { file: "src/ir-app.ts", entry: "crawdadIR", out: "ir-app.js", project: "tsconfig.ir.json" },
];

const host = JSON.parse(await read("tsconfig.json"));
for (const { file, entry, out, project } of SCRIPTS) {
  const config = JSON.parse(await read(project));
  assert.deepEqual(config.include, [file], `${project} compiles exactly ${file}`);
  assert.ok(host.exclude.includes(file), `tsconfig.json must exclude ${file}`);
  assert.ok((await read(file)).includes(`window.${entry} =`), `${file} publishes ${entry}`);
  await access(join(extension, "out", out));
}
assert.deepEqual(
  host.exclude.filter((file) => file.endsWith(".ts")).sort(),
  SCRIPTS.map(({ file }) => file).sort(),
  "the host project excludes exactly the page scripts",
);

// The report is the page the crate builds: no stylesheet file, and the prelude it needs.
const report = await read("src/report.ts");
assert.ok(report.includes("ir-app.js"), "the report loads the IR renderer");
assert.ok(
  !report.includes('css: "report.css"'),
  "the report's rules travel with the model, not in a second stylesheet",
);

// --- the manifest and the code --------------------------------------------------------------
const pkg = JSON.parse(await read("package.json"));
const entry = await read("src/extension.ts");

// Who registers what is no longer a text question: `registry.ts` walks this manifest at
// activation and throws if a contribution has no implementation (or the reverse), and
// `activate.mjs` runs it. What is left here is the manifest itself: unique ids, real containers,
// and no webview where a tree belongs.
const views = Object.values(pkg.contributes.views).flat();
const ids = views.map((view) => view.id);
assert.equal(new Set(ids).size, ids.length, "view ids are unique");
const commands = pkg.contributes.commands.map((command) => command.command);
assert.equal(new Set(commands).size, commands.length, "command ids are unique");

// The container is native: a view with a `type` is a webview, and the sidebar is trees.
const panels = views.filter((view) => view.type !== undefined).map((view) => view.id);
assert.deepEqual(panels, [], `the container has webview views: ${panels}`);

// A view's icon is required by the schema, and a path that does not exist is an invisible view.
for (const view of views) {
  assert.ok(typeof view.icon === "string", `${view.id} has no icon; the schema requires one`);
  await access(join(extension, view.icon));
}

// Every view belongs to a container, and every container has views: the activity bar holds the
// container, the panel holds the trace (it wants the width, and it sits beside the console).
const containers = Object.values(pkg.contributes.viewsContainers)
  .flat()
  .map((item) => item.id)
  .sort();
assert.deepEqual(Object.keys(pkg.contributes.views).sort(), containers, "every view belongs to a container");

const debugType = pkg.contributes.debuggers[0].type;
const factories = [...entry.matchAll(/registerDebugAdapterDescriptorFactory\("([^"]+)"/g)].map((m) => m[1]);
const providers = [...entry.matchAll(/registerDebugConfigurationProvider\("([^"]+)"/g)].map((m) => m[1]);
assert.deepEqual(factories, [debugType], "the contributed debug type has an adapter factory");
assert.deepEqual(providers, [debugType], "and a configuration provider");

// --- the build the debugger waits for -------------------------------------------------------
// A launch configuration starts a task by *name*, and nothing in the editor checks that the name
// is still a task: a rename detaches the build and F5 quietly debugs the image from before the
// edit — the bug this exists to fix. So every copy of the name is compared here, to the one in
// `src/build.ts`, and the command is compared to the Makefile that must stay a shim onto it.
const { KERNEL } = await import(join(extension, "out", "build.js"));

const definitions = pkg.contributes.taskDefinitions ?? [];
const definition = definitions.find((item) => item.type === KERNEL.type);
assert.ok(definition !== undefined, `no task definition of type ${KERNEL.type}`);
assert.equal(new Set(definitions.map((item) => item.type)).size, definitions.length, "task types are unique");
assert.ok(definition.required?.includes("job"), "the definition requires a job");
for (const required of definition.required) {
  assert.ok(definition.properties?.[required] !== undefined, `${KERNEL.type}.${required} is required but not described`);
}
assert.ok(
  definition.properties.job.enum?.includes(KERNEL.job),
  `the definition does not allow the ${KERNEL.job} job`,
);

// `make kernel` is a one-line shim onto `$(SOC) kernel`; `.cargo/config.toml` is the same command
// without make. The task must be that command, so the editor cannot build something else.
const makefile = await readRoot("Makefile");
const soc = /^SOC\s*:=\s*(.+)$/m.exec(makefile)?.[1];
assert.ok(soc !== undefined, "the Makefile defines SOC");
const shim = /^kernel:\s*;\s*@\$\(SOC\)\s+(\w+)\s*$/m.exec(makefile);
assert.ok(shim !== undefined, "the Makefile has a `kernel` shim onto $(SOC)");
const [binary, ...expected] = `${soc} ${shim[1]}`.split(/\s+/);
assert.equal(binary, "cargo", "the shim runs cargo");
assert.deepEqual(expected, [...KERNEL.args], "the task runs the command `make kernel` shims onto");
const alias = /^soc\s*=\s*"(.+)"$/m.exec(await readRoot(".cargo/config.toml"))?.[1];
assert.deepEqual(
  `${alias} ${KERNEL.job}`.split(/\s+/),
  [...KERNEL.args],
  "`cargo soc` and the task are the same command",
);

const tasksRs = await readRoot("riscv/soc/src/tasks.rs");
assert.match(tasksRs, new RegExp(`\\("${KERNEL.job}", "`), `the generator has no ${KERNEL.job} job`);

// The matcher: rustc renders a path relative to the *crate* it compiles, so the matcher's base is
// the kernel crate's directory — the one `tasks.rs` links the kernel with.
const matchers = pkg.contributes.problemMatchers ?? [];
const matcher = matchers.find((item) => item.name === KERNEL.matcher);
assert.ok(matcher !== undefined, `no problem matcher named ${KERNEL.matcher}`);
const kernelDir = /\.join\("([^"]+)\/link\.ld"\)/.exec(tasksRs)?.[1];
assert.ok(kernelDir !== undefined, "tasks.rs names the kernel's linker script");
assert.deepEqual(
  matcher.fileLocation,
  ["relative", `\${workspaceFolder}/${kernelDir}`],
  "the matcher resolves rustc's paths from the kernel crate",
);

// Every launch configuration the editor can write, from the manifest, must build first — the
// extension's own copy is compared in `activate.mjs`, where it actually registers.
const debuggerContribution = pkg.contributes.debuggers[0];
const launchConfigs = [
  ...(debuggerContribution.initialConfigurations ?? []),
  ...(debuggerContribution.configurationSnippets ?? []).map((snippet) => snippet.body),
];
assert.ok(launchConfigs.length > 0, "the debugger offers a launch configuration");
for (const config of launchConfigs) {
  assert.equal(config.preLaunchTask, KERNEL.label, `${config.name} does not build before it launches`);
}

// --- the tutorial ----------------------------------------------------------------------------
// A walkthrough is markdown with commands in it, and the editor will happily render a link to a
// command that does not exist. Every step must have something to show, something to read, and a
// way to be finished; every command it names must be one we contribute or one the editor owns.
const walkthroughs = pkg.contributes.walkthroughs ?? [];
assert.ok(walkthroughs.length > 0, "the tutorial is contributed");

const known = (command) =>
  commands.includes(command) ||
  command.startsWith("workbench.") ||
  command.startsWith("editor.");

for (const walkthrough of walkthroughs) {
  const ids = walkthrough.steps.map((step) => step.id);
  assert.equal(new Set(ids).size, ids.length, `${walkthrough.id} has unique step ids`);
  assert.ok(walkthrough.steps.length >= 4, "load, debug, break, watch");

  for (const step of walkthrough.steps) {
    assert.ok(step.title && step.description, `${step.id} has a title and a description`);
    // `media` is **required** by the walkthrough schema: a step without it makes the whole
    // walkthrough invalid, VS Code drops it, and `openWalkthrough` then falls back to the
    // Welcome page — which is exactly how this shipped broken once.
    const media = step.media?.svg ?? step.media?.image;
    assert.ok(media !== undefined, `${step.id} has no media; the walkthrough would be dropped`);
    // The schema spells it `altText`; `alt` validates as an unknown property and is ignored.
    assert.ok(typeof step.media?.altText === "string", `${step.id}: media needs altText`);
    await access(join(extension, media));
    assert.ok(step.completionEvents?.length > 0, `${step.id} can be finished`);
    // `markdown` is an **array of blocks**. A single string validates and then renders as
    // nothing at all, which is how the walkthrough shipped as an empty page.
    assert.ok(Array.isArray(step.markdown), `${step.id}: markdown must be an array of blocks`);
    assert.ok(step.markdown.every((block) => typeof block === "string"), `${step.id}: blocks are strings`);

    const named = [
      ...[...step.markdown.join("\n").matchAll(/command:([\w.-]+)/g)].map((m) => m[1]),
      ...(step.completionEvents ?? [])
        .filter((event) => event.startsWith("onCommand:"))
        .map((event) => event.slice("onCommand:".length)),
    ];
    const unknown = named.filter((command) => !known(command));
    assert.deepEqual(unknown, [], `${step.id} names commands that do not exist: ${unknown}`);
  }
}

// Welcome content is the same promise in a smaller box: an empty view must offer a way out.
for (const welcome of pkg.contributes.viewsWelcome ?? []) {
  const named = [...welcome.contents.matchAll(/command:([\w.-]+)/g)].map((m) => m[1]);
  const unknown = named.filter((command) => !known(command));
  assert.deepEqual(unknown, [], `viewsWelcome for ${welcome.view} names: ${unknown}`);
}

console.log("extension checks: ok");
