// The renderers: one function per noun the IR speaks.
//
// This page knows what a floor, a timeline, a wave, a bus, a bitfield and a strip look like. It
// does not know what a machine is. That is the point of the model crossing a process boundary as
// data — a second painter proves the vocabulary is a vocabulary, not a transcript of one drawing.
//
// A noun with no renderer says so on the page instead of drawing nothing.

const SVG = 'http://www.w3.org/2000/svg';

const el = (name, attrs = {}, text) => {
	const node = document.createElementNS(SVG, name);
	for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
	if (text !== undefined) node.textContent = String(text);
	return node;
};

const root = (width, height, parts, wide = false) => {
	const node = el('svg', {
		viewBox: `0 0 ${width} ${height}`,
		role: 'img',
		preserveAspectRatio: 'xMidYMid meet',
		class: wide ? 'wide' : '',
	});
	for (const part of parts) node.append(part);
	return node;
};

/** Numbers the model may hold as JSON numbers; a missing one is zero, not `NaN`. */
const n = value => (typeof value === 'number' && Number.isFinite(value) ? value : 0);

/** A label with a tooltip: the detail a picture cannot spell out loud. */
const titled = (node, text) => {
	if (text) node.append(el('title', {}, text));
	return node;
};

/** Nice tick values across `[0, span]`, aiming at about `count` of them. */
function ticks(span, count = 6) {
	if (span <= 0) return [0];
	const raw = span / count;
	const magnitude = Math.pow(10, Math.floor(Math.log10(raw)));
	const step = [1, 2, 5, 10].map(f => f * magnitude).find(f => f >= raw) ?? magnitude * 10;
	const out = [];
	for (let t = 0; t <= span + step * 0.001; t += step) out.push(Math.round(t));
	return out;
}

/** The time axis shared by the wave and the timeline: a baseline and its labels. */
function timeAxis(left, right, y, span, unit) {
	const parts = [el('line', { class: 'grid', x1: left, y1: y, x2: right, y2: y })];
	for (const t of ticks(span)) {
		const x = left + (t / span) * (right - left);
		parts.push(el('text', { class: 'axis', x, y: y + 12, 'text-anchor': 'middle' }, `${t}`));
	}
	if (unit) parts.push(el('text', { class: 'axis', x: right, y: y + 12, 'text-anchor': 'end' }, unit));
	return parts;
}

/** The floorplan: the device's own grid, a tile per occupied site, shade for occupancy. */
function floor(plot) {
	const sites = plot.sites ?? [];
	if (!sites.length) return null;
	const x0 = Math.min(...sites.map(s => n(s.x)));
	const y0 = Math.min(...sites.map(s => n(s.y)));
	const columns = Math.max(n(plot.columns), 1);
	const rows = Math.max(n(plot.rows), 1);
	const tile = Math.max(8, Math.min(26, Math.floor(700 / columns)));
	const gutter = 26;
	const width = gutter + columns * tile + 8;
	const height = rows * tile + 24;
	const peak = Math.max(1, ...sites.map(s => n(s.count)));
	const parts = [el('rect', { class: 'well', x: gutter, y: 0, width: columns * tile, height: rows * tile, rx: 3 })];

	for (let c = 0; c <= columns; c += 1) {
		const x = gutter + c * tile;
		parts.push(el('line', { class: 'grid', x1: x, y1: 0, x2: x, y2: rows * tile }));
	}
	for (let r = 0; r <= rows; r += 1) {
		const y = r * tile;
		parts.push(el('line', { class: 'grid', x1: gutter, y1: y, x2: gutter + columns * tile, y2: y }));
	}
	for (const site of sites) {
		const cell = titled(
			el('rect', {
				x: gutter + (n(site.x) - x0) * tile + 1,
				y: (n(site.y) - y0) * tile + 1,
				width: tile - 2,
				height: tile - 2,
				rx: 2,
				class: site.category ?? 'cat-1',
				'fill-opacity': (0.15 + 0.85 * Math.sqrt(n(site.count) / peak)).toFixed(3),
			}),
			`X${site.x} Y${site.y} · ${site.count} cells`,
		);
		parts.push(cell);
	}
	// The two axes the fitter reports, so a reader can find a site.
	parts.push(el('text', { class: 'axis', x: gutter - 4, y: 10, 'text-anchor': 'end' }, `Y${y0}`));
	parts.push(el('text', { class: 'axis', x: gutter - 4, y: rows * tile, 'text-anchor': 'end' }, `Y${y0 + rows - 1}`));
	parts.push(el('text', { class: 'axis', x: gutter, y: height - 6, 'text-anchor': 'start' }, `X${x0}`));
	parts.push(el('text', { class: 'axis', x: gutter + columns * tile, y: height - 6, 'text-anchor': 'end' }, `X${x0 + columns - 1}`));
	return root(width, height, parts);
}

/** A schedule: lanes down, time across, a bar per span, nested spans a shade apart. */
function timeline(plot) {
	const lanes = plot.lanes ?? [];
	if (!lanes.length) return null;
	const duration = Math.max(n(plot.duration), 1);
	const left = 104;
	const right = 700;
	const row = 26;
	const top = 4;
	const height = top + lanes.length * row + 34;
	const parts = [el('rect', { class: 'well', x: left, y: top, width: right - left, height: lanes.length * row, rx: 3 })];

	lanes.forEach((lane, index) => {
		const y = top + index * row;
		parts.push(el('text', { class: 'label', x: 0, y: y + 12 }, lane.name));
		if (index > 0) parts.push(el('line', { class: 'grid', x1: left, y1: y, x2: right, y2: y }));
		const bars = [...(lane.bars ?? [])].sort((a, b) => n(a.start) - n(b.start));
		// A bar inside another is drawn inside it: depth is how many spans already cover it.
		const depths = [];
		for (const bar of bars) {
			let depth = 0;
			while (depths[depth] !== undefined && depths[depth] > n(bar.start)) depth += 1;
			depths[depth] = n(bar.end);
			const x = left + (n(bar.start) / duration) * (right - left);
			const w = Math.max(1.5, ((n(bar.end) - n(bar.start)) / duration) * (right - left));
			const top = y + 5 + (depth % 3) * 4;
			parts.push(
				titled(
					el('rect', {
						class: 'bar',
						x,
						y: top,
						width: Math.min(w, right - x),
						height: 9,
						rx: 2,
						'fill-opacity': (0.9 - Math.min(depth, 3) * 0.18).toFixed(2),
					}),
					`${lane.name} · ${bar.label} ${bar.start}–${bar.end}${plot.unit ? ` ${plot.unit}` : ''}`,
				),
			);
		}
	});

	if (plot.unit) parts.push(el('text', { class: 'axis', x: 0, y: height - 4 }, plot.unit));
	parts.push(...timeAxis(left, right, top + lanes.length * row, duration, null));
	return root(right + 8, height, parts, true);
}

/** A wave: no nesting, no labels in bars, just when each line was high. */
function wave(plot) {
	const rows = plot.rows ?? [];
	if (!rows.length) return null;
	const until = Math.max(n(plot.until), 1);
	const left = 104;
	const right = 760;
	const row = 30;
	const inset = 4;
	const height = inset + rows.length * row + 26;
	const parts = [el('rect', { class: 'well', x: left, y: inset, width: right - left, height: rows.length * row, rx: 3 })];

	rows.forEach((line, index) => {
		const top = inset + index * row;
		const high = top + 8;
		const low = top + row - 10;
		parts.push(el('text', { class: 'label', x: 0, y: top + 16 }, line.name));
		if (index > 0) parts.push(el('line', { class: 'grid', x1: left, y1: top, x2: right, y2: top }));

		// The level line: low until an edge, up for the span, back down. One polyline per line.
		const points = [];
		const at = t => left + (n(t) / until) * (right - left);
		points.push(`${left},${low}`);
		for (const [start, end] of line.highs ?? []) {
			points.push(`${at(start)},${low}`, `${at(start)},${high}`, `${at(end)},${high}`, `${at(end)},${low}`);
		}
		points.push(`${right},${low}`);
		parts.push(
			titled(el('polyline', { class: 'signal', points: points.join(' ') }), line.note || line.name),
		);
	});

	parts.push(...timeAxis(left, right, inset + rows.length * row, until, plot.unit));
	return root(right + 8, height, parts, true);
}

/** A word: its fields at their bit positions, most significant on the left. */
function bitfield(plot) {
	const fields = plot.fields ?? [];
	const bits = Math.max(n(plot.width), 1);
	const bit = Math.max(9, Math.min(20, Math.floor(720 / bits)));
	const width = bits * bit + 20;
	const height = 70;
	const cellY = 26;
	const parts = [];
	const at = hi => 10 + (bits - 1 - hi) * bit;

	parts.push(el('rect', { class: 'well', x: 10, y: cellY, width: bits * bit, height: 22, rx: 2 }));
	for (const field of fields) {
		const hi = Math.min(n(field.hi), bits - 1);
		const lo = Math.min(n(field.lo), hi);
		const x = at(hi);
		const w = (hi - lo + 1) * bit;
		parts.push(
			titled(
				el('rect', {
					x: x + 1,
					y: cellY,
					width: Math.max(1, w - 2),
					height: 22,
					rx: 2,
					class: field.category ?? 'cat-1',
					'fill-opacity': '0.32',
					stroke: `var(--${field.category ?? 'cat-1'})`,
				}),
				`${field.name} [${hi}:${lo}]`,
			),
		);
		parts.push(el('text', { class: 'axis', x: x + w / 2, y: cellY - 6, 'text-anchor': 'middle' }, `${hi}:${lo}`));
		if (w >= 40) {
			parts.push(el('text', { class: 'value', x: x + w / 2, y: cellY + 15, 'text-anchor': 'middle' }, field.name));
		}
	}
	for (let b = 0; b < bits; b += 8) {
		parts.push(
			el('text', { class: 'axis', x: at(b) + bit / 2, y: cellY + 34, 'text-anchor': 'middle' }, `${b}`),
		);
	}
	return root(width, height, parts);
}

/** A range with spans laid along it: the address space, a memory map, a partition. */
function strip(plot) {
	const from = n(plot.from);
	const to = Math.max(n(plot.to), from + 1);
	const width = 760;
	const barY = 30;
	const barH = 24;
	const height = 90;
	const span = to - from;
	const label = text => `0x${n(text).toString(16)}`;
	const parts = [el('rect', { class: 'well', x: 0, y: barY, width, height: barH, rx: 3 })];
	const crowded = [];

	for (const item of plot.spans ?? []) {
		const at = (n(item.at) - from) / span;
		const size = Math.min(1 - at, Math.max(n(item.size), span * 0.0005) / span);
		const x = at * width;
		const w = Math.max(2, size * width);
		parts.push(
			titled(
				el('rect', {
					x,
					y: barY,
					width: w,
					height: barH,
					rx: 2,
					class: item.category ?? 'cat-1',
					'fill-opacity': '0.35',
					stroke: `var(--${item.category ?? 'cat-1'})`,
				}),
				`${item.name} at ${label(item.at)} · ${item.size} bytes`,
			),
		);
		if (w >= 46) {
			parts.push(el('text', { class: 'value', x: x + 4, y: barY + 16 }, item.name));
		} else {
			// Too narrow to hold its name: a tick on the bar, and the name gathered below.
			parts.push(el('line', { class: 'grid', x1: x + w / 2, y1: barY - 4, x2: x + w / 2, y2: barY }));
			crowded.push({ x: x + w / 2, name: item.name });
		}
	}

	// Names that would collide share one label, and alternate two rows, so a cluster of 4 KiB
	// devices in 4 GiB is legible instead of a smear.
	const groups = [];
	for (const entry of crowded.sort((a, b) => a.x - b.x)) {
		const last = groups[groups.length - 1];
		if (last && entry.x - last.x < 96) {
			last.names.push(entry.name);
			last.x = (last.x * (last.names.length - 1) + entry.x) / last.names.length;
		} else {
			groups.push({ x: entry.x, names: [entry.name] });
		}
	}
	groups.forEach((group, index) => {
		// A name at either edge would hang off the picture; pin it inside instead of centring.
		const anchor = group.x < 80 ? 'start' : group.x > width - 80 ? 'end' : 'middle';
		const x = anchor === 'start' ? 0 : anchor === 'end' ? width : group.x;
		parts.push(
			el('text', { class: 'axis', x, y: barY - 8 - (index % 2) * 12, 'text-anchor': anchor }, group.names.join(', ')),
		);
	});

	// The ends of the range, and a tick between them, so the picture is measurable.
	for (const t of [0, 0.5, 1]) {
		const x = t * width;
		parts.push(el('line', { class: 'grid', x1: x, y1: barY + barH, x2: x, y2: barY + barH + 4 }));
		parts.push(
			el(
				'text',
				{
					class: 'axis',
					x,
					y: barY + barH + 16,
					'text-anchor': t === 0 ? 'start' : t === 1 ? 'end' : 'middle',
				},
				label(from + Math.round(span * t) - (t === 1 ? 1 : 0)),
			),
		);
	}
	return root(width, height, parts, true);
}

// --- graphs, by Cytoscape -------------------------------------------------
//
// A bus and a schematic are graphs whose positions the model already knows: a unit says which
// column and row it sits in, so the layout is `preset` and the library owns the rest — pan, zoom,
// hover, and the level of detail that decides whether a box shows its detail line. This is the
// part of a schematic that is *not* the domain, so it is not ours to draw.

/** The page's own colours, read once per graph so a theme change is a re-render, not a fork. */
function theme() {
	const style = getComputedStyle(document.documentElement);
	const read = name => style.getPropertyValue(name).trim();
	return {
		text: read('--text') || '#16181d',
		muted: read('--muted') || '#5b616e',
		border: read('--border') || '#d3d6dd',
		raised: read('--raised') || '#ffffff',
		cat: [1, 2, 3, 4, 5].map(i => read(`--cat-${i}`) || '#b4531f'),
	};
}

/** A category name (`cat-3`) to the palette slot this page publishes. */
const hue = (name, t) => {
	const index = Number(String(name ?? 'cat-1').replace('cat-', '')) - 1;
	return t.cat[Number.isInteger(index) && index >= 0 ? index % t.cat.length : 0];
};

/** The elements, and how tall the panel has to be to hold them. */
function graphModel(plot, kind) {
	const nodes = [];
	const edges = [];
	let columns = 1;
	let rows = 1;
	if (kind === 'bus') {
		const cards = plot.cards ?? [];
		rows = Math.max(cards.length, 1);
		nodes.push({
			data: { id: 'master', name: plot.master ?? 'master', detail: plot.master_note ?? '', category: 'cat-1', kind: 'master' },
			position: { x: 0, y: ((rows - 1) * 92) / 2 },
		});
		cards.forEach((card, index) => {
			nodes.push({
				data: {
					id: card.name,
					name: card.name,
					detail: `${card.tag} · ${card.driver ?? 'nothing yet'}`,
					detail2: card.detail ?? '',
					category: card.category ?? 'cat-2',
					kind: card.driver ? 'unit' : 'waiting',
				},
				position: { x: 300, y: index * 92 },
			});
			edges.push({ data: { id: `e${index}`, source: 'master', target: card.name, label: card.tag } });
		});
		return { nodes, edges, ratio: [560, rows * 92 + 70] };
	}
	// A schematic: the model's columns and rows are the layout.
	columns = Math.max((plot.columns ?? []).length, 1);
	for (const unit of plot.units ?? []) {
		rows = Math.max(rows, n(unit.row) + 1);
		nodes.push({
			data: {
				id: unit.id,
				name: unit.name,
				detail: unit.detail,
				category: unit.category ?? 'cat-1',
				kind: unit.kind ?? 'unit',
			},
			position: { x: n(unit.column) * 224, y: n(unit.row) * 92 },
		});
	}
	(plot.wires ?? []).forEach((wire, index) => {
		edges.push({
			data: {
				id: `w${index}`,
				source: wire.from,
				target: wire.to,
				label: wire.label ?? '',
				dashed: wire.dashed ? 1 : 0,
			},
		});
	});
	// The panel keeps the picture's aspect, so a wide graph is not mostly empty box.
	return { nodes, edges, ratio: [columns * 224 + 158, rows * 92 + 56] };
}

/** Cytoscape's stylesheet, built from the page's tokens and the model's categories. */
function graphStyle(t) {
	const styles = [
		{
			selector: 'node',
			style: {
				shape: 'round-rectangle',
				width: 158,
				height: 56,
				'background-color': t.raised,
				'border-width': 1.2,
				'border-color': t.border,
				label: 'data(nameDetail)',
				'text-wrap': 'wrap',
				'text-max-width': 144,
				'font-size': 9,
				'line-height': 1.25,
				color: t.text,
				'text-valign': 'center',
				'text-halign': 'center',
				'min-zoomed-font-size': 5,
				'overlay-opacity': 0,
			},
		},
		{ selector: 'node.far', style: { label: 'data(name)', 'font-size': 11 } },
		{ selector: 'node[kind = "state"]', style: { 'border-width': 2.4 } },
		{ selector: 'node[kind = "waiting"]', style: { 'border-style': 'dashed' } },
		{ selector: 'node[kind = "master"]', style: { 'background-color': hue('cat-1', t), 'background-opacity': 0.16, 'border-width': 2 } },
		{
			selector: 'edge',
			style: {
				width: 1,
				'line-color': t.muted,
				'target-arrow-color': t.muted,
				'target-arrow-shape': 'triangle',
				'arrow-scale': 0.6,
				'curve-style': 'bezier',
				label: 'data(label)',
				'font-size': 7,
				color: t.muted,
				'text-background-color': t.raised,
				'text-background-opacity': 0.85,
				'text-background-padding': 1,
				'text-rotation': 'autorotate',
				'min-zoomed-font-size': 6,
			},
		},
		{ selector: 'edge.far', style: { 'text-opacity': 0 } },
		{ selector: 'edge[dashed = 1]', style: { 'line-style': 'dashed', 'line-opacity': 0.7 } },
		{ selector: ':selected', style: { 'border-color': t.text, 'line-color': t.text } },
	];
	// A selector cannot read a CSS variable, so the categories become one rule each.
	t.cat.forEach((colour, index) => {
		styles.push({ selector: `node[category = "cat-${index + 1}"]`, style: { 'border-color': colour } });
	});
	return styles;
}

/** A graph noun, in the library that owns pan, zoom and level of detail. */
function graph(plot, kind) {
	const model = graphModel(plot, kind);
	if (typeof globalThis.cytoscape !== 'function') return graphFallback(plot, model);

	const panel = document.createElement('div');
	panel.className = 'graph';
	const bar = document.createElement('div');
	bar.className = 'graph-bar';
	const canvas = document.createElement('div');
	canvas.className = 'graph-canvas';
	// Height comes from the aspect, so the fitted picture fills the panel instead of floating in it.
	canvas.style.aspectRatio = `${model.ratio[0]} / ${model.ratio[1]}`;
	canvas.setAttribute('role', 'img');
	canvas.setAttribute('aria-label', kind === 'bus' ? 'the bus, as a graph' : 'the core, as a block schematic');
	panel.append(bar, canvas);

	const t = theme();
	const nodes = model.nodes.map(node => ({
		data: { ...node.data, nameDetail: `${node.data.name}\n${node.data.detail}` },
		position: node.position,
	}));
	const cy = globalThis.cytoscape({
		container: canvas,
		elements: [...nodes, ...model.edges],
		style: graphStyle(t),
		layout: { name: 'preset' },
		minZoom: 0.2,
		maxZoom: 4,
		boxSelectionEnabled: false,
		autoungrabify: true,
	});

	// Level of detail: far out, a box says its name and the wires stop talking; zoom in and the
	// detail line and the edge labels come back. This is the semantic zoom, and it is the reason
	// a library is here at all.
	const level = () => {
		const far = cy.zoom() < 0.8;
		cy.elements().toggleClass('far', far);
	};
	cy.on('zoom', level);

	// Fit after the panel is in the document: a container that has not been laid out yet has no
	// size, and `fit` would compute against a guess and clip the edges of the picture.
	const settle = () => {
		cy.resize();
		cy.fit(undefined, 28);
		level();
	};
	requestAnimationFrame(settle);
	if (typeof ResizeObserver === 'function') new ResizeObserver(settle).observe(canvas);

	const button = (text, title, run) => {
		const node = document.createElement('button');
		node.type = 'button';
		node.className = 'button small';
		node.textContent = text;
		node.title = title;
		node.addEventListener('click', run);
		bar.append(node);
		return node;
	};
	button('Fit', 'Fit the whole picture', () => cy.fit(undefined, 28));
	button('−', 'Zoom out', () => cy.zoom({ level: cy.zoom() / 1.3, renderedPosition: { x: canvas.clientWidth / 2, y: canvas.clientHeight / 2 } }));
	button('+', 'Zoom in', () => cy.zoom({ level: cy.zoom() * 1.3, renderedPosition: { x: canvas.clientWidth / 2, y: canvas.clientHeight / 2 } }));
	return panel;
}

/** No library: the same elements as a list, because a host that blocks it still gets the facts. */
function graphFallback(plot, model) {
	const fallback = document.createElement('div');
	fallback.className = 'empty';
	const wires = (plot.wires ?? []).map(wire => `${wire.from} → ${wire.to}${wire.label ? ` (${wire.label})` : ''}`);
	fallback.textContent = `${model.nodes.length} boxes, ${model.edges.length} wires: ${wires.slice(0, 12).join(', ')}`;
	return fallback;
}

const RENDERERS = { floor, timeline, wave, bitfield, strip, bus: p => graph(p, 'bus'), schematic: p => graph(p, 'schematic') };


/** One figure: its caption, its drawing, and — when it has one — the reason to read it. */
function draw(figure) {
	const plot = figure?.plot ?? {};
	const node = document.createElement('figure');
	const caption = document.createElement('figcaption');
	caption.textContent = figure.title ?? 'a figure';
	const noun = document.createElement('span');
	noun.className = 'noun';
	noun.textContent = plot.kind ?? '?';
	caption.append(noun);
	node.append(caption);

	const renderer = RENDERERS[plot.kind];
	const drawing = renderer ? renderer(plot) : null;
	if (drawing) {
		const scroll = document.createElement('div');
		scroll.className = 'scroll';
		scroll.append(drawing);
		node.append(scroll);
	} else {
		const missing = document.createElement('p');
		missing.className = 'empty';
		missing.textContent = renderer
			? `nothing to draw in this ${plot.kind}`
			: `no renderer for ${plot.kind ?? '?'}`;
		node.append(missing);
	}
	if (figure.caption) {
		const text = document.createElement('p');
		text.className = 'caption';
		text.textContent = figure.caption;
		node.append(text);
	}
	// The tree, not just the leaf: a figure may hold the picture one level in, drawn the same way.
	const zoom = plot.zoom;
	if (Array.isArray(zoom) && zoom.length > 0) {
		const more = document.createElement('details');
		more.className = 'zoom';
		const summary = document.createElement('summary');
		summary.textContent = `one level in — ${zoom.length} figure${zoom.length === 1 ? '' : 's'}`;
		more.append(summary);
		for (const child of zoom) more.append(draw(child));
		node.append(more);
	}
	return node;
}

function show(data) {
	const figures = Array.isArray(data?.figures) ? data.figures : [];
	const container = document.getElementById('figures');
	container.replaceChildren(...figures.map(draw));
	container.setAttribute('aria-busy', 'false');
	document.documentElement.classList.add('js');

	const status = document.getElementById('status');
	status.textContent =
		data?.status || (figures.length === 1 ? '1 figure' : `${figures.length} figures`);
	status.classList.toggle('error', Boolean(data?.error));
}

async function load() {
	const response = await fetch('/figures', { cache: 'no-store' });
	show(await response.json());
}

document.getElementById('refresh').addEventListener('click', async event => {
	const button = event.currentTarget;
	button.setAttribute('disabled', '');
	const status = document.getElementById('status');
	status.textContent = 're-reading the repository…';
	status.classList.remove('error');
	try {
		const response = await fetch('/refresh', { method: 'POST' });
		show(await response.json());
	} catch (error) {
		status.textContent = String(error?.message ?? error);
		status.classList.add('error');
	} finally {
		button.removeAttribute('disabled');
	}
});

// Draw what was already loaded, then keep the stream open for a later `load` or refresh.
load().catch(error => {
	document.getElementById('status').textContent = String(error?.message ?? error);
});

try {
	const events = new EventSource('/events');
	events.onmessage = message => show(JSON.parse(message.data));
} catch {
	// No stream: the page already has the figures it fetched.
}
