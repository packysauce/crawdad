// The wrapper's harness: a handful of assertions a browser cannot make for us.
//
// The interesting failure is the CSP one — a nonce in `style-src` disables `unsafe-inline`,
// which breaks every style the report applies from script, and the page still *looks* mostly
// right, so a screenshot would not catch it.
//
//   node scripts/check.mjs

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const { webviewDocument, nonce } = await import(join(here, "..", "out", "webview.js"));

const token = nonce();
const fragment = '<style>#pg{}</style><div id="pg"></div><script>go()</script>';
const html = webviewDocument(fragment, token);

const csp = /content="([^"]+)"/.exec(html)?.[1] ?? "";
assert.ok(csp.includes("default-src 'none'"), "the webview starts from nothing");
assert.ok(csp.includes(`script-src 'nonce-${token}'`), "the inline script is allowed by nonce");
assert.ok(
  csp.includes("style-src 'unsafe-inline'") && !/style-src[^;]*nonce/.test(csp),
  "style-src must not carry a nonce, which would switch unsafe-inline off",
);
assert.equal(
  html.split(`<script nonce="${token}">`).length - 1,
  2,
  "both the fragment's script and the host's carry the nonce",
);
assert.ok(html.includes('<div id="pg"></div>'), "the fragment survives the wrap");
assert.equal(
  (html.match(/acquireVsCodeApi/g) ?? []).length,
  2,
  "the host script acquires the API once, guarded by a typeof",
);
assert.notEqual(nonce(), token, "a nonce is per render");

// The command a user types and the command the code registers drift apart silently otherwise.
const pkg = JSON.parse(await readFile(join(here, "..", "package.json"), "utf8"));
const source = await readFile(join(here, "..", "src", "extension.ts"), "utf8");
const contributed = pkg.contributes.commands.map((command) => command.command);
const registered = [...source.matchAll(/registerCommand\("([^"]+)"/g)].map((match) => match[1]);
assert.deepEqual(registered.sort(), contributed.sort(), "contributed commands match registered ones");

console.log("webview checks: ok");
