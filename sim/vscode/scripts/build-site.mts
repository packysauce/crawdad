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

for (const [source, target] of [
  ["index.html", "debugger.html"],
  ["learn.html", "index.html"],
  ["site.css", "site.css"],
])
  await cp(join(root, "sim/web", source), join(site, target));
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
      document(
        name,
        `<header><a href="library.html">← Reference library</a><a href="index.html">Learning guide</a></header>${body}`,
        true,
      ),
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
        `<header><a href="library.html">← Reference library</a><a href="index.html">Learning guide</a></header><main>${body}</main>`,
      ),
    );
    links.push(target);
  }
}
const sections = [
  {
    title: "Understand the machine",
    description: "The CPU, its address space, and what happens when something interrupts it.",
    pages: [
      ["14-zoom.html", "The machine at four zooms"],
      ["09-machine.html", "Machine map"],
      ["13-traps.html", "Traps and interrupts"],
      ["CPU.html", "CPU manual"],
      ["report.html", "Interactive SoC report"],
    ],
  },
  {
    title: "Build and verify",
    description: "Follow the design from source to silicon, and see how it is tested.",
    pages: [
      ["10-spade.html", "Writing hardware in Spade"],
      ["02-pipeline.html", "From source to Pocket"],
      ["01-timing.html", "Video timing"],
      ["03-verification.html", "Verifying the video port"],
      ["12-gates.html", "Verification gates"],
      ["15-timeline.html", "Scheduler timeline"],
    ],
  },
  {
    title: "Explore the chip",
    description: "Placement, routing, and experiments in what might fit.",
    pages: [
      ["04-floorplan.html", "FPGA floorplan"],
      ["05-wires.html", "Logical wires"],
      ["06-routing.html", "Physical routing"],
      ["07-budget.html", "Resource budget"],
      ["08-multicore.html", "Multicore experiment"],
    ],
  },
  {
    title: "Project notes",
    description: "The project's principles, plans, and progress.",
    pages: [
      ["PRINCIPLES.html", "Principles"],
      ["PLAN.html", "Plan"],
      ["ROADMAP.html", "Roadmap"],
      ["11-progress.html", "Progress report"],
    ],
  },
];
const listed = new Set(sections.flatMap((section) => section.pages.map(([name]) => name)));
const available = new Set([...links, "report.html"]);
const library = sections
  .map(
    (
      section,
    ) => `<section class="library-section"><div><h2>${section.title}</h2><p>${section.description}</p></div>
<ul>${section.pages
      .filter(([name]) => available.has(name))
      .map(
        ([name, label]) =>
          `<li><a href="${name}">${label}<span aria-hidden="true">↗</span></a></li>`,
      )
      .join("")}</ul></section>`,
  )
  .join("\n");
const other = links
  .filter((name) => !listed.has(name))
  .map(
    (name) =>
      `<li><a href="${name}">${name.replace(/\.html$/, "")}<span aria-hidden="true">↗</span></a></li>`,
  )
  .join("");
await writeFile(
  join(site, "library.html"),
  document(
    "Crawdad · reference library",
    `
<header class="site-nav"><a class="brand" href="index.html"><span class="brand-mark">C</span> crawdad <span class="brand-sub">/ field guide</span></a>
<nav aria-label="Main navigation"><a href="index.html#learn">Learn</a><a href="library.html" aria-current="page">Library</a><a class="nav-action" href="debugger.html">Open the lab ↗</a></nav></header>
<main class="library"><p class="eyebrow">THE REFERENCE SHELF</p><h1>Follow the details.</h1>
<p class="library-intro">Diagrams, experiments, and notes for when you want to look closer. Some views are generated from the machine; others record earlier experiments.</p>
${library}${other ? `<section class="library-section"><div><h2>More from the project</h2></div><ul>${other}</ul></section>` : ""}</main>
<footer class="site-footer"><span>CRAWDAD ✳ LEARN BY LOOKING CLOSER</span><a href="https://github.com/packysauce/crawdad">Source on GitHub ↗</a></footer>`,
    false,
    true,
  ),
);

function document(title: string, body: string, light = false, learning = false): string {
  return `<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title><link rel="stylesheet" href="site.css"></head><body${light ? ' class="light-document"' : learning ? ' class="learning-site"' : ""}>${body}</body></html>`;
}
