// The report app: the page's navigation, its two interactions, and the debugger's step.
//
// Every fact and every element the reader sees comes from the tree the soc crate built
// (`model.ir`) and from the stylesheet that travelled with it. This file adds only what a
// document cannot carry: tabs over the page's sections, the hover-and-pin link between the map
// and the rows, and the live pc. It draws no facts and names no colour.
//
// It is a plain script on purpose: no imports, no bundler, and `tsc` emits it as written.

declare const acquireVsCodeApi: (() => Host) | undefined;

interface Host {
  postMessage(message: unknown): void;
  getState(): unknown;
  setState(state: unknown): void;
}

interface TextNode {
  text: string;
}

interface ElementNode {
  tag: string;
  class?: string[];
  attrs?: Record<string, string>;
  children?: IR[];
}

type IR = TextNode | ElementNode;

/** The debugger's latest step, folded into the model by the host. */
interface Live {
  active: boolean;
  pc: number;
  pcHex: string;
  instr: string;
  retired: number;
  cycles: number;
  halted: number | null;
  trap: string | null;
  region: string | null;
}

interface Model {
  ir: IR;
  live?: Live | null;
}

interface Window {
  crawdadRender?: (model: Model) => void;
  crawdadIR?: (node: IR) => Node;
}

const api = typeof acquireVsCodeApi === "function" ? acquireVsCodeApi() : undefined;

let tab = "layout";
let pinned: string | undefined;
let live: Live | null = null;

/** The tabs, in the order the page's sections appear: the tree is the navigation's source. */
let tabs: { id: string; button: HTMLElement }[] = [];

function el(tag: string, className?: string, text?: string): HTMLElement {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function render(model: Model): void {
  const ir = window.crawdadIR;
  if (ir === undefined) {
    document.body.textContent = "crawdad: the IR renderer did not load";
    return;
  }

  live = model.live?.active ? model.live : null;
  document.body.classList.add("app");
  const page = ir(model.ir);
  document.body.replaceChildren(page);
  if (api === undefined && window.parent === window) {
    const navigation = el("nav", "site-links");
    navigation.setAttribute("aria-label", "Field guide");
    for (const [label, href] of [
      ["← Learning guide", "index.html"],
      ["Reference library", "library.html"],
      ["Instruction lab", "debugger.html"],
    ]) {
      const link = document.createElement("a");
      link.textContent = label;
      link.href = href;
      navigation.append(link);
    }
    document.body.prepend(navigation);
  }

  const sections = [...document.querySelectorAll<HTMLElement>("main.panel > section[data-tab]")];
  tabs = sections.map((section, index) => ({
    id: section.dataset["tab"] ?? "",
    button: button(section, index),
  }));
  const nav = el("nav", "tabs");
  for (const entry of tabs) nav.append(entry.button);
  document.querySelector("header.bar")?.after(nav);

  wire();

  const restored = api?.getState() as { tab?: string } | undefined;
  setTab(tabs.some((entry) => entry.id === restored?.tab) ? (restored!.tab as string) : tabs[0]?.id ?? "");
}

function button(section: HTMLElement, index: number): HTMLElement {
  const label = section.dataset["label"] ?? section.dataset["tab"] ?? "";
  const made = el("button", "tab", label);
  made.dataset["tab"] = section.dataset["tab"];
  made.title = `press ${index + 1}`;
  made.addEventListener("click", () => setTab(made.dataset["tab"] ?? ""));
  return made;
}

function setTab(next: string): void {
  tab = next;
  api?.setState({ tab });
  for (const section of document.querySelectorAll<HTMLElement>("main.panel > section[data-tab]")) {
    section.classList.toggle("on", section.dataset["tab"] === next);
  }
  for (const entry of tabs) {
    entry.button.classList.toggle("on", entry.id === next);
  }
  // Each tab starts closed, the way a fresh page does.
  pinned = undefined;
  for (const row of document.querySelectorAll<HTMLElement>(".rows .row")) {
    row.classList.add("shut");
    row.setAttribute("aria-expanded", "false");
  }
  for (const block of document.querySelectorAll<HTMLElement>(".map .block")) block.classList.remove("on");
  paint();
}

/** The only per-element wiring: a row and its block point at each other through `data-name`. */
function wire(): void {
  for (const row of document.querySelectorAll<HTMLElement>(".rows .row")) {
    const name = row.dataset["name"] ?? "";
    row.setAttribute("role", "button");
    row.addEventListener("mouseenter", () => reveal(name, false));
    row.addEventListener("click", () => reveal(name, true));
    row.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        reveal(name, true);
      }
    });
  }
  for (const block of document.querySelectorAll<HTMLElement>(".map .block")) {
    const name = block.dataset["name"] ?? "";
    block.setAttribute("role", "button");
    block.tabIndex = 0;
    block.addEventListener("mouseenter", () => reveal(name, false));
    block.addEventListener("click", () => reveal(name, true));
    block.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        reveal(name, true);
      }
    });
  }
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
    line.setAttribute("aria-expanded", String(isOpen));
  }
  for (const block of document.querySelectorAll<HTMLElement>(".map .block")) {
    block.classList.toggle("on", block.dataset["name"] === name);
  }
}

/** Put the debugger's step on the page without touching its structure. */
function paint(): void {
  const badge = document.querySelector<HTMLElement>(".live-fact");
  if (badge) {
    badge.textContent = live === null ? "" : `${live.pcHex} · ${live.instr}`;
    badge.title =
      live === null
        ? ""
        : `${live.retired} retired · ${live.cycles} cycles · in ${live.region ?? "no region"}`;
    badge.classList.toggle("on", live !== null);
  }
  const marked = live?.region ?? "";
  for (const block of document.querySelectorAll<HTMLElement>(".map .block")) {
    block.classList.toggle("live", live !== null && block.dataset["name"] === marked);
  }
  for (const line of document.querySelectorAll<HTMLElement>(".rows .row")) {
    line.classList.toggle("live", live !== null && line.dataset["name"] === marked);
  }
}

/** The host's business, kept here so the webview calls `acquireVsCodeApi` exactly once. */
addEventListener("keydown", (event) => {
  if (event.metaKey || event.ctrlKey) return;
  const hit = tabs[Number(event.key) - 1];
  if (hit !== undefined && /^[1-9]$/.test(event.key)) {
    setTab(hit.id);
    return;
  }
  if (event.key === "r") api?.postMessage("refresh");
});

// The debugger pushes a step in on every stop; the page follows the pc without being rebuilt.
addEventListener("message", (event: MessageEvent) => {
  const data = event.data as { type?: string; live?: Live | null } | undefined;
  if (data?.type === "live") {
    live = data.live?.active ? data.live : null;
    paint();
  }
});

// The document calls this with the payload; nothing here reads it by itself, so the wrapper
// decides when the page exists.
window.crawdadRender = render;
