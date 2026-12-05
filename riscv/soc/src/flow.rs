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

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use crate::html::Json;
use crate::paths::{self, Critical};
use crate::shapes;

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

/// Count every cell over every failing path.
pub fn of(paths: &[Critical]) -> Vec<Cell> {
    let mut cells: BTreeMap<String, Cell> = BTreeMap::new();
    for path in paths {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for element in &path.elements {
            if element.kind != "CELL" {
                continue;
            }
            if shapes::stage(element).is_none() {
                continue;
            }
            // A cell appears once per pin on a path (`clk`, `q`, `datad`); the pin is not another
            // tube. Key by the cell name, so the two sightings merge — but both pins' delay is
            // the cell's, and both fanouts are sightings of the same cell.
            let short = shapes::short(&element.name);
            let first = seen.insert(short.clone());
            let entry = cells.entry(short.clone()).or_insert_with(|| Cell {
                name: element.name.clone(),
                short,
                paths: 0,
                fanout: 0,
                ns: 0.0,
                family: family(&element.name),
            });
            entry.fanout = entry.fanout.max(element.fanout);
            entry.ns += element.incr;
            if first {
                entry.paths += 1;
            }
        }
    }
    let mut cells: Vec<Cell> = cells.into_values().collect();
    cells.sort_by(|a, b| {
        b.paths
            .cmp(&a.paths)
            .then_with(|| b.fanout.cmp(&a.fanout))
            .then_with(|| b.ns.total_cmp(&a.ns))
    });
    cells
}

/// The map: the shared tubes first, then the families they belong to.
pub fn draw(cells: &[Cell], paths: usize) -> String {
    let mut out = String::from("congestion\n\n");
    let _ = writeln!(
        out,
        "  {paths} violated path{}, {} distinct cell{}\n",
        plural(paths),
        cells.len(),
        plural(cells.len()),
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
pub fn json(cells: &[Cell], paths: usize) -> String {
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
    Json::Object(vec![
        ("paths", Json::Number(paths as u64)),
        ("cells", Json::Array(cells)),
    ])
    .render()
}

/// Read the report, count the demand, and render it.
pub fn map(directory: &Path, json: bool) -> Result<String, String> {
    let paths = paths::read(directory)?;
    let cells = of(&paths);
    Ok(if json {
        self::json(&cells, paths.len())
    } else {
        draw(&cells, paths.len())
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
}
