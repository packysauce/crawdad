// The page the canvas serves: a renderer of the crawdad figure model, in the browser.
//
// It draws the *model* — `{"kind":"floor","sites":[…]}` — and not the SVG the generator already
// made. That is the point of `to_json` carrying the figure beside the drawing: a second renderer
// proves the vocabulary is a model and not a transcript of one drawing. Nothing here knows what a
// machine is; it knows what a floor, a timeline, a wave, a bus, a bitfield and a strip look like.

export function page(figures = []) {
	// Inlined at serve time, and escaped so a `</script>` inside a caption cannot end the block.
	const initial = JSON.stringify({ figures }).replace(/</g, "\\u003c");
	return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Crawdad Silicon</title>
<style>
  :root { color-scheme: light dark;
    --surface: var(--vscode-editor-background, #f4f5f7);
    --raised: var(--vscode-editorWidget-background, #ffffff);
    --border: var(--vscode-panel-border, #d3d6dd);
    --text: var(--vscode-editor-foreground, #16181d);
    --muted: var(--vscode-descriptionForeground, #5b616e);
    --accent: var(--vscode-charts-orange, #b4531f);
    --cat-1: var(--vscode-charts-orange, #b4531f);
    --cat-2: var(--vscode-charts-blue, #3f6aa8);
    --cat-3: var(--vscode-charts-green, #2f7d57);
    --cat-4: var(--vscode-charts-purple, #7a5ea8);
    --cat-5: var(--vscode-charts-red, #b23b3b);
  }
  body { margin: 0; padding: 16px; background: var(--surface); color: var(--text);
    font: 13px/1.5 system-ui, -apple-system, "Segoe UI", sans-serif; }
  h1 { font-size: 14px; margin: 0 0 4px; }
  .note { color: var(--muted); font-size: 12px; margin: 0 0 16px; }
  figure { margin: 0 0 24px; }
  figcaption { font-weight: 600; font-size: 12.5px; }
  .caption { color: var(--muted); font-size: 11.5px; margin: 6px 0 0; }
  svg { display: block; width: 100%; height: auto; max-width: 100%; margin-top: 4px; }
  .bar { fill: color-mix(in srgb, var(--accent) 70%, var(--surface)); stroke: var(--accent); stroke-width: 0.5; }
  .frame { fill: var(--surface); stroke: var(--border); }
  .wire { stroke: var(--border); stroke-width: 0.5; }
  .label { fill: var(--text); font-size: 10px; }
  .muted { fill: var(--muted); font-size: 9.5px; }
  .value { fill: var(--text); font-size: 10px; font-weight: 600; }
  .empty { color: var(--muted); }
</style>
</head>
<body>
<h1>Crawdad Silicon</h1>
<p class="note" id="status" role="status" aria-live="polite">waiting for figures…</p>
<div id="figures"></div>
<script id="initial" type="application/json">${initial}</script>
<script>
const SVG = "http://www.w3.org/2000/svg";
const el = (name, attrs = {}, text) => {
  const node = document.createElementNS(SVG, name);
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
  if (text !== undefined) node.textContent = text;
  return node;
};
const svg = (width, height, parts) => {
  const root = el("svg", { viewBox: \`0 0 \${width} \${height}\`, role: "img", preserveAspectRatio: "xMidYMid meet" });
  for (const part of parts) root.append(part);
  return root;
};

function floor(plot) {
  const columns = plot.columns, rows = plot.rows;
  const first = Math.min(...plot.sites.map(s => s.x), Infinity);
  const firstRow = Math.min(...plot.sites.map(s => s.y), Infinity);
  const tile = Math.min(680 / columns, 28);
  const peak = Math.max(...plot.sites.map(s => s.count), 1);
  const parts = [el("rect", { class: "frame", x: 0, y: 0, width: columns * tile, height: rows * tile, rx: 3 })];
  for (let c = 0; c <= columns; c++) parts.push(el("line", { class: "wire", x1: c * tile, y1: 0, x2: c * tile, y2: rows * tile }));
  for (let r = 0; r <= rows; r++) parts.push(el("line", { class: "wire", x1: 0, y1: r * tile, x2: columns * tile, y2: r * tile }));
  for (const site of plot.sites) {
    const rect = el("rect", {
      x: (site.x - first) * tile + 1, y: (site.y - firstRow) * tile + 1,
      width: tile - 2, height: tile - 2, rx: 1,
      fill: \`var(--\${site.category})\`, fillOpacity: 0.12 + 0.83 * Math.sqrt(site.count / peak),
    });
    const title = el("title", {}, \`X\${site.x} Y\${site.y} · \${site.count} cells\`);
    rect.append(title);
    parts.push(rect);
  }
  return svg(columns * tile, rows * tile, parts);
}

function timeline(plot) {
  const width = 680, left = 80, height = 16 + plot.lanes.length * 34;
  const until = plot.duration || 1;
  const parts = [el("rect", { class: "frame", x: 0, y: 0, width, height, rx: 3 })];
  plot.lanes.forEach((lane, index) => {
    const y = 12 + index * 34;
    parts.push(el("text", { class: "label", x: 4, y: y + 12 }, lane.name));
    for (const bar of lane.bars) {
      const x = left + (bar.start / until) * (width - left - 6);
      const w = Math.max(1.5, ((bar.end - bar.start) / until) * (width - left - 6));
      const rect = el("rect", { class: "bar", x, y, width: w, height: 14, rx: 2 });
      rect.append(el("title", {}, \`\${bar.label} \${bar.start}–\${bar.end}\`));
      parts.push(rect);
    }
  });
  return svg(width, height, parts);
}

function wave(plot) {
  const width = 680, left = 80, height = 10 + plot.rows.length * 22;
  const until = plot.until || 1;
  const parts = [el("rect", { class: "frame", x: 0, y: 0, width, height, rx: 3 })];
  plot.rows.forEach((row, index) => {
    const y = 8 + index * 22;
    parts.push(el("text", { class: "label", x: 4, y: y + 11 }, row.name));
    parts.push(el("line", { class: "wire", x1: left, y1: y + 14, x2: width - 6, y2: y + 14 }));
    for (const [start, end] of row.highs) {
      const x = left + (start / until) * (width - left - 6);
      const w = Math.max(1.5, ((end - start) / until) * (width - left - 6));
      parts.push(el("rect", { class: "bar", x, y, width: w, height: 14, rx: 1 }));
    }
  });
  return svg(width, height, parts);
}

function bus(plot) {
  const rowHeight = 30, width = 680;
  const height = 12 + plot.cards.length * rowHeight;
  const parts = [el("rect", { class: "frame", x: 0, y: 0, width, height, rx: 3 })];
  parts.push(el("text", { class: "label", x: 8, y: 18 }, plot.master));
  parts.push(el("line", { class: "wire", x1: 70, y1: 14, x2: 70, y2: height - 8 }));
  plot.cards.forEach((card, index) => {
    const y = 8 + index * rowHeight;
    parts.push(el("line", { class: "wire", x1: 70, y1: y + 6, x2: 96, y2: y + 6 }));
    const rect = el("rect", { class: "frame", x: 96, y, width: width - 104, height: 22, rx: 2 });
    rect.append(el("title", {}, card.name));
    parts.push(rect);
    parts.push(el("text", { class: "label", x: 104, y: y + 15 }, \`\${card.name} · \${card.tag}\`));
    parts.push(el("text", { class: "muted", x: width - 12, y: y + 15, "text-anchor": "end" }, card.driver ?? "nothing yet"));
  });
  return svg(width, height, parts);
}

function bitfield(plot) {
  const bit = 16, width = plot.width * bit, height = 52;
  const parts = [el("rect", { class: "frame", x: 0, y: 0, width, height, rx: 3 })];
  for (const field of plot.fields) {
    const x = (plot.width - 1 - field.hi) * bit;
    const w = (field.hi - field.lo + 1) * bit;
    parts.push(el("rect", { x: x + 1, y: 20, width: Math.max(1, w - 2), height: 22, rx: 2,
      fill: \`var(--\${field.category})\`, fillOpacity: 0.3, stroke: \`var(--\${field.category})\` }));
    parts.push(el("text", { class: "muted", x: x + w / 2, y: 14, "text-anchor": "middle" }, \`\${field.hi}:\${field.lo}\`));
    if (w >= 34) parts.push(el("text", { class: "value", x: x + w / 2, y: 35, "text-anchor": "middle" }, field.name));
  }
  return svg(width, height, parts);
}

function strip(plot) {
  const width = 680, height = 52;
  const span = Math.max(1, plot.to - plot.from);
  const parts = [el("rect", { class: "frame", x: 0, y: 18, width, height: 22, rx: 2 })];
  for (const entry of plot.spans) {
    const at = (entry.at - plot.from) / span;
    const size = Math.min(1 - at, entry.size / span);
    parts.push(el("rect", { x: at * width, y: 18, width: Math.max(2, size * width), height: 22, rx: 2,
      fill: \`var(--\${entry.category})\`, fillOpacity: 0.3, stroke: \`var(--\${entry.category})\` }));
  }
  return svg(width, height, parts);
}

const RENDERERS = { floor, timeline, wave, bus, bitfield, strip };

function draw(figure) {
  const node = document.createElement("figure");
  const title = document.createElement("figcaption");
  title.textContent = figure.title;
  node.append(title);
  const renderer = RENDERERS[figure.plot.kind];
  if (renderer) {
    node.append(renderer(figure.plot));
  } else {
    const missing = document.createElement("p");
    missing.className = "empty";
    missing.textContent = \`no renderer for \${figure.plot.kind}\`;
    node.append(missing);
  }
  if (figure.caption) {
    const caption = document.createElement("p");
    caption.className = "caption";
    caption.textContent = figure.caption;
    node.append(caption);
  }
  return node;
}

function show(figures) {
  const root = document.getElementById("figures");
  root.replaceChildren(...figures.map(draw));
  document.getElementById("status").textContent = figures.length === 0
    ? "no figures yet — open this canvas with soc's --json output"
    : \`\${figures.length} figure\${figures.length === 1 ? "" : "s"}\`;
}

// Draw what the page was served with: no network, so a webview that blocks fetch still shows the
// picture. Live updates are an enhancement, not the way in.
const initial = document.getElementById("initial").textContent;
show(JSON.parse(initial || '{"figures":[]}').figures);

try {
  const events = new EventSource("/events");
  events.onmessage = message => show(JSON.parse(message.data).figures);
  events.onerror = () => {
    // Losing the stream only costs live updates; the picture is already drawn.
    document.getElementById("status").textContent += " · offline";
  };
} catch {
  // No EventSource: a static page with the figures it was served.
}
</script>
</body>
</html>`;
}
