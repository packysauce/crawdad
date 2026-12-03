// The page the canvas serves: a shell, a static fallback, and two assets.
//
// The pictures are drawn by `app.js` from `/figures`, which is the same model the generator writes
// (`soc figures --json`, `soc floor --json`, `soc spans <trace> --figures`). Nothing in here knows what a
// machine is — only what a floor, a timeline, a wave, a bus, a bitfield and a strip look like.
//
// No inline script, and no figure data inlined into the markup: a host whose content policy
// refuses inline JavaScript still gets the static reading below, and one that allows it upgrades
// to the drawings. Escaping is done once, here, for every string that came from the model.

/** Everything the model may say that would end an element or an attribute. */
export function escape(text) {
	return String(text)
		.replace(/&/g, '&amp;')
		.replace(/</g, '&lt;')
		.replace(/>/g, '&gt;')
		.replace(/"/g, '&quot;')
		.replace(/'/g, '&#39;');
}

/** A figure's rows as the static reading: what it says, in the smallest thing a page draws. */
function summary(figure) {
	const plot = figure?.plot ?? {};
	const rows = [];
	switch (plot.kind) {
		case 'bitfield':
			for (const field of plot.fields ?? []) {
				rows.push([field.name, `${field.hi}:${field.lo}`]);
			}
			break;
		case 'strip':
			for (const span of plot.spans ?? []) {
				rows.push([span.name, `0x${Number(span.at).toString(16)} · ${span.size}`]);
			}
			break;
		case 'timeline':
			for (const lane of plot.lanes ?? []) {
				for (const bar of lane.bars ?? []) {
					rows.push([`${lane.name} · ${bar.label}`, `${bar.start}–${bar.end} ${plot.unit ?? ''}`]);
				}
			}
			break;
		case 'wave':
			for (const row of plot.rows ?? []) {
				rows.push([row.name, `${(row.highs ?? []).length} high spans`]);
			}
			break;
		case 'floor': {
			const sites = [...(plot.sites ?? [])].sort((a, b) => b.count - a.count).slice(0, 12);
			for (const site of sites) {
				rows.push([`X${site.x} Y${site.y}`, `${site.count} cells`]);
			}
			break;
		}
		case 'bus':
			for (const card of plot.cards ?? []) {
				rows.push([card.name, `${card.tag} · ${card.driver ?? 'nothing yet'}`]);
			}
			break;
		case 'schematic':
			for (const unit of plot.units ?? []) {
				rows.push([unit.name, unit.detail]);
			}
			break;
		default:
			rows.push([`no reading for ${String(plot.kind ?? '?')}`, '']);
	}
	const body = rows
		.slice(0, 24)
		.map(([left, right]) => `        <tr><td>${escape(left)}</td><td>${escape(right)}</td></tr>`)
		.join('\n');
	return `<table>
      <thead><tr><th scope="col">what</th><th scope="col">says</th></tr></thead>
      <tbody>
${body}
      </tbody>
    </table>`;
}

/** The figures as static markup, for a reader whose host never runs the app. */
function fallback(figures) {
	if (!figures.length) {
		return '<p class="empty">No figures yet. Open this canvas from a crawdad checkout, or hand it the output of <code>soc figures --json</code>.</p>';
	}
	return figures
		.map(
			figure => `<section class="static">
    <h2>${escape(figure.title ?? 'a figure')}</h2>
    <p class="kind">${escape(figure.plot?.kind ?? '?')}</p>
    ${summary(figure)}
    ${figure.caption ? `<p class="caption">${escape(figure.caption)}</p>` : ''}
    ${
			Array.isArray(figure.plot?.zoom) && figure.plot.zoom.length
				? `<p class="kind">one level in: ${figure.plot.zoom.map(z => escape(z.title ?? 'a figure')).join(' · ')}</p>`
				: ''
		}
  </section>`,
		)
		.join('\n');
}

/** The whole page. `figures` is only used for the no-script reading. */
export function page(figures = [], status = '') {
	return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Crawdad Silicon</title>
<link rel="stylesheet" href="/assets/app.css">
</head>
<body>
<header class="head">
  <div>
    <h1>Crawdad Silicon</h1>
    <p class="status" id="status" role="status" aria-live="polite">${escape(status || 'loading figures…')}</p>
  </div>
  <div class="tools">
    <button type="button" id="refresh" class="button">Refresh from repo</button>
  </div>
</header>
<main id="figures" aria-busy="true"></main>
<noscript>
  <p class="note">This host does not run the canvas app, so the figures are shown as tables.</p>
</noscript>
<section id="static" class="static-only">
${fallback(figures)}
</section>
<footer class="foot">
  <p>These are the same models the page draws. Take one to a tool that already speaks it:</p>
  <pre><code>soc figures --dot        | dot -Tsvg &gt; bus.svg     # Graphviz
soc figures --markdown                          # a README
soc spans --trace        &gt; trace.json           # Perfetto, chrome://tracing
soc spans --wavedrom     &gt; wave.json            # wavedrom.com
soc spans --vcd          &gt; wave.vcd             # GTKWave, Surfer</code></pre>
</footer>
<script src="/assets/cytoscape.min.js"></script>
<script type="module" src="/assets/app.js"></script>
</body>
</html>`;
}
