//! The path report as a graph, so the maps are traversals rather than three scans.
//!
//! A `paths.rpt` is a list of walks, and a walk is already a traversal. The union is a graph:
//! nodes are the **cells** (one node per cell, not per bit or pin), edges are the links between
//! consecutive cells on a walk, and each [`Walk`] is the path the signal took with the slack it
//! had. Building it once is what makes the maps visitors — [`crate::shapes`] reads the node stages
//! in walk order, [`crate::flow`] pushes demand along the edges, and [`crate::typestate`] names
//! the guard at the walk's source.
//!
//! # Node identity
//!
//! The fitter names one cell once per pin (`sp_pc_q[19]~DUPLICATE|clk`, `…|q`), and every one of
//! those pins is the same tube. The node is the cell name with the pin taken off, so a path that
//! crosses the same cell through two pins contributes one node and one walk edge to the graph.
//!
//! # A walk is not a graph path
//!
//! The graph is the union of the walks, and a walk may revisit a cell — the four `pc → … → pc`
//! paths return to the register they started from. So this graph can have a cycle even though
//! every individual signal path is acyclic. That is why the JSON emits `walks` separately from
//! `nodes`/`edges`: the walks are acyclic by construction, the union is not.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use crate::paths::{self, Critical, Element};

/// The stage a cell belongs to, or `None` for the clock path and the hierarchy rows.
///
/// The tokens are the vocabulary the tables print: `pc` and `raddr` name where the signal starts,
/// `compare`/`priority`/`decision` are the PMP matcher's three pieces, `pmp` is the bank it reads,
/// and `mux`/`add`/`lut`/`ff` are everything else. The order of the checks matters: a cell inside
/// `sp_entry_7` is `pmp` even if its leaf is a generic LUT.
pub fn stage(element: &Element) -> Option<&'static str> {
    // The clock arrives by IBUF and the global network; it is on the path but not part of the
    // journey across the fabric.
    if element.site.starts_with("IOIBUF") || element.site.starts_with("CLKCTRL") {
        return None;
    }
    let name = element.name.as_str();
    // A bare module row (`core:sp_core_0`) is the hierarchy, not something a change could touch.
    // A signal inside the hierarchy has a `|` and is a cell or a register.
    if name.contains(':') && !name.contains('|') && !name.contains('~') {
        return None;
    }
    if name.contains("sp_covers") || name.contains("LessThan") {
        return Some("compare");
    }
    if name.contains("sp_decide") || name.contains("sp_settle") {
        return Some("priority");
    }
    if name.contains("Equal") {
        return Some("decision");
    }
    if name.contains("sp_bank") || name.contains("sp_entry") {
        return Some("pmp");
    }
    if name.contains("pc_q") {
        return Some("pc");
    }
    if name.contains("request_addr") {
        return Some("raddr");
    }
    if name.contains("state_q") {
        return Some("state");
    }
    if name.contains("mtvec") {
        return Some("mtvec");
    }
    if name.contains("_e_") {
        return Some("mux");
    }
    if name.contains("Add") {
        return Some("add");
    }
    if element.site.starts_with("FF") {
        return Some("ff");
    }
    Some("lut")
}

/// The part of a netlist name a reader would use: the signal, or the cell before its pin.
pub fn short(name: &str) -> String {
    let parts: Vec<&str> = name.split('|').filter(|part| !part.is_empty()).collect();
    match parts.len() {
        0 => name.to_string(),
        1 => parts[0].to_string(),
        _ => {
            let last = parts[parts.len() - 1];
            // A cell's last segment is the pin; the one before it is the cell. A register's last
            // segment is the signal; the one before it is the module.
            if matches!(
                last,
                "datad"
                    | "datae"
                    | "dataf"
                    | "datac"
                    | "dataa"
                    | "datab"
                    | "combout"
                    | "sumout"
                    | "cout"
                    | "cin"
                    | "q"
                    | "d"
                    | "clk"
            ) {
                parts[parts.len() - 2].to_string()
            } else {
                last.to_string()
            }
        }
    }
}

/// One cell, with the facts the walks give it.
#[derive(Clone, Debug, Default)]
pub struct Node {
    /// The cell name, with the pin taken off.
    pub cell: String,
    /// The stage the cell belongs to, from [`stage`].
    pub stage: &'static str,
    /// The largest fanout the report wrote for it.
    pub fanout: u32,
    /// How many walks cross it.
    pub paths: usize,
    /// `incr` summed over every sighting, pins included — a path-cost, not a wall time.
    pub ns: f64,
}

/// One link the signal took: `from` feeds `to` on `paths` walks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub paths: usize,
}

/// One reported path, as the node indices it visits.
#[derive(Clone, Debug, Default)]
pub struct Walk {
    /// The cells in order, consecutive pins collapsed. A cell may appear twice if the signal
    /// returns to it; the walk is a traversal, not a set.
    pub nodes: Vec<usize>,
    pub slack: f64,
    pub levels: u32,
    pub from: String,
    pub to: String,
    pub routing: f64,
    pub logic: f64,
    /// Logic nanoseconds by stage for this walk.
    pub stages_ns: BTreeMap<&'static str, f64>,
    /// The site span of the logic cells, when the report named sites.
    pub span: Option<(u32, u32, u32, u32)>,
}

/// The union of the walks.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub walks: Vec<Walk>,
}

impl Graph {
    /// Build the graph by walking every report path once.
    pub fn of(paths: &[Critical]) -> Self {
        let mut graph = Graph::default();
        let mut index: BTreeMap<String, usize> = BTreeMap::new();
        let mut edge_index: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for path in paths {
            let mut walk = Walk {
                slack: path.slack,
                levels: path.levels,
                from: short(&path.from),
                to: short(&path.to),
                routing: path.leg("Data", "IC"),
                logic: path.leg("Data", "Cell"),
                span: span(path),
                ..Default::default()
            };
            let mut seen_nodes: BTreeSet<usize> = BTreeSet::new();
            let mut seen_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
            let mut last: Option<usize> = None;
            for element in &path.elements {
                if element.kind != "CELL" {
                    continue;
                }
                let Some(stage) = stage(element) else {
                    continue;
                };
                let cell = short(&element.name);
                let node = *index.entry(cell.clone()).or_insert_with(|| {
                    graph.nodes.push(Node {
                        cell,
                        stage,
                        ..Default::default()
                    });
                    graph.nodes.len() - 1
                });
                let entry = &mut graph.nodes[node];
                entry.fanout = entry.fanout.max(element.fanout);
                entry.ns += element.incr;
                if seen_nodes.insert(node) {
                    entry.paths += 1;
                }
                *walk.stages_ns.entry(stage).or_default() += element.incr;
                // A pin of the same cell is not a hop.
                if last == Some(node) {
                    continue;
                }
                if let Some(from) = last {
                    let key = (from, node);
                    let edge = *edge_index.entry(key).or_insert_with(|| {
                        graph.edges.push(Edge {
                            from,
                            to: node,
                            ..Default::default()
                        });
                        graph.edges.len() - 1
                    });
                    if seen_edges.insert(key) {
                        graph.edges[edge].paths += 1;
                    }
                }
                walk.nodes.push(node);
                last = Some(node);
            }
            if !walk.nodes.is_empty() {
                graph.walks.push(walk);
            }
        }
        graph
    }

    /// The busiest links, the tubes demand actually moves along.
    pub fn links(&self) -> Vec<(&Edge, &Node, &Node)> {
        let mut links: Vec<(&Edge, &Node, &Node)> = self
            .edges
            .iter()
            .map(|edge| (edge, &self.nodes[edge.from], &self.nodes[edge.to]))
            .collect();
        links.sort_by(|a, b| b.0.paths.cmp(&a.0.paths));
        links
    }

    /// The map: the walks, the counts, and the busiest links.
    pub fn draw(&self) -> String {
        let mut out = String::from("graph\n\n");
        let _ = writeln!(
            out,
            "  {} walks, {} nodes, {} links\n",
            self.walks.len(),
            self.nodes.len(),
            self.edges.len(),
        );
        let _ = writeln!(
            out,
            "  {:>3}  {:>8}  {:>5}  from → to",
            "#", "slack", "nodes"
        );
        for (index, walk) in self.walks.iter().enumerate().take(20) {
            let _ = writeln!(
                out,
                "  {:>3}  {:>8.3}  {:>5}  {} → {}",
                index + 1,
                walk.slack,
                walk.nodes.len(),
                walk.from,
                walk.to,
            );
        }
        if self.walks.len() > 20 {
            let _ = writeln!(out, "  … {} more", self.walks.len() - 20);
        }
        let links = self.links();
        let shared: Vec<(&Edge, &Node, &Node)> = links
            .iter()
            .filter(|(edge, _, _)| edge.paths > 1)
            .copied()
            .collect();
        if !shared.is_empty() {
            let _ = writeln!(out, "\n  the busiest links");
            for &(edge, from, to) in shared.iter().take(12) {
                let _ = writeln!(out, "  {:>5}  {} → {}", edge.paths, from.cell, to.cell);
            }
            if shared.len() > 12 {
                let _ = writeln!(out, "  … {} more", shared.len() - 12);
            }
        }
        out
    }

    /// The map's JSON: nodes, links and walks, so another tool can traverse the same graph.
    pub fn json(&self) -> String {
        let nodes = self
            .nodes
            .iter()
            .map(|node| {
                crate::html::Json::Object(vec![
                    ("cell", crate::html::Json::text(node.cell.clone())),
                    ("kind", crate::html::Json::text(node.stage)),
                    ("paths", crate::html::Json::Number(node.paths as u64)),
                    ("fanout", crate::html::Json::Number(u64::from(node.fanout))),
                    ("ns", crate::html::Json::Float(node.ns)),
                ])
            })
            .collect();
        let edges = self
            .edges
            .iter()
            .map(|edge| {
                crate::html::Json::Object(vec![
                    ("from", crate::html::Json::Number(edge.from as u64)),
                    ("to", crate::html::Json::Number(edge.to as u64)),
                    ("paths", crate::html::Json::Number(edge.paths as u64)),
                ])
            })
            .collect();
        let walks = self
            .walks
            .iter()
            .map(|walk| {
                crate::html::Json::Object(vec![
                    (
                        "nodes",
                        crate::html::Json::Array(
                            walk.nodes
                                .iter()
                                .map(|node| crate::html::Json::Number(*node as u64))
                                .collect(),
                        ),
                    ),
                    ("slack", crate::html::Json::Float(walk.slack)),
                    ("levels", crate::html::Json::Number(u64::from(walk.levels))),
                    ("from", crate::html::Json::text(walk.from.clone())),
                    ("to", crate::html::Json::text(walk.to.clone())),
                ])
            })
            .collect();
        crate::html::Json::Object(vec![
            ("nodes", crate::html::Json::Array(nodes)),
            ("links", crate::html::Json::Array(edges)),
            ("walks", crate::html::Json::Array(walks)),
        ])
        .render()
    }
}

fn span(path: &Critical) -> Option<(u32, u32, u32, u32)> {
    let walk = path.walk();
    let &(first_x, first_y) = walk.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first_x, first_y, first_x, first_y);
    for (x, y) in walk {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    Some((x0, y0, x1, y1))
}

/// Read the report as one graph.
pub fn read(directory: &Path) -> Result<Graph, String> {
    Ok(Graph::of(&paths::read(directory)?))
}

/// Read the report as a graph and choose the backend.
pub fn map(directory: &Path, json: bool) -> Result<String, String> {
    let graph = read(directory)?;
    Ok(if json { graph.json() } else { graph.draw() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(name: &str, incr: f64, fanout: u32, site: &str) -> Element {
        Element {
            incr,
            kind: "CELL".to_string(),
            fanout,
            site: site.to_string(),
            name: name.to_string(),
            ..Default::default()
        }
    }

    fn path(cells: Vec<Element>) -> Critical {
        Critical {
            elements: cells,
            ..Default::default()
        }
    }

    const PC: &str = "core_top:ic|core:sp_core_0|sp_pc_q[19]~DUPLICATE";
    const LESS: &str = "ic|core:sp_core_0|sp_covers_3|LessThan0~4|datad";
    const MUX: &str = "ic|core:sp_core_0|sp_decide_0|_e_2418[0]~0|combout";

    #[test]
    fn a_walk_keeps_the_cells_in_order() {
        let graph = Graph::of(&[path(vec![
            cell(PC, 0.5, 38, "FF_X24_Y23_N14"),
            cell(LESS, 0.5, 2, "LABCELL_X17_Y16_N39"),
            cell(MUX, 0.5, 3, "LABCELL_X24_Y20_N18"),
        ])]);
        assert_eq!(graph.nodes.len(), 3);
        assert_eq!(graph.edges.len(), 2);
        assert_eq!(graph.walks.len(), 1);
        let walk = &graph.walks[0];
        assert_eq!(walk.nodes.len(), 3);
        assert_eq!(graph.nodes[walk.nodes[0]].stage, "pc");
        assert_eq!(graph.nodes[walk.nodes[1]].stage, "compare");
        assert_eq!(graph.nodes[walk.nodes[2]].stage, "priority");
        assert_eq!(graph.edges[0].from, walk.nodes[0]);
        assert_eq!(graph.edges[0].to, walk.nodes[1]);
        assert_eq!(graph.edges[0].paths, 1);
    }

    #[test]
    fn a_shared_cell_is_one_node_and_a_shared_link_is_one_edge() {
        let a = path(vec![
            cell(PC, 0.5, 38, "FF_X24_Y23_N14"),
            cell(LESS, 0.5, 2, "LABCELL_X17_Y16_N39"),
            cell(MUX, 0.5, 3, "LABCELL_X24_Y20_N18"),
        ]);
        let b = path(vec![
            cell(PC, 0.4, 38, "FF_X24_Y23_N14"),
            cell(LESS, 0.4, 2, "LABCELL_X17_Y16_N39"),
            cell(MUX, 0.4, 3, "LABCELL_X24_Y20_N18"),
        ]);
        let graph = Graph::of(&[a, b]);
        assert_eq!(graph.nodes.len(), 3);
        assert_eq!(graph.edges.len(), 2);
        assert_eq!(graph.nodes[0].paths, 2);
        assert!((graph.nodes[0].ns - 0.9).abs() < 1e-9);
        assert_eq!(graph.edges[0].paths, 2);
        let links = graph.links();
        assert_eq!(links[0].0.paths, 2);
    }

    #[test]
    fn the_pins_of_one_cell_are_one_hop() {
        let graph = Graph::of(&[path(vec![
            cell(
                "ic|core:sp_core_0|sp_pc_q[19]~DUPLICATE|clk",
                0.0,
                38,
                "FF_X24_Y23_N14",
            ),
            cell(
                "ic|core:sp_core_0|sp_pc_q[19]~DUPLICATE|q",
                0.655,
                38,
                "FF_X24_Y23_N14",
            ),
            cell(LESS, 0.5, 2, "LABCELL_X17_Y16_N39"),
        ])]);
        assert_eq!(graph.nodes.len(), 2);
        assert_eq!(graph.walks[0].nodes.len(), 2);
        assert_eq!(graph.edges.len(), 1);
        assert!((graph.nodes[0].ns - 0.655).abs() < 1e-9);
    }

    #[test]
    fn the_clock_is_not_in_the_graph() {
        let graph = Graph::of(&[path(vec![
            cell("clk_74a~input|o", 0.8, 3, "IOIBUF_X38_Y0_N1"),
            cell(PC, 0.5, 38, "FF_X24_Y23_N14"),
        ])]);
        assert_eq!(graph.nodes.len(), 1);
        assert_eq!(graph.walks[0].nodes.len(), 1);
        assert_eq!(graph.edges.len(), 0);
    }

    #[test]
    fn a_returning_walk_keeps_both_visits() {
        let graph = Graph::of(&[path(vec![
            cell(PC, 0.5, 38, "FF_X24_Y23_N14"),
            cell(LESS, 0.5, 2, "LABCELL_X17_Y16_N39"),
            cell(PC, 0.3, 38, "FF_X24_Y23_N14"),
        ])]);
        assert_eq!(graph.nodes.len(), 2);
        assert_eq!(graph.walks[0].nodes, vec![0, 1, 0]);
        assert_eq!(graph.nodes[0].paths, 1, "one walk, not two visits");
        assert_eq!(graph.edges.len(), 2);
    }
}
