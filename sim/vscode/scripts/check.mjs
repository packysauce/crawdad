// The extension's static checks: the things a screenshot cannot tell you.
//
// - the CSP shape, because a nonce in `style-src` silently switches `unsafe-inline` off;
// - no literal colour in any renderer, because the role block is the only palette;
// - the manifest and the code agree about containers, views, commands and the debug type — a
//   view that is contributed but never registered renders as an empty box, and a command that is
//   contributed but never registered shows up in the palette and does nothing.
//
//   node scripts/check.mjs

import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { readFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const run = promisify(execFile);
const here = dirname(fileURLToPath(import.meta.url));
const extension = join(here, "..");
const root = join(extension, "..", "..");
const read = (path) => readFile(join(extension, path), "utf8");

const { webviewDocument, nonce } = await import(join(extension, "out", "webview.js"));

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

// A raw `</script` in either inline block would end the element early; reading the blocks back
// and finding them whole is the test.
const blocks = [...html.matchAll(/<script[^>]*>([\s\S]*?)<\/script>/gi)].map((m) => m[1]);
assert.equal(blocks.length, 3, "model, app and bootstrap");
assert.equal(JSON.parse(blocks[0]).css, ":root { --text: #000; }", "the escape is invisible to JSON");
assert.ok(blocks[1].trim().endsWith("};"), "the app arrived whole");

// --- the palette ----------------------------------------------------------------------------
const { stdout: model } = await run(
  "cargo",
  ["run", "--quiet", "--manifest-path", join(root, "riscv", "soc", "Cargo.toml"), "--", "--json"],
  { cwd: root, env: { ...process.env, CARGO_TARGET_DIR: join(root, "riscv", "build", "soc") } },
);
const roles = new Set([...(JSON.parse(model).css ?? "").matchAll(/--([a-z0-9-]+):/g)].map((m) => m[1]));
assert.ok(roles.size >= 13, "the model carries the role block");

for (const file of ["src/app.ts", "src/trace-app.ts", "media/report.css", "media/trace.css"]) {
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

// --- the manifest and the code --------------------------------------------------------------
const pkg = JSON.parse(await read("package.json"));
const entry = await read("src/extension.ts");

const contributedCommands = pkg.contributes.commands.map((command) => command.command).sort();
const registered = [...entry.matchAll(/registerCommand\("([^"]+)"/g)].map((m) => m[1]).sort();
assert.deepEqual(registered, contributedCommands, "contributed commands match the registered ones");

const views = pkg.contributes.views.crawdad.map((view) => view.id).sort();
const registeredViews = [...entry.matchAll(/register(?:WebviewViewProvider|TreeDataProvider)\("([^"]+)"/g)]
  .map((m) => m[1])
  .sort();
assert.deepEqual(registeredViews, views, "contributed views match the registered providers");

const container = pkg.contributes.viewsContainers.activitybar.map((item) => item.id);
assert.deepEqual(Object.keys(pkg.contributes.views), container, "every view belongs to the container");

const debugType = pkg.contributes.debuggers[0].type;
const factories = [...entry.matchAll(/registerDebugAdapterDescriptorFactory\("([^"]+)"/g)].map((m) => m[1]);
const providers = [...entry.matchAll(/registerDebugConfigurationProvider\("([^"]+)"/g)].map((m) => m[1]);
assert.deepEqual(factories, [debugType], "the contributed debug type has an adapter factory");
assert.deepEqual(providers, [debugType], "and a configuration provider");

console.log("extension checks: ok");
