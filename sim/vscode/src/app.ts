// The webview app: the report, drawn in the editor from the model.
//
// This file runs *inside* the webview. It never formats a fact — addresses, sizes and
// frequencies arrive as strings from the soc crate, which owns the table — and it never names a
// colour: the role block travels with the model as CSS custom properties, and the stylesheet
// references those. So a theme change is the editor's business, not ours.
//
// It is a plain script on purpose: no imports, no bundler, and `tsc` emits it as written.

declare const acquireVsCodeApi: (() => Host) | undefined;

interface Host {
  postMessage(message: unknown): void;
  getState(): unknown;
  setState(state: unknown): void;
}

interface Register {
  name: string;
  offset: string;
  width: number;
}

interface Region {
  name: string;
  kind: string;
  base: number;
  end: number;
  baseHex: string;
  endHex: string;
  size: string;
  live: boolean;
  device: string | null;
  doc: string;
  registers: Register[];
}

interface Clock {
  name: string;
  mhz: string;
  source: string;
  doc: string;
  pll: boolean;
}

interface Field {
  name: string;
  bits: number;
  note: string;
}

interface Irq {
  name: string;
  code: number;
}

interface Slice {
  title: string;
  change: string;
  built: boolean;
  files: number;
  added: number;
  removed: number;
}

interface Counts {
  regions: number;
  devices: number;
  clocks: number;
  interrupts: number;
  built: number;
  ahead: number;
  spadeFiles: number;
  spadeLines: number;
  drift: number;
}

interface Window {
  crawdadRender?: (model: Model) => void;
}

interface Model {
  name: string;
  tagline: string;
  css: string;
  space: number;
  busBits: number;
  counts: Counts;
  regions: Region[];
  clocks: Clock[];
  interrupts: Irq[];
  fields: Field[];
  plan: Slice[];
}

type Tab = "layout" | "roadmap" | "reference";

const TABS: { id: Tab; label: string; key: string }[] = [
  { id: "layout", label: "Layout", key: "1" },
  { id: "roadmap", label: "Roadmap", key: "2" },
  { id: "reference", label: "Reference", key: "3" },
];

const api = typeof acquireVsCodeApi === "function" ? acquireVsCodeApi() : undefined;

let model: Model;
let tab: Tab = "layout";
let pinned: string | undefined;

function el(tag: string, className?: string, text?: string): HTMLElement {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function region(name: string): Region | undefined {
  return model.regions.find((r) => r.name === name);
}

/** Draw the whole page. Called once per load; `show` redraws only the panel below the tabs. */
function render(next: Model): void {
  model = next;
  const restored = api?.getState() as { tab?: Tab } | undefined;
  if (restored?.tab && TABS.some((t) => t.id === restored.tab)) tab = restored.tab;

  document.body.replaceChildren(bar(), tabBar(), el("main", "panel"));
  show();
}

function bar(): HTMLElement {
  const bar = el("header", "bar");
  const brand = el("div", "brand");
  brand.append(el("span", "brand-name", model.name), el("span", "brand-tag", model.tagline));

  const stats = el("div", "stats");
  for (const text of [
    `${model.counts.regions} regions`,
    `${model.counts.devices} devices`,
    `${model.counts.clocks} clocks`,
    `${model.counts.spadeFiles} spade files`,
  ]) {
    stats.append(el("span", "stat", text));
  }
  stats.append(el("span", "hint", "r to regenerate"));
  bar.append(brand, stats);
  return bar;
}

function tabBar(): HTMLElement {
  const nav = el("nav", "tabs");
  for (const entry of TABS) {
    const button = el("button", "tab", entry.label);
    button.dataset["tab"] = entry.id;
    button.title = `press ${entry.key}`;
    button.addEventListener("click", () => setTab(entry.id));
    nav.append(button);
  }
  return nav;
}

function setTab(next: Tab): void {
  tab = next;
  pinned = undefined;
  api?.setState({ tab });
  show();
}

function show(): void {
  const panel = document.querySelector("main.panel");
  if (!panel) return;
  for (const button of document.querySelectorAll<HTMLElement>("nav.tabs button")) {
    button.classList.toggle("on", button.dataset["tab"] === tab);
  }
  const body =
    tab === "layout" ? layout() : tab === "roadmap" ? roadmap() : reference();
  panel.replaceChildren(body);
}

/** The split view: a not-to-scale map on the left, the regions themselves on the right. */
function layout(): HTMLElement {
  const view = el("div", "layout");

  const split = el("section", "split");
  split.append(minimap(), rows());

  const aside = el("aside", "side");
  aside.append(clocks(), interrupts());
  split.append(aside);

  view.append(split);
  return view;
}

function minimap(): HTMLElement {
  const map = el("div", "map");
  // Height follows log2(size): 4 KiB and 64 MiB both have to be clickable, and the exact
  // address is never hidden — every block carries it.
  const weights = model.regions.map((r) => Math.max(1, Math.log2(r.end - r.base + 1)));
  const total = weights.reduce((a, b) => a + b, 0);

  model.regions.forEach((r, i) => {
    const block = el("div", `block kind-${r.kind}${r.live ? "" : " dark"}`);
    block.style.flexGrow = String(weights[i] / total);
    block.dataset["name"] = r.name;
    block.title = `${r.name} ${r.baseHex}..${r.endHex}`;
    block.append(el("span", "block-name", r.name), el("span", "block-range", r.baseHex));
    block.addEventListener("mouseenter", () => reveal(r.name, false));
    block.addEventListener("click", () => reveal(r.name, true));
    map.append(block);
  });
  return map;
}

function rows(): HTMLElement {
  const rows = el("div", "rows");
  for (const r of model.regions) rows.append(row(r));
  return rows;
}

function row(r: Region): HTMLElement {
  const line = el("div", `row${r.live ? "" : " dark"}`);
  line.dataset["name"] = r.name;
  line.tabIndex = 0;

  const head = el("div", "row-head");
  const name = el("span", "row-name", r.name);
  const kind = el("span", `pill kind-${r.kind}`, r.kind);
  const range = el("span", "row-range", `${r.baseHex} .. ${r.endHex}`);
  const size = el("span", "row-size", r.size);
  head.append(name, kind, range, size);
  line.append(head, detail(r));

  line.addEventListener("mouseenter", () => reveal(r.name, false));
  line.addEventListener("click", () => reveal(r.name, true));
  line.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") reveal(r.name, true);
  });
  // A closed row still says what it is; an open one says everything the table knows.
  if (pinned !== r.name) line.classList.add("shut");
  return line;
}

function detail(r: Region): HTMLElement {
  const box = el("div", "row-body");
  box.append(el("p", "doc", r.doc));

  const facts = el("div", "facts");
  facts.append(fact("device", r.device ?? "nothing answers here"));
  facts.append(fact("kind", r.kind === "ram" ? "ram — memory" : "mmio — a window of registers"));
  facts.append(fact("size", r.size));
  box.append(facts);

  if (r.registers.length > 0) {
    const table = el("table", "registers");
    const head = el("tr");
    head.append(el("th", undefined, "register"), el("th", undefined, "offset"), el("th", undefined, "width"));
    table.append(head);
    for (const reg of r.registers) {
      const tr = el("tr");
      tr.append(
        el("td", "mono", reg.name),
        el("td", "mono", reg.offset),
        el("td", undefined, `${reg.width} bits`),
      );
      table.append(tr);
    }
    box.append(table);
  }
  return box;
}

function fact(label: string, value: string): HTMLElement {
  const pair = el("div", "fact");
  pair.append(el("span", "fact-label", label), el("span", "fact-value", value));
  return pair;
}

/** Open one region; `pin` keeps it open after the pointer leaves, which a click does. */
function reveal(name: string, pin: boolean): void {
  if (pin) pinned = pinned === name ? undefined : name;
  for (const line of document.querySelectorAll<HTMLElement>(".rows .row")) {
    const isOpen = pin
      ? pinned === name
      : line.dataset["name"] === name || pinned === line.dataset["name"];
    line.classList.toggle("shut", !isOpen);
    line.classList.toggle("pin", pin && pinned === line.dataset["name"]);
  }
  for (const block of document.querySelectorAll<HTMLElement>(".map .block")) {
    block.classList.toggle("on", block.dataset["name"] === name);
  }
}

function clocks(): HTMLElement {
  const box = el("section", "clocks");
  box.append(el("h2", undefined, "Clocks"));
  for (const c of model.clocks) {
    const line = el("div", "clock");
    const head = el("div", "clock-head");
    head.append(el("span", "clock-name mono", c.name), el("span", "clock-mhz", c.mhz));
    line.append(head, el("div", "source", c.pll ? `from ${c.source}` : `pin ${c.source}`));
    line.append(el("p", "doc", c.doc));
    box.append(line);
  }
  return box;
}

function interrupts(): HTMLElement {
  const box = el("section", "clocks");
  box.append(el("h2", undefined, "Interrupts"));
  if (model.interrupts.length === 0) {
    box.append(el("p", "doc", "Nothing is wired to the interrupt line yet."));
  }
  for (const irq of model.interrupts) {
    const line = el("div", "clock");
    const head = el("div", "clock-head");
    head.append(el("span", "clock-name mono", irq.name), el("span", "clock-mhz", `code ${irq.code}`));
    line.append(head);
    box.append(line);
  }
  return box;
}

function roadmap(): HTMLElement {
  const view = el("div", "plan");
  const built = model.plan.filter((p) => p.built);
  const ahead = model.plan.filter((p) => !p.built);

  view.append(column("Recent", "Newest last; the older stops are in the log.", built));
  view.append(
    column(
      "Upcoming",
      "Empty slices, described and waiting. Each one is a commit on the plans bookmark.",
      ahead,
    ),
  );
  return view;
}

function column(title: string, note: string, slices: Slice[]): HTMLElement {
  const col = el("section", "column");
  const head = el("div", "column-head");
  head.append(el("h2", undefined, title), el("p", "note", note));
  col.append(head);

  for (const slice of slices) {
    const line = el("div", `slice${slice.built ? " built" : " ahead"}`);
    const top = el("div", "slice-top");
    top.append(el("span", "slice-kind", slice.title.split(":")[0]), el("span", "slice-title", slice.title));
    line.append(top);
    const facts = el("div", "slice-facts");
    facts.append(el("span", "mono", slice.change));
    if (slice.built) {
      facts.append(el("span", undefined, `${slice.files} files`));
      facts.append(el("span", "plus", `+${slice.added}`), el("span", "minus", `−${slice.removed}`));
    }
    line.append(facts);
    col.append(line);
  }
  return col;
}

function reference(): HTMLElement {
  const view = el("div", "reference");
  view.append(ladder(), table());
  return view;
}

/** The packed device interface, one segment per field, widest first. */
function ladder(): HTMLElement {
  const box = el("section", "card");
  box.append(el("h2", undefined, "Device bus reply"));
  const note = el(
    "p",
    "note",
    `${model.busBits} bits, highest first. Every device hands back the same fields, packed into one word.`,
  );
  box.append(note);

  const ladder = el("div", "ladder");
  model.fields.forEach((f, i) => {
    const seg = el("div", `seg cat-${(i % 5) + 1}`);
    seg.style.flexGrow = String(f.bits);
    seg.append(el("span", "seg-name", f.name), el("span", "seg-bits", String(f.bits)));
    seg.title = `${f.name} — ${f.bits} bits`;
    ladder.append(seg);
  });
  box.append(ladder);

  const keys = el("div", "keys");
  for (const f of model.fields) {
    keys.append(el("span", "key", `${f.name} ${f.bits} · ${f.note}`));
  }
  box.append(keys);
  return box;
}

function table(): HTMLElement {
  const box = el("section", "card");
  box.append(el("h2", undefined, "Address space"));
  const table = el("table", "regions");
  const head = el("tr");
  for (const title of ["region", "base", "end", "size", "kind", "device"]) {
    head.append(el("th", undefined, title));
  }
  table.append(head);
  for (const r of model.regions) {
    const tr = el("tr");
    tr.append(
      el("td", undefined, r.name),
      el("td", "mono", r.baseHex),
      el("td", "mono", r.endHex),
      el("td", undefined, r.size),
      el("td", undefined, r.kind),
      el("td", "mono", r.device ?? "—"),
    );
    table.append(tr);
  }
  box.append(table);
  return box;
}

/** The host's business, kept here so the webview calls `acquireVsCodeApi` exactly once. */
addEventListener("keydown", (event) => {
  if (event.metaKey || event.ctrlKey) return;
  const hit = TABS.find((t) => t.key === event.key);
  if (hit) {
    setTab(hit.id);
    return;
  }
  if (event.key === "r") api?.postMessage("refresh");
});

// The document calls this with the payload; nothing here reads it by itself, so the wrapper
// decides when the page exists.
window.crawdadRender = render;
