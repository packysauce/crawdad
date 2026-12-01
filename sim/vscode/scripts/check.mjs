// The extension's static checks: the things a screenshot cannot tell you.
//
// - the CSP shape, because a nonce in `style-src` silently switches `unsafe-inline` off;
// - no literal colour in any renderer, because the role block is the only palette;
// - the manifest and the code agree about containers, views, commands and the debug type — a
//   view that is contributed but never registered renders as an empty box, and a command that is
//   contributed but never registered shows up in the palette and does nothing;
// - every class in the page the crate built exists in its stylesheet, and every class a webview
//   app spells exists in its own. A typo here is a page that looks *nearly* right.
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

const { webviewDocument, nonce } = await import(join(extension, "out", "webview.js"));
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

// --- the model ------------------------------------------------------------------------------
const { stdout: modelJson } = await run(
  "cargo",
  ["run", "--quiet", "--manifest-path", join(root, "riscv", "soc", "Cargo.toml"), "--", "--json"],
  { cwd: root, env: { ...process.env, CARGO_TARGET_DIR: join(root, "riscv", "build", "soc") } },
);
const model = JSON.parse(modelJson);
const roles = new Set([...(model.css ?? "").matchAll(/--([a-z0-9-]+):/g)].map((m) => m[1]));
assert.ok(roles.size >= 13, "the model carries the role block");

// The page is a tree, and the tree is what every target draws.
assert.equal(model.ir?.tag, "div", "the model carries the page's tree");
assert.ok(Array.isArray(model.ir.children) && model.ir.children.length > 1, "with a header and a body");
assert.match(model.css, /\.bar\s*\{/, "the model carries the page's rules too, not only the palette");

// --- the palette ----------------------------------------------------------------------------
for (const file of [
  "src/app.ts",
  "src/machine-app.ts",
  "src/trace-app.ts",
  "media/machine.css",
  "media/trace.css",
]) {
  const source = await read(file);
  assert.ok(
    !/#[0-9a-fA-F]{3,8}\b/.test(source.replace(/\/\*[\s\S]*?\*\//g, "")),
    `${file} names a colour; roles live in the soc crate`,
  );
  const unknown = [...source.matchAll(/var\(--([a-z0-9-]+)/g)]
    .map((m) => m[1])
    .filter((name) => !roles.has(name));
  assert.deepEqual(unknown, [], `${file} uses roles the model does not declare: ${unknown}`);
}

const pageStyle = "riscv/soc/src/views/page/style.css";
const stylesheet = await readRoot(pageStyle);
assert.ok(
  !/#[0-9a-fA-F]{3,8}\b/.test(stylesheet.replace(/\/\*[\s\S]*?\*\//g, "")),
  `${pageStyle} names a colour; roles live in the soc crate`,
);
const unknown = [...stylesheet.matchAll(/var\(--([a-z0-9-]+)/g)]
  .map((m) => m[1])
  .filter((name) => !roles.has(name));
assert.deepEqual(unknown, [], `${pageStyle} uses roles the model does not declare: ${unknown}`);

// --- every class the page uses has a rule ------------------------------------------------
// The tree and the stylesheet are two halves of one page, and the compiler never sees the join.
const declared = new Set([...stylesheet.matchAll(/\.([a-z][a-z0-9-]*)/g)].map((m) => m[1]));
const missing = [...classes(model.ir)].filter((name) => !declared.has(name)).sort();
assert.deepEqual(missing, [], `the page uses classes with no rule: ${missing}`);

// --- one tsconfig per webview app -----------------------------------------------------------
// The apps are plain scripts, not modules: two in one `tsc` project share a scope, and wrapping
// them breaks `Window` merging. So each app is its own project and the host project excludes it,
// and each is named by exactly one provider — a page that names the wrong file is a blank box.
const PRELUDE = { file: "src/ir-app.ts", project: "tsconfig.ir.json", out: "ir-app.js" };
const APPS = [
  {
    app: "src/app.ts",
    entry: "crawdadRender",
    provider: "src/report.ts",
    // The report's rules live with the tree, in the crate; the page has no second stylesheet.
    css: "riscv/soc/src/views/page/style.css",
    root: true,
    out: "app.js",
  },
  {
    app: "src/machine-app.ts",
    entry: "crawdadMachine",
    provider: "src/machine.ts",
    css: "machine.css",
    out: "machine-app.js",
  },
  { app: "src/trace-app.ts", entry: "crawdadTrace", provider: "src/trace.ts", css: "trace.css", out: "trace-app.js" },
];

const host = JSON.parse(await read("tsconfig.json"));
const projects = [...APPS.map(({ app }) => `tsconfig.${app.replace("src/", "").replace("-app.ts", "").replace(".ts", "")}.json`), PRELUDE.project];
for (const project of projects) {
  const config = JSON.parse(await read(project));
  assert.equal(config.include.length, 1, `${project} compiles exactly one script`);
}

const sources = [...APPS.map(({ app }) => app), PRELUDE.file];
for (const file of sources) {
  assert.ok(host.exclude.includes(file), `tsconfig.json must exclude ${file}`);
}
assert.equal(
  projects.length,
  sources.length,
  "one tsconfig per script, and none missed",
);

for (const { app, entry, provider, css, root: inRoot, out } of APPS) {
  assert.ok((await read(app)).includes(`window.${entry} =`), `${app} publishes ${entry}`);
  const source = await read(provider);
  assert.ok(source.includes(`"${entry}"`), `${provider} names ${entry}`);
  assert.ok(source.includes(`"${out}"`), `${provider} loads ${out}`);
  const cssText = inRoot ? await readRoot(css) : await read(`media/${css}`);
  await access(join(extension, "out", out));

  // Every class an app spells in a `el(tag, "class")` call has a rule in its stylesheet.
  const rules = new Set([...cssText.matchAll(/\.([a-z][a-z0-9-]*)/g)].map((m) => m[1]));
  const spelled = [...(await read(app)).matchAll(/el\(\s*"[a-z0-9]+"\s*,\s*"([^"]+)"/g)]
    .flatMap((m) => m[1].split(/\s+/))
    .filter((name) => !name.includes("$"));
  const stray = spelled.filter((name) => !rules.has(name));
  assert.deepEqual([...new Set(stray)].sort(), [], `${app} spells classes ${css} does not style`);
}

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

const contributedCommands = pkg.contributes.commands.map((command) => command.command).sort();
const registered = [...entry.matchAll(/registerCommand\("([^"]+)"/g)].map((m) => m[1]).sort();
assert.deepEqual(registered, contributedCommands, "contributed commands match the registered ones");

const views = pkg.contributes.views.crawdad.map((view) => view.id).sort();
const registeredViews = [
  ...[...entry.matchAll(/register(?:WebviewViewProvider|TreeDataProvider)\("([^"]+)"/g)].map((m) => m[1]),
  ...[...entry.matchAll(/createTreeView\("([^"]+)"/g)].map((m) => m[1]),
].sort();
assert.deepEqual(registeredViews, views, "contributed views match the registered providers");

const container = pkg.contributes.viewsContainers.activitybar.map((item) => item.id);
assert.deepEqual(Object.keys(pkg.contributes.views), container, "every view belongs to the container");

const debugType = pkg.contributes.debuggers[0].type;
const factories = [...entry.matchAll(/registerDebugAdapterDescriptorFactory\("([^"]+)"/g)].map((m) => m[1]);
const providers = [...entry.matchAll(/registerDebugConfigurationProvider\("([^"]+)"/g)].map((m) => m[1]);
assert.deepEqual(factories, [debugType], "the contributed debug type has an adapter factory");
assert.deepEqual(providers, [debugType], "and a configuration provider");

console.log("extension checks: ok");
