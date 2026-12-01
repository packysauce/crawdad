// Build the report page on the command line, so it can be seen without VS Code.
//
// The same pieces the extension uses — the model from `--json`, the stylesheet, the compiled app,
// assembled by the same `pageFor` and wrapped by the same function — plus, with `--live`, the
// live value from a real step of the engine, which is how the map's marker is checked.
//
//   node scripts/preview.mjs            # -> preview-light.html, browser defaults
//   node scripts/preview.mjs --dark     # -> preview-dark.html, as a dark editor would show it
//                                       #    and preview-live-dark.html, with a running pc

import { execFile } from "node:child_process";
import { writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

import { withPalette } from "./palette.mjs";

const run = promisify(execFile);
const here = dirname(fileURLToPath(import.meta.url));
const extension = join(here, "..");
const root = join(extension, "..", "..");
const dark = process.argv.includes("--dark");

// Both halves of the TypeScript: the host (no DOM) and the app (DOM only).
await run("npx", ["tsc", "-p", "tsconfig.json"], { cwd: extension });
await run("npx", ["tsc", "-p", "tsconfig.app.json"], { cwd: extension });
await run("npx", ["tsc", "-p", "tsconfig.ir.json"], { cwd: extension });

const { webviewDocument, nonce } = await import(join(extension, "out", "webview.js"));
const { pageFor } = await import(join(extension, "out", "assets.js"));
const { liveOf, reportPage } = await import(join(extension, "out", "workbench.js"));

const { stdout: model } = await run(
  "cargo",
  ["run", "--quiet", "--manifest-path", join(root, "riscv", "soc", "Cargo.toml"), "--", "--json"],
  { cwd: root, env: { ...process.env, CARGO_TARGET_DIR: join(root, "riscv", "build", "soc") }, maxBuffer: 8 << 20 },
);

/** The page, exactly as the extension builds it, with or without a live value. */
async function html(live) {
  // The same three parts the extension asks for: the shared renderer, the app, and the rules
  // that arrived with the model.
  const page = await pageFor(extension, reportPage(model, live), {
    app: "app.js",
    entry: "crawdadRender",
    lib: "ir-app.js",
  });
  return withPalette(webviewDocument(page, nonce()), dark);
}

const out = join(extension, dark ? "preview-dark.html" : "preview-light.html");
await writeFile(out, await html(undefined));
console.log(`wrote ${out}`);

if (dark) {
  // A real step, so the marker is on a region the table knows rather than on a made-up address.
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
  engine.stdin.end();
  await new Promise((resolve) => engine.on("close", resolve));

  const state = JSON.parse(lines[1]);
  const live = liveOf(JSON.parse(model), { state, steps: [], devices: [], code: [], changed: [] });
  const liveOut = join(extension, "preview-live-dark.html");
  await writeFile(liveOut, await html(live));
  console.log(`wrote ${liveOut}`);
}
