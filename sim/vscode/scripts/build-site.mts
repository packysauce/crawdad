// Assemble Pages from the generated docs and the same IR app used by the editor.
import { execFileSync } from "node:child_process";
import { cp, mkdir, readFile, readdir, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { marked } from "marked";

const extension = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const root = resolve(extension, "../..");
const site = join(root, "riscv/build/site");
const docs = join(root, "docs");
await mkdir(site, { recursive: true });

execFileSync(
  join(extension, "node_modules/.bin/tsc"),
  ["-p", join(extension, "tsconfig.site.json"), "--noEmit"],
  { cwd: extension, stdio: "inherit" },
);

for (const project of ["tsconfig.json", "tsconfig.app.json", "tsconfig.ir.json"]) {
  execFileSync(join(extension, "node_modules/.bin/tsc"), ["-p", project], {
    cwd: extension,
    stdio: "inherit",
  });
}
execFileSync(
  join(extension, "node_modules/.bin/tsc"),
  ["-p", join(root, "sim/web/tsconfig.json")],
  { cwd: extension, stdio: "inherit" },
);
const { pageFor } = await import(join(extension, "out/assets.js"));
const { webviewDocument, nonce } = await import(join(extension, "out/webview.js"));
const model = execFileSync(
  "cargo",
  ["run", "--quiet", "--manifest-path", join(root, "riscv/soc/Cargo.toml"), "--", "--json"],
  { cwd: root, encoding: "utf8", maxBuffer: 8 << 20 },
);
const page = await pageFor(extension, model, {
  app: "app.js",
  entry: "crawdadRender",
  lib: "ir-app.js",
});
page.css += "\n.hint { display: none; }\n";
await writeFile(join(site, "report.html"), webviewDocument(page, nonce()));
await writeFile(join(site, "model.json"), model);

for (const name of ["index.html", "site.css"]) {
  await cp(join(root, "sim/web", name), join(site, name === "index.html" ? "debugger.html" : name));
}
await cp(
  join(root, "sim/web/target/wasm32-unknown-unknown/release/crawdad_web.wasm"),
  join(site, "simulator.wasm"),
);
await cp(join(docs, "images"), join(site, "images"), { recursive: true });

const files = (await readdir(docs))
  .filter((name) => name.endsWith(".html") || (name.endsWith(".md") && !name.endsWith(".tmpl.md")))
  .sort();
const links = [];
for (const name of files) {
  if (name.endsWith(".html")) {
    const body = await readFile(join(docs, name), "utf8");
    await writeFile(
      join(site, name),
      document(name, `<header><a href="index.html">← Documentation</a></header>${body}`, true),
    );
    links.push(name);
  } else {
    const target = name.replace(/\.md$/, ".html");
    const source = await readFile(join(docs, name), "utf8");
    const body = await marked.parse(source);
    await writeFile(
      join(site, target),
      document(
        name,
        `<header><a href="index.html">← Documentation</a></header><main>${body}</main>`,
      ),
    );
    links.push(target);
  }
}
const list = links
  .map((name) => `<li><a href="${name}">${name.replace(/\.html$/, "")}</a></li>`)
  .join("\n");
await writeFile(
  join(site, "index.html"),
  document(
    "Crawdad documentation",
    `
<header><h1>Crawdad</h1><a href="https://github.com/packysauce/crawdad">Source on GitHub</a></header>
<p>Documentation generated from the machine and the repository.</p>
<p><a href="debugger.html">Browser debugger</a> · <a href="report.html">Interactive SoC report</a></p>
<ul class="docs">${list}</ul>`,
  ),
);

function document(title: string, body: string, light = false): string {
  return `<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title><link rel="stylesheet" href="site.css"></head><body${light ? ' class="light-document"' : ""}>${body}</body></html>`;
}
