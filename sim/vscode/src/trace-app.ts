// The trace app: the last steps as a strip, and the console under it.
//
// Runs inside the webview as a plain script, like `app.ts`, and for the same reasons: no
// imports, no bundler, and no colour — everything visible comes from the role block the model
// carries.

interface Step {
  pc: number;
  pcHex: string;
  cycle: number;
  instr: string;
  wrote: boolean;
  jumped: boolean;
}

interface State {
  steps: Step[];
  console: string;
  pc: number;
  pcHex: string;
  instr: string;
  cycles: number;
  retired: number;
  halted: number | null;
  trap: string | null;
}

interface Window {
  crawdadTrace?: (state: State) => void;
}

function el(tag: string, className?: string, text?: string): HTMLElement {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function render(state: State): void {
  const head = el("header", "head");
  const now = el("div", "now");
  now.append(el("span", "pc", state.pcHex), el("span", "instr", state.instr));
  const facts = el("div", "facts");
  facts.append(
    el("span", "fact", `${state.retired} instructions`),
    el("span", "fact", `${state.cycles} cycles`),
  );
  if (state.halted !== null) facts.append(el("span", "fact halt", `halted ${state.halted}`));
  if (state.trap !== null) facts.append(el("span", "fact trap", `trap ${state.trap}`));
  head.append(now, facts);

  // One tick per instruction, in order: the height is where the pc was, the colour is what it
  // did there. A run of sequential instructions is a staircase; a jump breaks it.
  const strip = el("div", "strip");
  const pcs = state.steps.map((step) => step.pc);
  const low = Math.min(...pcs.concat([0]));
  const high = Math.max(...pcs.concat([low + 1]));
  state.steps.forEach((step, index) => {
    const now = index === state.steps.length - 1 ? " now" : "";
    const tick = el("div", `tick${step.wrote ? " wrote" : ""}${step.jumped ? " jumped" : ""}${now}`);
    const reach = high === low ? 1 : (step.pc - low) / (high - low);
    tick.style.height = `${18 + Math.round(reach * 70)}%`;
    tick.title = `cycle ${step.cycle} · ${step.pcHex} · ${step.instr}`;
    strip.append(tick);
  });
  if (state.steps.length === 0) strip.append(el("div", "empty", "nothing has run yet"));

  const lanes = el("div", "lanes");
  for (const [name, cls] of [
    ["pc", "lane"],
    ["wrote", "lane lane-wrote"],
    ["jumped", "lane lane-jumped"],
  ]) {
    lanes.append(el("span", cls, name));
  }

  const consoleBox = el("pre", "console");
  consoleBox.textContent = state.console.length > 0 ? state.console : "(no output)";

  const tail = el("ol", "tail");
  for (const step of state.steps.slice(-8).reverse()) {
    const line = el("li", step.wrote ? "wrote" : step.jumped ? "jumped" : "");
    line.append(el("span", "cycle", String(step.cycle)), el("span", "pc", step.pcHex));
    line.append(el("span", "instr", step.instr));
    tail.append(line);
  }

  document.body.replaceChildren(head, lanes, strip, consoleBox, tail);
}

window.crawdadTrace = render;
