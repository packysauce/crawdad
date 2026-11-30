// The renderer's harness: things a screenshot cannot tell you.
//
// Three of them matter. The CSP one because a nonce in `style-src` silently disables
// `unsafe-inline` and the page still looks nearly right. The palette one because the whole point
// of the role block is that the renderer names roles and never colours. The third because a
// contributed command that the code does not register still appears in the palette and does
// nothing.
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

const { webviewDocument, nonce } = await import(join(extension, "out", "webview.js"));

// --- the document -------------------------------------------------------------------------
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
assert.equal(
  html.split(`<script nonce="${token}">`).length - 1,
  2,
  "the app and the bootstrap each carry the nonce",
);
// If either inline block carried a raw `</script`, the element would have been cut short
// here — so reading the blocks back and finding them whole is the test.
const blocks = [...html.matchAll(/<script[^>]*>([\s\S]*?)<\/script>/gi)].map((m) => m[1]);
assert.equal(blocks.length, 3, "model, app and bootstrap");
const restored = JSON.parse(blocks[0]);
assert.equal(restored.name, "x");
assert.equal(restored.css, ":root { --text: #000; }", "the escape is invisible to JSON");
assert.ok(blocks[1].trim().endsWith("};"), "the app arrived whole");
assert.notEqual(nonce(), token, "a nonce is per render");

// --- the palette ----------------------------------------------------------------------------
const { stdout: model } = await run(
  "cargo",
  ["run", "--quiet", "--manifest-path", join(root, "riscv", "soc", "Cargo.toml"), "--", "--json"],
  { cwd: root, env: { ...process.env, CARGO_TARGET_DIR: join(root, "riscv", "build", "soc") } },
);
const roles = new Set(
  [...(JSON.parse(model).css ?? "").matchAll(/--([a-z0-9-]+):/g)].map((m) => m[1]),
);
assert.ok(roles.size >= 13, "the model carries the role block");

const renderer = await readFile(join(extension, "src", "app.ts"), "utf8");
const stylesheet = await readFile(join(extension, "media", "report.css"), "utf8");

for (const [name, source] of [
  ["app.ts", renderer],
  ["report.css", stylesheet],
]) {
  assert.ok(
    !/#[0-9a-fA-F]{3,8}\b/.test(source.replace(/\/\*[\s\S]*?\*\//g, "")),
    `${name} names a colour; roles live in the soc crate`,
  );
  const used = [...source.matchAll(/var\(--([a-z0-9-]+)/g)].map((m) => m[1]);
  const unknown = used.filter((token) => !roles.has(token));
  assert.deepEqual(unknown, [], `${name} uses roles the model does not declare: ${unknown}`);
}

// --- the command ----------------------------------------------------------------------------
const pkg = JSON.parse(await readFile(join(extension, "package.json"), "utf8"));
const source = await readFile(join(extension, "src", "extension.ts"), "utf8");
const contributed = pkg.contributes.commands.map((command) => command.command);
const registered = [...source.matchAll(/registerCommand\("([^"]+)"/g)].map((match) => match[1]);
assert.deepEqual(registered.sort(), contributed.sort(), "contributed commands match registered ones");

console.log("webview checks: ok");
