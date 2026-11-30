// Build the webview document on the command line, so the port can be seen without VS Code.
//
// This runs the same wrapper the extension uses (`src/webview.ts`) over the same fragment the
// page build writes, and then *stubs the editor's palette* — which is how you check that the
// page really does inherit a theme instead of merely having a fallback.
//
//   node scripts/preview.mjs            # -> preview-light.html, browser defaults
//   node scripts/preview.mjs --dark     # -> preview-dark.html, as a dark editor would show it

import { execFile } from "node:child_process";
import { readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const run = promisify(execFile);
const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..", "..");

// The wrapper is TypeScript; compile it first, then load the output.
await run("npx", ["tsc", "-p", here + "/.."], { cwd: join(here, "..") });
const { webviewDocument, nonce } = await import(join(here, "..", "out", "webview.js"));

await run("cargo", ["run", "--quiet", "--manifest-path", join(root, "riscv", "soc", "Cargo.toml"), "--", "--report"], {
  cwd: root,
  env: { ...process.env, CARGO_TARGET_DIR: join(root, "riscv", "build", "soc") },
});

const fragment = await readFile(join(root, "docs", "11-progress.html"), "utf8");
let html = webviewDocument(fragment, nonce());

if (process.argv.includes("--dark")) {
  // What VS Code publishes for its own dark themes, near enough for a preview.
  const dark = `:root {
  --vscode-editor-background: #1e1e1e;
  --vscode-editorWidget-background: #252526;
  --vscode-panel-border: #3c3c3c;
  --vscode-focusBorder: #0078d4;
  --vscode-editor-foreground: #d4d4d4;
  --vscode-descriptionForeground: #9d9d9d;
  --vscode-textCodeBlock-background: #2b2b2b;
  --vscode-charts-orange: #d18616;
  --vscode-charts-blue: #3794ff;
  --vscode-charts-green: #89d185;
  --vscode-charts-purple: #b180d7;
  --vscode-charts-yellow: #cca700;
}`;
  html = html.replace("<body>", `<body>\n<style>${dark}</style>`);
}

// One file per palette, so both can sit open at once and the diff between them is the theme.
const out = join(here, "..", process.argv.includes("--dark") ? "preview-dark.html" : "preview-light.html");
await writeFile(out, html);
console.log(`wrote ${out}`);
