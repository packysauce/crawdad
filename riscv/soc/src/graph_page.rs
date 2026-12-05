//! The graph as a page: the slime mold, frame by frame.
//!
//! `soc map graph --html <path>` writes this. The picture is the whole report as one graph —
//! the cells as nodes, the hops as links — and the animation is the demand push: one unit per
//! violated endpoint, from its latch backwards along its walk. The page is self-contained: the
//! only data is the JSON the generator writes into it, and there is no network, font or script
//! to fetch.
//!
//! The layout is by **stage**, left to right: the PC or address, the adder, the comparators, the
//! glue, the priority chain, the decision, the PMP bank. A link that goes back to an earlier
//! column is dashed — those are the walks that return to the register they started from.

use crate::graph::Graph;
use crate::html::Json;

/// The stage's column, left to right. A cell is a kind of work, and the kinds read in this order.
pub(crate) fn rank(stage: &str) -> usize {
    match stage {
        "pc" | "raddr" | "state" => 0,
        "add" => 1,
        "compare" => 2,
        "mux" => 3,
        "priority" => 4,
        "decision" => 5,
        "pmp" => 6,
        _ => 7,
    }
}

/// The page for one graph.
pub fn render(graph: &Graph) -> String {
    let positions = layout(graph);
    let data = data(graph, &positions);
    TEMPLATE.replace("/*DATA*/", &data.render())
}

/// One position per node: `(x, y, radius)`, in the 1100 x 720 view box.
pub(crate) fn layout(graph: &Graph) -> Vec<(f64, f64, f64)> {
    const WIDTH: f64 = 1100.0;
    const HEIGHT: f64 = 720.0;
    const MARGIN: f64 = 60.0;
    let mut columns: Vec<Vec<usize>> = vec![Vec::new(); 8];
    for (index, node) in graph.nodes.iter().enumerate() {
        columns[rank(node.stage)].push(index);
    }
    for column in &mut columns {
        column.sort_by(|a, b| {
            graph.nodes[*b]
                .paths
                .cmp(&graph.nodes[*a].paths)
                .then_with(|| graph.nodes[*a].cell.cmp(&graph.nodes[*b].cell))
        });
    }
    let used: Vec<&Vec<usize>> = columns.iter().filter(|column| !column.is_empty()).collect();
    let max_paths = graph
        .nodes
        .iter()
        .map(|node| node.paths)
        .max()
        .unwrap_or(1)
        .max(1) as f64;
    let mut positions = vec![(0.0, 0.0, 0.0); graph.nodes.len()];
    let gap = if used.len() > 1 {
        (WIDTH - 2.0 * MARGIN) / (used.len() - 1) as f64
    } else {
        0.0
    };
    for (column_index, column) in used.iter().enumerate() {
        let x = MARGIN + column_index as f64 * gap;
        let count = column.len();
        let step = if count > 1 {
            (HEIGHT - 2.0 * MARGIN) / (count - 1) as f64
        } else {
            0.0
        };
        for (row, &node_index) in column.iter().enumerate() {
            let y = if count > 1 {
                MARGIN + row as f64 * step
            } else {
                HEIGHT / 2.0
            };
            let paths = graph.nodes[node_index].paths as f64;
            positions[node_index] = (x, y, 7.0 + 15.0 * (paths / max_paths).sqrt());
        }
    }
    positions
}

pub(crate) fn data(graph: &Graph, positions: &[(f64, f64, f64)]) -> Json {
    let nodes = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| {
            let (x, y, r) = positions[index];
            Json::Object(vec![
                ("id", Json::Number(index as u64)),
                ("cell", Json::text(node.cell.clone())),
                ("stage", Json::text(node.stage)),
                ("paths", Json::Number(node.paths as u64)),
                ("fanout", Json::Number(u64::from(node.fanout))),
                ("x", Json::Float(x)),
                ("y", Json::Float(y)),
                ("r", Json::Float(r)),
            ])
        })
        .collect();
    let links = graph
        .edges
        .iter()
        .map(|edge| {
            Json::Object(vec![
                ("from", Json::Number(edge.from as u64)),
                ("to", Json::Number(edge.to as u64)),
                ("paths", Json::Number(edge.paths as u64)),
            ])
        })
        .collect();
    let walks = graph
        .walks
        .iter()
        .map(|walk| {
            Json::Object(vec![
                (
                    "nodes",
                    Json::Array(
                        walk.nodes
                            .iter()
                            .map(|node| Json::Number(*node as u64))
                            .collect(),
                    ),
                ),
                ("slack", Json::Float(walk.slack)),
                ("from", Json::text(walk.from.clone())),
                ("to", Json::text(walk.to.clone())),
            ])
        })
        .collect();
    Json::Object(vec![
        ("nodes", Json::Array(nodes)),
        ("links", Json::Array(links)),
        ("walks", Json::Array(walks)),
    ])
}

const TEMPLATE: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>crawdad — the failing paths as demand</title>
<style>
  :root { color-scheme: dark; --bg: #101216; --panel: #171a20; --ink: #e8eaee; --muted: #8b93a3; --line: #2a2f38; --hot: #d97a3a; --warm: #8a4b24; }
  * { box-sizing: border-box; }
  body { margin: 0; background: var(--bg); color: var(--ink); font: 14px/1.5 ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif; }
  header { padding: 22px 28px 6px; }
  h1 { margin: 0; font-size: 20px; font-weight: 600; letter-spacing: .01em; }
  header p { margin: 6px 0 0; color: var(--muted); max-width: 980px; }
  main { display: grid; grid-template-columns: minmax(0, 1fr) 330px; gap: 18px; padding: 14px 28px 28px; align-items: start; }
  #canvas { width: 100%; height: auto; background: var(--panel); border: 1px solid var(--line); border-radius: 10px; }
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
  <h1>the failing paths, as demand</h1>
  <p>One unit per violated endpoint, pushed backwards from its latch along its walk. The node grows as the load arrives; the link thickens with the paths that cross it. The pulse is the slime mold's unit moving.</p>
</header>
<main>
  <svg id="canvas" viewBox="0 0 1100 720" role="img" aria-label="The timing report as a graph; demand flows backwards along the walks."></svg>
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
      <div><i style="width:18px;height:18px"></i>node size = paths carrying the cell</div>
      <div><i style="width:26px;height:6px;border-radius:3px"></i>link width = paths crossing it</div>
      <div>dashed = the signal returns to an earlier column</div>
    </div>
  </aside>
</main>
<script>const DATA = /*DATA*/;</script>
<script>
(() => {
  const SVG = 'http://www.w3.org/2000/svg';
  const nodes = DATA.nodes, links = DATA.links, walks = DATA.walks;
  const canvas = document.getElementById('canvas');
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
  const maxLink = Math.max(1, ...links.map(link => link.paths));
  const finalLoads = (() => {
    const loads = new Float64Array(nodes.length);
    for (const step of steps) loads[step.node] += 1;
    return Math.max(1, ...loads);
  })();
  const lineEls = links.map((link) => {
    const line = document.createElementNS(SVG, 'line');
    line.setAttribute('stroke', '#2b3039');
    line.setAttribute('stroke-linecap', 'round');
    if (nodes[link.to].x <= nodes[link.from].x) line.setAttribute('stroke-dasharray', '3 5');
    canvas.appendChild(line);
    return line;
  });
  const nodeEls = nodes.map((node) => {
    const group = document.createElementNS(SVG, 'g');
    const halo = document.createElementNS(SVG, 'circle');
    halo.setAttribute('fill', 'none');
    halo.setAttribute('stroke', '#d97a3a');
    halo.setAttribute('stroke-opacity', '0');
    halo.setAttribute('stroke-width', '1.5');
    const circle = document.createElementNS(SVG, 'circle');
    circle.setAttribute('fill', '#2b3039');
    circle.setAttribute('stroke', '#454c59');
    circle.setAttribute('stroke-width', '1');
    const text = document.createElementNS(SVG, 'text');
    text.setAttribute('font-size', '16');
    text.setAttribute('fill', '#c7ccd6');
    text.setAttribute('pointer-events', 'none');
    const title = document.createElementNS(SVG, 'title');
    title.textContent = `${node.cell} — ${node.stage}, ${node.paths} paths, fanout ${node.fanout}`;
    group.appendChild(title);
    group.appendChild(halo);
    group.appendChild(circle);
    group.appendChild(text);
    canvas.appendChild(group);
    return { halo, circle, text };
  });
  const pulse = document.createElementNS(SVG, 'circle');
  pulse.setAttribute('fill', '#d97a3a');
  pulse.setAttribute('fill-opacity', '0.95');
  pulse.setAttribute('r', '5');
  pulse.setAttribute('cx', '-20');
  pulse.setAttribute('cy', '-20');
  canvas.appendChild(pulse);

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
    links.forEach((link, index) => {
      const a = nodes[link.from], b = nodes[link.to];
      const line = lineEls[index];
      line.setAttribute('x1', a.x); line.setAttribute('y1', a.y);
      line.setAttribute('x2', b.x); line.setAttribute('y2', b.y);
      line.setAttribute('stroke-width', (0.8 + 4.2 * edgeLoads[index] / maxLink).toFixed(2));
      line.setAttribute('stroke', edgeLoads[index] > 0 ? '#8a4b24' : '#2b3039');
    });
    nodes.forEach((node, index) => {
      const { halo, circle, text } = nodeEls[index];
      const load = loads[index];
      const share = Math.min(1, load / finalLoads);
      const r = node.r * (0.35 + 0.65 * share);
      circle.setAttribute('cx', node.x); circle.setAttribute('cy', node.y);
      circle.setAttribute('r', r.toFixed(2));
      circle.setAttribute('fill', load > 0 ? '#d97a3a' : '#2b3039');
      circle.setAttribute('fill-opacity', (0.12 + 0.78 * share).toFixed(2));
      halo.setAttribute('cx', node.x); halo.setAttribute('cy', node.y);
      halo.setAttribute('r', (r + 4).toFixed(2));
      const hot = state.step > 0 && steps[state.step - 1].node === index;
      halo.setAttribute('stroke-opacity', hot ? '0.9' : '0');
      const anchor = node.x < 100 ? 'start' : node.x > 1000 ? 'end' : 'middle';
      text.setAttribute('text-anchor', anchor);
      text.setAttribute('x', node.x);
      text.setAttribute('y', node.y - r - 8);
      const label = node.paths >= 14 || hot;
      text.setAttribute('fill-opacity', label ? '1' : '0');
      text.textContent = node.cell;
    });
    const current = state.step > 0 ? steps[state.step - 1] : null;
    if (current) {
      const node = nodes[current.node];
      const walk = walks[current.walk];
      pulse.setAttribute('cx', node.x);
      pulse.setAttribute('cy', node.y);
      pulse.setAttribute('r', (6 + 10 * loads[current.node] / finalLoads).toFixed(2));
      document.getElementById('slack').textContent = walk.slack.toFixed(3) + ' ns';
      document.getElementById('path').textContent = `${current.walk + 1} / ${walks.length}`;
      document.getElementById('step').textContent = `${state.step} / ${steps.length}`;
      document.getElementById('cell').textContent = node.cell;
      document.getElementById('load').textContent = String(loads[current.node]);
      document.getElementById('ends').textContent = `${walk.from} → ${walk.to}`;
    } else {
      pulse.setAttribute('cx', '-20');
      pulse.setAttribute('cy', '-20');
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
    fn the_page_carries_the_graph_and_the_walks() {
        let page = render(&graph());
        assert!(page.starts_with("<!doctype html>"));
        assert!(page.contains("const DATA = {"));
        assert!(page.contains("\"walks\""));
        assert!(page.contains("LessThan0~1"));
        assert!(page.contains("-2.5"));
        assert!(!page.contains("stateDiagram"));
    }

    #[test]
    fn the_layout_puts_each_stage_in_its_own_column() {
        let graph = graph();
        let positions = layout(&graph);
        assert_eq!(positions.len(), 3);
        assert!(positions[0].0 < positions[1].0);
        assert!(positions[1].0 < positions[2].0);
        for (x, y, r) in positions {
            assert!((0.0..=1500.0).contains(&x));
            assert!((0.0..=900.0).contains(&y));
            assert!(r >= 6.0);
        }
    }
}
