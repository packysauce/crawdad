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

interface Guide {
  title: string;
  question: string;
  try: string;
  next: [string, string];
  context?: string;
}

const guides: Record<string, Guide> = {
  "01-timing.html": {
    title: "Draw a frame",
    question: "How do a pair of counters become a picture?",
    try: "Step through the clocks and watch the scan head, sync signals and visible window.",
    context:
      "Historical experiment: this animation describes the original video design, not a live trace of the current machine.",
    next: ["03-verification.html", "See how the video port was checked"],
  },
  "02-pipeline.html": {
    title: "From source to silicon",
    question: "How does a hardware description become something the Pocket can run?",
    try: "Select a stage to follow the artifacts and tools through the build.",
    context:
      "Historical walkthrough: tool names and build stages describe the earlier video-port workflow. Check the repository for the current commands.",
    next: ["10-spade.html", "Learn about Spade"],
  },
  "03-verification.html": {
    title: "Compare the signals",
    question: "How can we tell whether two video implementations agree?",
    try: "Introduce a clock skew or window offset and compare the two waveforms.",
    context: "Historical experiment: this comparison documents the original video port.",
    next: ["12-gates.html", "Explore the verification gates"],
  },
  "04-floorplan.html": {
    title: "Find the logic",
    question: "Where did an earlier design land on the FPGA?",
    try: "Drag the chip to rotate it, then isolate the Spade logic and compare the sites.",
    context:
      "Historical fit: these coordinates describe an earlier video design, not a fresh fit of the current CPU.",
    next: ["05-wires.html", "Follow the logical connections"],
  },
  "05-wires.html": {
    title: "Follow the connections",
    question: "How does placed logic connect across the chip?",
    try: "Rotate the view and isolate the Spade nets. The curves show logical connections, not physical routes.",
    context: "Historical fit: the cells and nets come from an earlier video design.",
    next: ["06-routing.html", "See the decoded physical routes"],
  },
  "06-routing.html": {
    title: "Trace the actual routes",
    question: "What paths did the bitstream configure between blocks?",
    try: "Explore the routed paths and compare them with the idealized logical wires.",
    context:
      "Historical bitstream: this is an earlier video design. The decoder has documented gaps, so the picture is not a complete routing model.",
    next: ["05-wires.html", "Compare logical connections"],
  },
  "07-budget.html": {
    title: "Make a resource budget",
    question: "What might fit on the FPGA?",
    try: "Change the choices and compare the estimate with the available resources.",
    context:
      "Exploratory estimate: these assumptions and fit numbers are historical, not measurements of the current machine.",
    next: ["08-multicore.html", "Explore a multicore estimate"],
  },
  "08-multicore.html": {
    title: "Imagine more cores",
    question: "What changes when more processors share a machine?",
    try: "Adjust the core count and compare the estimated cost and shared resources.",
    context:
      "Hypothetical experiment: this does not describe the current hardware or a measured fit.",
    next: ["14-zoom.html", "Explore the current machine"],
  },
  "09-machine.html": {
    title: "Meet the bus",
    question: "What answers when the CPU asks for an address?",
    try: "Follow a region from the bus diagram to its address and registers in the table.",
    context: "Generated from the machine table; a dashed region has no answering device.",
    next: ["14-zoom.html", "Look closer at the address space"],
  },
  "10-spade.html": {
    title: "Think in hardware",
    question: "How does Spade describe wires, registers and state?",
    try: "Compare a Spade construct with its hardware meaning, then follow the build pipeline.",
    context:
      "Historical guide: examples and tool paths reflect an earlier stage of the project; consult the repository for current sources.",
    next: ["02-pipeline.html", "Follow the build"],
  },
  "11-progress.html": {
    title: "Read the machine report",
    question: "How do the machine's regions, devices and clocks fit together?",
    try: "Start at the map, then read the region details and reference tables.",
    context: "Generated from the machine table and a snapshot of repository facts.",
    next: ["report.html", "Open the interactive report"],
  },
  "12-gates.html": {
    title: "What does a test prove?",
    question: "How much confidence does each verification gate actually give us?",
    try: "Pick a gate and read what it checks beside what it cannot see.",
    context: "Generated from the verification descriptions and the same data used by the benches.",
    next: ["03-verification.html", "See a signal comparison"],
  },
  "13-traps.html": {
    title: "When execution changes course",
    question: "What does the machine save when an instruction traps?",
    try: "Select a cause; compare the saved PC and value for an exception and an interrupt.",
    context:
      "Generated from trap descriptions; cause numbers are checked against the ISA simulator.",
    next: ["debugger.html", "Return to the instruction lab"],
  },
  "14-zoom.html": {
    title: "One machine, four zooms",
    question: "How does an address become a register and a bus reply?",
    try: "Start with the address space and follow a region down to the bits on the wire.",
    context: "Generated from the same machine table used by the bus and kernel.",
    next: ["debugger.html", "Watch the machine run"],
  },
  "15-timeline.html": {
    title: "Follow the schedule",
    question: "What ran, and where did time go?",
    try: "Read each lane from left to right and compare work with waiting.",
    context:
      "Generated from a recorded scheduler trace; this is one run, not a universal timing guarantee.",
    next: ["12-gates.html", "See what the tests prove"],
  },
  "CPU.html": {
    title: "CPU manual",
    question: "What does the processor implement, and how does it work?",
    try: "Use the section headings to find the instruction, execution or trap detail you need.",
    context: "Generated from the manual template and machine declarations.",
    next: ["debugger.html", "See instructions in the lab"],
  },
  "PRINCIPLES.html": {
    title: "Project principles",
    question: "What ideas guide the design?",
    try: "Use these principles as a lens for the machine and its verification.",
    next: ["09-machine.html", "Explore the machine"],
  },
  "PLAN.html": {
    title: "Project plan",
    question: "How has the work been organized?",
    try: "Read the plan alongside the current progress report.",
    context:
      "Project notes can describe planned or historical work, not necessarily the machine as built.",
    next: ["11-progress.html", "Read the machine report"],
  },
  "ROADMAP.html": {
    title: "Roadmap notes",
    question: "What directions has the project considered?",
    try: "Compare these notes with the current machine and project issues.",
    context: "Roadmap notes are not a promise that a feature exists.",
    next: ["11-progress.html", "Read the machine report"],
  },
};

function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function guideDocument(name: string, content: string, markdown: boolean): string {
  const guide = guides[name] ?? {
    title: name.replace(/\.html$/, ""),
    question: "Explore this part of the project.",
    try: "Read on for the details.",
    next: ["library.html", "Return to the library"] as [string, string],
  };
  const context = guide.context
    ? `<p class="document-context"><strong>About this view</strong> ${escapeHtml(guide.context)}</p>`
    : "";
  return document(
    `Crawdad · ${guide.title}`,
    `<header class="site-nav"><a class="brand" href="index.html"><span class="brand-mark">C</span> crawdad <span class="brand-sub">/ field guide</span></a>
<nav aria-label="Main navigation"><a href="index.html#learn">Learn</a><a href="library.html">Library</a><a class="nav-action" href="debugger.html">Open the lab ↗</a></nav></header>
<main class="document-page"><div class="document-heading"><a class="document-back" href="library.html">← Reference library</a><p class="eyebrow">FIELD GUIDE / ${markdown ? "REFERENCE" : "EXPLORE"}</p><h1>${escapeHtml(guide.title)}<span>.</span></h1><p>${escapeHtml(guide.question)}</p></div>
<div class="document-layout"><aside class="document-guide"><p class="eyebrow">START HERE</p><h2>Look closer.</h2><p>${escapeHtml(guide.try)}</p>${context}<a href="${escapeHtml(guide.next[0])}">${escapeHtml(guide.next[1])} →</a></aside>
<article class="document-exhibit${markdown ? " prose" : ""}">${content}</article></div>
<div class="document-next"><span>KEEP EXPLORING</span><a href="${escapeHtml(guide.next[0])}">${escapeHtml(guide.next[1])} →</a></div></main>
<footer class="site-footer"><span>CRAWDAD ✳ LEARN BY LOOKING CLOSER</span><a href="https://github.com/packysauce/crawdad">Source on GitHub ↗</a></footer>`,
    false,
    true,
  );
}

const files = (await readdir(docs))
  .filter((name) => name.endsWith(".html") || (name.endsWith(".md") && !name.endsWith(".tmpl.md")))
  .sort();
const links = [];
for (const name of files) {
  if (name.endsWith(".html")) {
    const body = await readFile(join(docs, name), "utf8");
    await writeFile(join(site, name), guideDocument(name, body, false));
    links.push(name);
  } else {
    const target = name.replace(/\.md$/, ".html");
    const source = await readFile(join(docs, name), "utf8");
    const body = (await marked.parse(source)).replace(
      /href="([^"?#/]+)\.md((?:#[^"]*)?)"/g,
      (original, stem: string, anchor: string) =>
        files.includes(`${stem}.md`) ? `href="${stem}.html${anchor}"` : original,
    );
    await writeFile(join(site, target), guideDocument(target, body, true));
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
