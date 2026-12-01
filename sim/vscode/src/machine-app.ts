// The machine app: the debugger's state, in one window.
//
// Runs inside the webview as a plain script, like `app.ts` and `trace-app.ts`, and for the same
// reasons: no imports, no bundler, and no colour — everything visible comes from the role block
// the payload carries. It only lays out; the host formats every hex string it is given.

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

interface RegisterRow {
  name: string;
  alias: string;
  hex: string;
  changed: boolean;
}

interface DeviceRow {
  region: string;
  name: string;
  addressHex: string;
  hex: string;
  width: number;
}

interface CodeRow {
  addrHex: string;
  wordHex: string;
  text: string;
  here: boolean;
}

interface MachinePayload {
  css: string;
  live: Live;
  registers: RegisterRow[];
  devices: DeviceRow[];
  code: CodeRow[];
  console: string;
}

interface Window {
  crawdadMachine?: (payload: MachinePayload) => void;
}

function el(tag: string, className?: string, text?: string): HTMLElement {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function panel(title: string, ...body: HTMLElement[]): HTMLElement {
  const section = el("section", "panel");
  section.append(el("h2", undefined, title));
  section.append(...body);
  return section;
}

function render(payload: MachinePayload): void {
  const { live } = payload;

  const head = el("header", "head");
  const now = el("div", "now");
  now.append(
    el("span", "pc", live.active ? live.pcHex : "----"),
    el("span", "instr", live.active ? live.instr : "no session"),
  );

  const facts = el("div", "facts");
  if (live.active) {
    facts.append(
      el("span", "fact", `${live.retired} retired`),
      el("span", "fact", `${live.cycles} cycles`),
    );
    if (live.region !== null) facts.append(el("span", "fact", `in ${live.region}`));
    if (live.halted !== null) facts.append(el("span", "fact halt", `halted ${live.halted}`));
    if (live.trap !== null) facts.append(el("span", "fact trap", `trap ${live.trap}`));
  }
  head.append(now, facts);

  if (!live.active) {
    document.body.replaceChildren(
      head,
      el("p", "hint", 'Nothing is running. F5, or "Crawdad: Debug the ROM", starts the machine.'),
    );
    return;
  }

  document.body.replaceChildren(
    head,
    panel("Registers", registers(payload.registers)),
    panel("Code", code(payload.code)),
    panel("Devices", devices(payload.devices)),
    panel("Console", consoleBox(payload.console)),
  );
}

/** The register file in two columns: the ABI name first, because that is what the code names. */
function registers(rows: RegisterRow[]): HTMLElement {
  const grid = el("div", "registers");
  for (const row of rows) {
    const line = el("div", `reg${row.changed ? " changed" : ""}${row.alias === "zero" ? " zero" : ""}`);
    line.append(el("span", "reg-name", `${row.name} · ${row.alias}`), el("span", "reg-value", row.hex));
    line.title = row.changed ? `${row.name} changed at this stop` : row.name;
    grid.append(line);
  }
  return grid;
}

/** A window at the pc, so the next few instructions are visible before they run. */
function code(rows: CodeRow[]): HTMLElement {
  const list = el("ol", "code");
  for (const row of rows) {
    const line = el("li", `line${row.here ? " now" : ""}`);
    line.append(
      el("span", "addr", row.addrHex),
      el("span", "word", row.wordHex),
      el("span", "text", row.text),
    );
    list.append(line);
  }
  if (rows.length === 0) list.append(el("li", "hint", "no code at the pc"));
  return list;
}

/** The device registers the table declares, read after every stop. */
function devices(rows: DeviceRow[]): HTMLElement {
  if (rows.length === 0) {
    return el("p", "hint", "the table declares no readable device registers");
  }
  const list = el("div", "devices");
  for (const row of rows) {
    const line = el("div", "device");
    line.append(
      el("span", "dev-name", `${row.region} · ${row.name}`),
      el("span", "dev-addr", row.addressHex),
      el("span", "dev-value", row.hex),
    );
    line.title = `${row.name} at ${row.addressHex}, ${row.width} bits`;
    list.append(line);
  }
  return list;
}

function consoleBox(text: string): HTMLElement {
  const box = el("pre", "console");
  box.textContent = text.length > 0 ? text : "(no output)";
  return box;
}

window.crawdadMachine = render;
