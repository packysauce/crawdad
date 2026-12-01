// Render the signal trace window outside VS Code, from a real run of the engine.
//
// The trace is the one page with no model behind it: its payload is what the debugger just saw.
// So this script drives `sim/dap` the way the adapter does — reset, run, trace — and renders the
// answer through the same wrapper and the same payload builder the extension uses.
//
//   node scripts/trace.mjs            # -> preview-trace.html
//   node scripts/trace.mjs --dark     # with a dark editor palette stubbed in

import { execFile } from "node:child_process";
import { readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

import { withPalette } from "./palette.mjs";

const run = promisify(execFile);
const here = dirname(fileURLToPath(import.meta.url));
const extension = join(here, "..");
const root = join(extension, "..", "..");
const dark = process.argv.includes("--dark");

await run("npx", ["tsc", "-p", "tsconfig.json"], { cwd: extension });
await run("npx", ["tsc", "-p", "tsconfig.trace.json"], { cwd: extension });

const { webviewDocument, nonce } = await import(join(extension, "out", "webview.js"));
const { traceState } = await import(join(extension, "out", "workbench.js"));

// The engine is line-driven, so a single session with three commands is enough.
const engine = execFile("cargo", [
  "run",
  "--quiet",
  "--manifest-path",
  join(root, "sim", "dap", "Cargo.toml"),
  "--",
]);

const lines = [];
engine.stdout.on("data", (chunk) => lines.push(...chunk.toString().split("\n").filter(Boolean)));
engine.stdin.write("reset\n");
engine.stdin.write("run 6\n");
engine.stdin.write("trace\n");
engine.stdin.end();
await new Promise((resolve) => engine.on("close", resolve));

const state = JSON.parse(lines[1]);
const { steps } = JSON.parse(lines[2]);

const { stdout: model } = await run(
  "cargo",
  ["run", "--quiet", "--manifest-path", join(root, "riscv", "soc", "Cargo.toml"), "--", "--json"],
  { cwd: root, env: { ...process.env, CARGO_TARGET_DIR: join(root, "riscv", "build", "soc") } },
);
const roles = JSON.parse(model).css ?? "";

const stylesheet = await readFile(join(extension, "media", "trace.css"), "utf8");
const app = await readFile(join(extension, "out", "trace-app.js"), "utf8");
const payload = traceState(roles, { state, steps, devices: [], code: [], changed: [] });

const html = withPalette(
  webviewDocument(
    {
      model: JSON.stringify(payload),
      css: `${roles}\n${stylesheet}`,
      app,
      entry: "crawdadTrace",
    },
    nonce(),
  ),
  dark,
);

const out = join(extension, dark ? "preview-trace-dark.html" : "preview-trace.html");
await writeFile(out, html);
console.log(`wrote ${out}`);
