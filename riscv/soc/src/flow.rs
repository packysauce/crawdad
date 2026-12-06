//! The failing paths as demand: which cell carries every one of them.
//!
//! This is the slime mold's computation, reduced to what a timing report can answer. One unit of
//! demand per violated endpoint, walked backwards along the cells the report names for it; a cell
//! that appears on many paths is a shared tube, and a change to it buys every path it carries.
//! The report only names cells that are already on a path, so this cannot list the dead ones —
//! that needs the fitted netlist, not the path report. What it can say is the opposite and more
//! useful fact: which one cell every failing path goes through.
//!
//! The split in `maph::toolbox::load_for` is equal because a proof's prerequisites are equally
//! weighted; a timing path is already a chain, so the honest version here is one whole unit per
//! path, with no split to defend. The cell counts are path memberships, not nanoseconds: a cell
//! on twenty paths is shared by twenty failures, not twenty times slower.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use crate::graph::{self, Graph};
use crate::html::Json;
use crate::paths::Critical;

/// One cell, and how many of the failing paths carry it.
#[derive(Clone, Debug)]
pub struct Cell {
    pub name: String,
    pub short: String,
    /// How many paths name this cell.
    pub paths: usize,
    /// The largest fanout the report wrote for it.
    pub fanout: u32,
    /// `incr` summed over the paths that carry it — a path-cost, not a wall time.
    pub ns: f64,
    pub family: &'static str,
}

/// One link the demand moves along, named by its endpoints.
#[derive(Clone, Debug)]
pub struct Link {
    pub from: String,
    pub to: String,
    pub paths: usize,
}

/// Count every cell over every failing path.
pub fn of(paths: &[Critical]) -> Vec<Cell> {
    of_graph(&Graph::of(paths))
}

/// The cells a graph's walks carry, busiest first.
pub fn of_graph(graph: &Graph) -> Vec<Cell> {
    let mut cells: Vec<Cell> = graph
        .nodes
        .iter()
        .map(|node| Cell {
            name: node.cell.clone(),
            short: node.cell.clone(),
            paths: node.paths,
            fanout: node.fanout,
            ns: node.ns,
            family: family(&node.cell),
        })
        .collect();
    cells.sort_by(|a, b| {
        b.paths
            .cmp(&a.paths)
            .then_with(|| b.fanout.cmp(&a.fanout))
            .then_with(|| b.ns.total_cmp(&a.ns))
    });
    cells
}

/// The links the demand actually moves along, busiest first.
pub fn links(graph: &Graph) -> Vec<Link> {
    let mut links: Vec<Link> = graph
        .links()
        .into_iter()
        .map(|(edge, from, to)| Link {
            from: from.cell.clone(),
            to: to.cell.clone(),
            paths: edge.paths,
        })
        .collect();
    links.sort_by(|a, b| b.paths.cmp(&a.paths));
    links
}

/// The map: the shared tubes first, then the links they move along, then the families.
pub fn draw(cells: &[Cell], links: &[Link], paths: usize) -> String {
    let shared: Vec<&Link> = links.iter().filter(|link| link.paths > 1).collect();
    let mut out = String::from("congestion\n\n");
    let _ = writeln!(
        out,
        "  {paths} violated path{}, {} distinct cell{}, {} shared link{}\n",
        plural(paths),
        cells.len(),
        plural(cells.len()),
        shared.len(),
        plural(shared.len()),
    );
    let _ = writeln!(
        out,
        "  {:>5}  {:>7}  {:>9}  {:<10}  {}",
        "paths", "fanout", "ns·paths", "family", "cell"
    );
    for cell in cells.iter().take(20) {
        let _ = writeln!(
            out,
            "  {:>5}  {:>7}  {:>9.3}  {:<10}  {}",
            cell.paths, cell.fanout, cell.ns, cell.family, cell.short,
        );
    }
    if cells.len() > 20 {
        let _ = writeln!(out, "  … {} more", cells.len() - 20);
    }

    if let Some(top) = cells.first() {
        let _ = writeln!(
            out,
            "\n  {} on {} of {paths} paths{}",
            top.short,
            top.paths,
            if top.paths == paths {
                " — the tube every failing path shares"
            } else {
                " — the busiest tube"
            },
        );
        let _ = writeln!(
            out,
            "  {} fanout on the worst sighting; a change here has to answer to that many sinks",
            top.fanout,
        );
    }

    if !shared.is_empty() {
        let _ = writeln!(out, "\n  the shared links — where the demand moves");
        let _ = writeln!(out, "  {:>5}  {}", "paths", "link");
        for link in shared.iter().take(12) {
            let _ = writeln!(out, "  {:>5}  {} → {}", link.paths, link.from, link.to);
        }
        if shared.len() > 12 {
            let _ = writeln!(out, "  … {} more", shared.len() - 12);
        }
    }

    let mut families: BTreeMap<&'static str, (usize, usize)> = BTreeMap::new();
    for cell in cells {
        let entry = families.entry(cell.family).or_default();
        entry.0 += 1;
        entry.1 += cell.paths;
    }
    let mut ranked: Vec<(&str, (usize, usize))> = families
        .into_iter()
        .map(|(name, counts)| (name, counts))
        .collect();
    ranked.sort_by(|a, b| b.1 .1.cmp(&a.1 .1));
    let _ = writeln!(out, "\n  by family");
    let _ = writeln!(out, "  {:<10}  {:>8}  {:>8}", "family", "cells", "paths");
    for (family, (count, memberships)) in ranked {
        let _ = writeln!(out, "  {family:<10}  {count:>8}  {memberships:>8}");
    }
    out
}

/// The map as JSON.
pub fn json(cells: &[Cell], links: &[Link], paths: usize) -> String {
    let cells = cells
        .iter()
        .map(|cell| {
            Json::Object(vec![
                ("name", Json::text(cell.name.clone())),
                ("short", Json::text(cell.short.clone())),
                ("paths", Json::Number(cell.paths as u64)),
                ("fanout", Json::Number(u64::from(cell.fanout))),
                ("ns", Json::Float(cell.ns)),
                ("family", Json::text(cell.family)),
            ])
        })
        .collect();
    let links = links
        .iter()
        .map(|link| {
            Json::Object(vec![
                ("from", Json::text(link.from.clone())),
                ("to", Json::text(link.to.clone())),
                ("paths", Json::Number(link.paths as u64)),
            ])
        })
        .collect();
    Json::Object(vec![
        ("paths", Json::Number(paths as u64)),
        ("cells", Json::Array(cells)),
        ("links", Json::Array(links)),
    ])
    .render()
}

/// The congestion graph as a **demand plan**: the shape `carry flow --graph` reads.
///
/// The goal is where the worst walk ends -- the capture side, the cell whose slack was missed. Its
/// `needs` are the cells that feed it, so the ask walks *back* down the dataflow and stops where
/// the report stops: at a launch endpoint, which nothing feeds and which therefore absorbs. What a
/// row leaves behind is the share of that violated path's demand the cell has to carry, which is
/// the question "where is the timing going" asked as arithmetic instead of by eye.
///
/// A file rather than a pipe because the two ends are separate checkouts:
///
/// ```text
/// soc map plan --fit board/pocket/src/fpga/output_files > /tmp/timing.json
/// carry flow --graph /tmp/timing.json            # in the proofcarry checkout
/// ```
pub fn plan(directory: &Path) -> Result<String, String> {
    let graph = graph::read(directory)?;
    Ok(plan_of(&graph))
}

/// The plan for a graph already read, so a test needs no Quartus output.
pub fn plan_of(graph: &Graph) -> String {
    let worst = graph
        .walks
        .iter()
        .min_by(|a, b| a.slack.total_cmp(&b.slack));
    let goal = worst.and_then(|walk| walk.nodes.last().copied());

    // Edge direction is the dataflow, so what feeds a cell is the set of edges pointing at it.
    // A cell may be reported twice (`Graph` collapses pins, not repeats), so the duplicates go.
    let mut feeds: Vec<Vec<usize>> = vec![Vec::new(); graph.nodes.len()];
    for edge in &graph.edges {
        if !feeds[edge.to].contains(&edge.from) {
            feeds[edge.to].push(edge.from);
        }
    }
    let nodes: Vec<Json> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(at, node)| {
            Json::Object(vec![
                ("name", Json::text(node.cell.clone())),
                // A cell nothing feeds is where the walk began: a launch endpoint, not a place to
                // spend effort, so the demand stops there instead of passing on.
                ("built", Json::Bool(feeds[at].is_empty())),
                (
                    "needs",
                    Json::Array(
                        feeds[at]
                            .iter()
                            .map(|from| Json::Number(*from as u64))
                            .collect(),
                    ),
                ),
            ])
        })
        .collect();
    Json::Object(vec![
        (
            "goal",
            match goal {
                Some(at) => Json::Number(at as u64),
                None => Json::Null,
            },
        ),
        ("nodes", Json::Array(nodes)),
    ])
    .render()
}

/// Read the report as a graph, count the demand, and render it.
pub fn map(directory: &Path, json: bool) -> Result<String, String> {
    let graph = graph::read(directory)?;
    let cells = of_graph(&graph);
    let shared = links(&graph);
    Ok(if json {
        self::json(&cells, &shared, graph.walks.len())
    } else {
        draw(&cells, &shared, graph.walks.len())
    })
}

fn family(name: &str) -> &'static str {
    if name.contains("LessThan") {
        "compare"
    } else if name.contains("Equal") {
        "equal"
    } else if name.contains("_e_") {
        "glue"
    } else if name.contains("Add") {
        "add"
    } else {
        "other"
    }
}

fn plural(count: usize) -> &'static str {
    if count == 1 {
        ""
    } else {
        "s"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Element;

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

    const SHARED: &str =
        "ic|spade_machine_inst|sp_core_0|sp_check_regions_0|sp_decide_0|_e_2418[0]~0|combout";
    const EQUAL: &str = "ic|spade_machine_inst|sp_core_0|Equal65~43_Duplicate|combout";
    const CLOCK: &str = "clk_74a~input|o";

    #[test]
    fn a_cell_on_two_paths_carries_both() {
        let a = path(vec![
            cell(CLOCK, 0.8, 3, "IOIBUF_X38_Y0_N1"),
            cell(SHARED, 0.5, 3, "LABCELL_X24_Y20_N18"),
            cell(EQUAL, 0.4, 47, "LABCELL_X25_Y20_N54"),
        ]);
        let b = path(vec![
            cell(SHARED, 0.6, 6, "LABCELL_X24_Y20_N18"),
            cell(EQUAL, 0.4, 47, "LABCELL_X25_Y20_N54"),
        ]);
        let cells = of(&[a, b]);
        let equal = cells
            .iter()
            .find(|c| c.short.starts_with("Equal"))
            .expect("the equality");
        assert_eq!(equal.paths, 2);
        assert_eq!(equal.fanout, 47);
        assert!((equal.ns - 0.8).abs() < 1e-9);
        assert_eq!(equal.family, "equal");
        let shared = cells
            .iter()
            .find(|c| c.short.starts_with("_e_"))
            .expect("the mux");
        assert_eq!(shared.paths, 2);
        assert_eq!(shared.fanout, 6, "the largest fanout wins");
        assert_eq!(shared.family, "glue");
    }

    #[test]
    fn the_clock_and_the_hierarchy_are_not_cells() {
        let cells = of(&[path(vec![
            cell(CLOCK, 0.8, 3, "IOIBUF_X38_Y0_N1"),
            cell("core:sp_core_0", 0.0, 1, "LABCELL_X1_Y1_N0"),
        ])]);
        assert!(cells.is_empty());
    }

    #[test]
    fn one_path_counts_a_cell_once() {
        let cells = of(&[path(vec![
            cell(SHARED, 0.5, 3, "LABCELL_X24_Y20_N18"),
            cell(SHARED, 0.5, 3, "LABCELL_X24_Y20_N18"),
        ])]);
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0].paths, 1);
    }

    /// The plan is the shape `carry flow --graph` reads: an index goal, `needs` pointing back down
    /// the dataflow, and `built` on the cell nothing feeds, which is where the ask stops.
    ///
    /// The bytes are printed so the cross-check with the other repository can use the emitter's
    /// real output rather than a hand-written sample:
    ///
    /// ```text
    /// cargo test -p soc a_plan_walks -- --nocapture
    /// ```
    #[test]
    fn a_plan_walks_the_worst_path_back_to_its_source() {
        let graph = Graph::of(&[path(vec![
            cell(
                "ic|spade_machine_inst|sp_core_0|sp_pc_q[3]~DUPLICATE|q",
                0.1,
                2,
                "FF_X1_Y1_N0",
            ),
            cell(SHARED, 0.5, 3, "LABCELL_X24_Y20_N18"),
            cell(EQUAL, 0.4, 47, "LABCELL_X25_Y20_N54"),
        ])]);
        let plan = plan_of(&graph);
        println!("{plan}");
        assert!(plan.contains("\"goal\":2"), "{plan}");
        assert_eq!(
            plan.matches("\"built\":true").count(),
            1,
            "only the launch endpoint absorbs: {plan}"
        );
        assert!(plan.contains("\"needs\":[0]"), "{plan}");
        assert!(plan.contains("\"needs\":[1]"), "{plan}");
        assert!(plan.contains("\"needs\":[]"), "{plan}");
    }

    /// A register is on a path through more than one pin; the pins are one tube.
    #[test]
    fn the_pins_of_one_cell_are_one_tube() {
        let cells = of(&[path(vec![
            cell(
                "ic|spade_machine_inst|sp_core_0|sp_pc_q[19]~DUPLICATE|clk",
                0.0,
                38,
                "FF_X24_Y23_N14",
            ),
            cell(
                "ic|spade_machine_inst|sp_core_0|sp_pc_q[19]~DUPLICATE|q",
                0.655,
                38,
                "FF_X24_Y23_N14",
            ),
        ])]);
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0].paths, 1);
        assert_eq!(cells[0].short, "sp_pc_q[19]~DUPLICATE");
        assert!((cells[0].ns - 0.655).abs() < 1e-9);
    }

    #[test]
    fn the_link_between_two_shared_cells_carries_both_paths() {
        let a = path(vec![
            cell(SHARED, 0.5, 3, "LABCELL_X24_Y20_N18"),
            cell(EQUAL, 0.4, 47, "LABCELL_X25_Y20_N54"),
        ]);
        let b = path(vec![
            cell(SHARED, 0.6, 3, "LABCELL_X24_Y20_N18"),
            cell(EQUAL, 0.4, 47, "LABCELL_X25_Y20_N54"),
        ]);
        let graph = Graph::of(&[a, b]);
        let links = links(&graph);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].paths, 2);
        assert_eq!(links[0].from, "_e_2418[0]~0");
        assert_eq!(links[0].to, "Equal65~43_Duplicate");
    }
}
