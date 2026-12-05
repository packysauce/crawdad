//! The flow as light: the graph as Gaussian splats, laid out by the demand.
//!
//! `soc map graph --html <path> --splat` writes this. The page is the same report and the same
//! walks as [`crate::graph_page`], drawn on a canvas instead of an SVG: every cell is a soft
//! Gaussian splat whose amplitude is the demand that reached it, and every link is a row of
//! splats whose brightness is the number of walks that cross it. Additive blending makes the
//! shared chain a vein and the cold cells spores.
//!
//! The **layout** is the flow's, not the stage grid's. The cells with at least 70% of the maximum
//! load are pulled onto a spine in stage order — that is the vein; every other cell is scattered
//! into a cloud below it by a deterministic hash. The spine is the part of the graph the slime
//! mold would keep; the cloud is what it would let die. The hash is there so the page is stable
//! between runs: a picture that moves when nobody edited anything is a picture that lies.

use crate::graph::Graph;
use crate::graph_page;

/// The flow's layout: the hot spine, then the cold cloud.
pub(crate) fn layout(graph: &Graph) -> Vec<(f64, f64, f64)> {
    let base = graph_page::layout(graph);
    let max_paths = graph
        .nodes
        .iter()
        .map(|node| node.paths)
        .max()
        .unwrap_or(1)
        .max(1);
    let hot: Vec<usize> = graph
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.paths * 20 >= max_paths * 14)
        .map(|(index, _)| index)
        .collect();
    let mut spine = hot.clone();
    spine.sort_by_key(|&index| {
        (
            graph_page::rank(graph.nodes[index].stage),
            std::cmp::Reverse(graph.nodes[index].paths),
            graph.nodes[index].cell.clone(),
        )
    });
    let mut positions = base.clone();
    let count = spine.len().max(1);
    for (slot, &index) in spine.iter().enumerate() {
        let x = if count == 1 {
            560.0
        } else {
            120.0 + 880.0 * slot as f64 / (count - 1) as f64
        };
        let y = 120.0 + 14.0 * (slot as f64 * 1.7).sin();
        positions[index] = (x, y, base[index].2);
    }
    for index in 0..graph.nodes.len() {
        if spine.contains(&index) {
            continue;
        }
        let a = hash(index as u64);
        let b = hash((index as u64) ^ 0xABCD_EF01);
        let x = (base[index].0 + ((a % 1000) as f64 / 1000.0 - 0.5) * 90.0).clamp(50.0, 1050.0);
        let y = 250.0 + 380.0 * ((b % 1000) as f64 / 1000.0);
        let y = y.clamp(50.0, 680.0);
        positions[index] = (x, y, base[index].2);
    }
    positions
}

/// The page for one graph.
pub fn render(graph: &Graph) -> String {
    let positions = layout(graph);
    let data = graph_page::data(graph, &positions);
    TEMPLATE.replace("/*DATA*/", &data.render())
}

/// A stable hash, so the cold cloud is the same picture every run.
fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

const TEMPLATE: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>crawdad — the slime mold</title>
<style>
  :root { color-scheme: dark; --bg: #0b0d11; --panel: #171a20; --ink: #e8eaee; --muted: #8b93a3; --line: #2a2f38; --hot: #d97a3a; }
  * { box-sizing: border-box; }
  body { margin: 0; background: var(--bg); color: var(--ink); font: 14px/1.5 ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif; }
  header { padding: 22px 28px 6px; }
  h1 { margin: 0; font-size: 20px; font-weight: 600; letter-spacing: .01em; }
  header p { margin: 6px 0 0; color: var(--muted); max-width: 980px; }
  main { display: grid; grid-template-columns: minmax(0, 1fr) 330px; gap: 18px; padding: 14px 28px 28px; align-items: start; }
  #canvas { display: block; width: 100%; height: auto; background: var(--bg); border: 1px solid var(--line); border-radius: 10px; }
  aside { position: sticky; top: 18px; display: flex; flex-direction: column; gap: 12px; }
  .hud { background: var(--panel); border: 1px solid var(--line); border-radius: 10px; padding: 12px 14px; }
  .hud .big { font-size: 26px; font-weight: 600; color: var(--hot); font-variant-numeric: tabular-nums; }
  .hud .row { display: flex; justify-content: space-between; gap: 10px; padding: 3px 0; color: var(--muted); }
  .hud .row b { color: var(--ink); font-weight: 500; }
  .hud .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 11.5px; word-break: break-all; }
  .controls { display: flex; flex-wrap: wrap; gap: 8px; }
  button, select { background: #20252d; color: var(--ink); border: 1px solid var(--line); border-radius: 7px; padding: 7px 10px; font: inherit; cursor: pointer; }
  button:hover, select:hover { border-color: var(--hot); }
  button.primary { border-color: var(--hot); color: var(--hot); }
  input[type=range] { width: 100%; accent-color: var(--hot); }
  .legend { display: grid; gap: 7px; color: var(--muted); font-size: 12px; }
  .legend i { display: inline-block; background: var(--hot); border-radius: 50%; margin-right: 6px; vertical-align: middle; }
  @media (max-width: 1200px) { main { grid-template-columns: 1fr; } aside { position: static; display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); } }
</style>
</head>
<body>
<header>
  <h1>the slime mold, with spores</h1>
  <p>Every cell is a Gaussian splat; the amplitude is the demand that reached it. The hot chain is the vein, the cold cells are the spores. The layout is the flow's: the cells with at least 70% of the maximum load sit on the spine in stage order; the rest are scattered below.</p>
</header>
<main>
  <canvas id="canvas" width="1100" height="720" role="img" aria-label="The timing report as Gaussian splats; demand flows backwards along the walks."></canvas>
  <aside>
    <div class="hud">
      <div class="big" id="slack">—</div>
      <div class="row"><span>path</span><b id="path">—</b></div>
      <div class="row"><span>step</span><b id="step">—</b></div>
      <div class="row"><span>demand on</span><b id="cell" class="mono">—</b></div>
      <div class="row"><span>load</span><b id="load">—</b></div>
      <div class="row"><span>from → to</span></div>
      <div class="mono" id="ends">—</div>
    </div>
    <div class="controls">
      <button class="primary" id="play">pause</button>
      <button id="back">◀</button>
      <button id="forward">▶</button>
      <button id="finish">finish</button>
      <button id="reset">reset</button>
      <select id="speed"><option value="120">slow</option><option value="45" selected>normal</option><option value="16">fast</option></select>
    </div>
    <input type="range" id="scrub" min="0" value="0" step="1">
    <div class="hud legend">
      <div><i style="width:18px;height:18px"></i>splat size = demand that reached the cell</div>
      <div><i style="width:26px;height:6px;border-radius:3px"></i>vein brightness = paths crossing the link</div>
      <div>cool splats = cells on fewer than three failing paths</div>
    </div>
  </aside>
</main>
<script>const DATA = /*DATA*/;</script>
<script>
(() => {
  const W = 1100, H = 720;
  const DPR = Math.min(2, window.devicePixelRatio || 1);
  const canvas = document.getElementById('canvas');
  canvas.width = W * DPR;
  canvas.height = H * DPR;
  const ctx = canvas.getContext('2d');
  ctx.scale(DPR, DPR);
  const nodes = DATA.nodes, links = DATA.links, walks = DATA.walks;
  const edgeAt = new Map();
  links.forEach((link, index) => edgeAt.set(`${link.from}-${link.to}`, index));
  const steps = [];
  for (let w = 0; w < walks.length; w++) {
    const list = walks[w].nodes;
    for (let k = list.length - 1; k >= 0; k--) {
      const link = k + 1 < list.length ? edgeAt.get(`${list[k]}-${list[k + 1]}`) : null;
      steps.push({ walk: w, node: list[k], link: link === undefined ? null : link });
    }
  }
  const finalLoads = (() => {
    const loads = new Float64Array(nodes.length);
    for (const step of steps) loads[step.node] += 1;
    return Math.max(1, ...loads);
  })();
  const maxLink = Math.max(1, ...links.map(link => link.paths));

  function sprite(inner, mid, outer) {
    const size = 64;
    const c = document.createElement('canvas');
    c.width = size; c.height = size;
    const g = c.getContext('2d');
    const grad = g.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2);
    grad.addColorStop(0, inner);
    grad.addColorStop(0.22, mid);
    grad.addColorStop(0.55, outer);
    grad.addColorStop(1, 'rgba(0,0,0,0)');
    g.fillStyle = grad;
    g.fillRect(0, 0, size, size);
    return c;
  }
  const hot = sprite('rgba(255,236,210,0.95)', 'rgba(232,140,74,0.55)', 'rgba(180,83,31,0.10)');
  const cool = sprite('rgba(170,185,210,0.30)', 'rgba(90,100,120,0.16)', 'rgba(60,68,82,0.04)');

  function blob(image, x, y, radius, alpha) {
    ctx.globalAlpha = Math.max(0, Math.min(1, alpha));
    ctx.drawImage(image, x - radius, y - radius, radius * 2, radius * 2);
    ctx.globalAlpha = 1;
  }

  const state = { step: 0, playing: true, timer: 0, speed: 45 };
  const scrub = document.getElementById('scrub');
  const play = document.getElementById('play');
  scrub.max = String(steps.length);

  function replay(upto) {
    const loads = new Float64Array(nodes.length);
    const edgeLoads = new Float64Array(links.length);
    for (let i = 0; i < upto; i++) {
      const step = steps[i];
      loads[step.node] += 1;
      if (step.link !== null) edgeLoads[step.link] += 1;
    }
    return { loads, edgeLoads };
  }

  function draw() {
    const { loads, edgeLoads } = replay(state.step);
    ctx.globalCompositeOperation = 'source-over';
    ctx.fillStyle = '#0b0d11';
    ctx.fillRect(0, 0, W, H);
    ctx.globalCompositeOperation = 'lighter';

    links.forEach((link, index) => {
      const a = nodes[link.from], b = nodes[link.to];
      const load = edgeLoads[index];
      if (load === 0) return;
      const share = load / maxLink;
      const image = link.paths >= 3 ? hot : cool;
      const count = 5 + Math.round(9 * share);
      const radius = (link.paths >= 3 ? 7 : 5) + 13 * share;
      const alpha = 0.04 + 0.16 * share;
      for (let i = 0; i <= count; i++) {
        const t = i / count;
        blob(image, a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, radius, alpha);
      }
    });

    nodes.forEach((node, index) => {
      const load = loads[index];
      if (load === 0) return;
      const share = Math.min(1, load / finalLoads);
      const image = node.paths >= 3 ? hot : cool;
      const radius = node.r * (1.5 + 2.3 * share);
      blob(image, node.x, node.y, radius, 0.07 + 0.55 * share);
    });

    const current = state.step > 0 ? steps[state.step - 1] : null;
    if (current) {
      const node = nodes[current.node];
      blob(hot, node.x, node.y, 24 + 28 * loads[current.node] / finalLoads, 0.85);
    }

    ctx.globalCompositeOperation = 'source-over';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    const labeled = nodes
      .map((node, index) => ({ node, index }))
      .filter(item => item.node.paths >= 14 || (current && current.node === item.index))
      .sort((a, b) => a.node.x - b.node.x);
    ctx.font = '600 14px ui-monospace, SFMono-Regular, Menlo, monospace';
    labeled.forEach((item, order) => {
      const node = item.node;
      const direction = order % 2 === 0 ? -1 : 1;
      const y = node.y + direction * (node.r * 2.4 + 10);
      ctx.fillStyle = current && current.node === item.index ? 'rgba(255,246,232,0.98)' : 'rgba(220,226,235,0.78)';
      ctx.fillText(node.cell, node.x, y);
    });

    if (current) {
      const node = nodes[current.node];
      const walk = walks[current.walk];
      document.getElementById('slack').textContent = walk.slack.toFixed(3) + ' ns';
      document.getElementById('path').textContent = `${current.walk + 1} / ${walks.length}`;
      document.getElementById('step').textContent = `${state.step} / ${steps.length}`;
      document.getElementById('cell').textContent = node.cell;
      document.getElementById('load').textContent = String(loads[current.node]);
      document.getElementById('ends').textContent = `${walk.from} → ${walk.to}`;
    } else {
      document.getElementById('slack').textContent = '—';
      document.getElementById('path').textContent = '—';
      document.getElementById('step').textContent = `0 / ${steps.length}`;
      document.getElementById('cell').textContent = '—';
      document.getElementById('load').textContent = '—';
      document.getElementById('ends').textContent = '—';
    }
    scrub.value = String(state.step);
  }

  function tick() {
    if (!state.playing) return;
    if (state.step >= steps.length) {
      state.playing = false;
      play.textContent = 'play';
      return;
    }
    state.step += 1;
    draw();
    state.timer = window.setTimeout(tick, state.speed);
  }

  function setStep(value) {
    state.step = Math.max(0, Math.min(steps.length, value));
    draw();
  }

  function pause() {
    state.playing = false;
    play.textContent = 'play';
    window.clearTimeout(state.timer);
  }

  play.addEventListener('click', () => {
    if (state.playing) {
      pause();
    } else {
      state.playing = true;
      play.textContent = 'pause';
      if (state.step >= steps.length) state.step = 0;
      tick();
    }
  });
  document.getElementById('forward').addEventListener('click', () => { pause(); setStep(state.step + 1); });
  document.getElementById('back').addEventListener('click', () => { pause(); setStep(state.step - 1); });
  document.getElementById('finish').addEventListener('click', () => { pause(); setStep(steps.length); });
  document.getElementById('reset').addEventListener('click', () => { pause(); setStep(0); });
  document.getElementById('speed').addEventListener('change', (event) => { state.speed = Number(event.target.value); });
  scrub.addEventListener('input', (event) => { pause(); setStep(Number(event.target.value)); });

  draw();
  state.timer = window.setTimeout(tick, 600);
})();
</script>
</body>
</html>
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::{Critical, Element};

    fn cell(name: &str, site: &str) -> Element {
        Element {
            kind: "CELL".to_string(),
            fanout: 2,
            site: site.to_string(),
            name: name.to_string(),
            ..Default::default()
        }
    }

    fn graph() -> Graph {
        Graph::of(&[Critical {
            slack: -2.5,
            levels: 3,
            elements: vec![
                cell("core|sp_pc_q[0]", "FF_X1_Y1_N0"),
                cell("core|sp_covers_0|LessThan0~1|datad", "LABCELL_X2_Y1_N0"),
                cell("core|sp_entry_7|sp_addr[0]|dataf", "MLABCELL_X3_Y1_N0"),
            ],
            ..Default::default()
        }])
    }

    #[test]
    fn the_page_carries_the_graph_as_a_canvas() {
        let page = render(&graph());
        assert!(page.starts_with("<!doctype html>"));
        assert!(page.contains("<canvas id=\"canvas\""));
        assert!(page.contains("const DATA = {"));
        assert!(page.contains("LessThan0~1"));
        assert!(page.contains("Gaussian"));
    }

    #[test]
    fn the_layout_keeps_the_hot_cell_on_the_spine() {
        let graph = graph();
        let positions = layout(&graph);
        assert_eq!(positions.len(), 3);
        // Every node is inside the view box.
        for &(x, y, r) in &positions {
            assert!((0.0..=1100.0).contains(&x));
            assert!((0.0..=720.0).contains(&y));
            assert!(r >= 6.0);
        }
        // The one path is on the spine; the page starts with the pc cell.
        assert!(positions[0].1 <= 150.0, "the source was not on the spine");
    }
}
