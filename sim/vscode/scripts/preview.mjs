// Build the webview document on the command line, so the page can be seen without VS Code.
//
// Same three pieces the extension uses — the model from `--json`, the stylesheet, the compiled
// app — wrapped by the same function. The `--dark` run stubs the editor's palette, which is how
// you check that the page really does inherit a theme instead of merely having a fallback.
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
const extension = join(here, "..");
const root = join(extension, "..", "..");
const dark = process.argv.includes("--dark");

// Both halves of the TypeScript: the host (no DOM) and the app (DOM only).
await run("npx", ["tsc", "-p", "tsconfig.json"], { cwd: extension });
await run("npx", ["tsc", "-p", "tsconfig.app.json"], { cwd: extension });

const { webviewDocument, nonce } = await import(join(extension, "out", "webview.js"));

const { stdout: model } = await run(
  "cargo",
  ["run", "--quiet", "--manifest-path", join(root, "riscv", "soc", "Cargo.toml"), "--", "--json"],
  { cwd: root, env: { ...process.env, CARGO_TARGET_DIR: join(root, "riscv", "build", "soc") }, maxBuffer: 8 << 20 },
);

const roles = JSON.parse(model).css ?? "";
const stylesheet = await readFile(join(extension, "media", "report.css"), "utf8");
const app = await readFile(join(extension, "out", "app.js"), "utf8");

let html = webviewDocument({ model, css: `${roles}\n${stylesheet}`, app }, nonce());

if (dark) {
  // What VS Code publishes for its own dark themes, near enough for a preview.
  const editor = `:root {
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
  // Into the head: the app owns <body> and replaces its children on load, so a style parked
  // there would be swept away before it did anything.
  html = html.replace("</head>", `<style>${editor}</style>\n</head>`);
}

const out = join(extension, dark ? "preview-dark.html" : "preview-light.html");
await writeFile(out, html);
console.log(`wrote ${out}`);
