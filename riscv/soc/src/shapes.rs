//! The violated paths, as shapes: names are many, shapes are few.
//!
//! `soc map path` and `soc map waterfall` read one path. This reads every path in the report and
//! groups them by the sequence of stages they walk, with bit indices and instance numbers removed,
//! so the question is "which cone is failing" rather than "which of these twenty names is
//! failing". It is the shape pass from `maph`'s Blender study — 380 node types, 279 signatures —
//! applied to a Quartus report: a fingerprint is a path with the names taken out, and a group is
//! the unit a change is made in.
//!
//! The report is external data, so the classifier is a `match` on the names the fitter kept. A
//! new family falls through to `lut` rather than failing the map; a cell this tree cares about
//! gets a token here and a test in [`tests`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use crate::html::Json;
use crate::paths::{self, Critical, Element};

/// The stages a path walks, in order, with consecutive repeats collapsed.
pub type Stages = Vec<&'static str>;

/// The stage a cell belongs to, or `None` for the clock path and the hierarchy rows.
///
/// The tokens are the vocabulary the table prints: `pc` and `raddr` name where the signal starts,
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
    if name.contains("sp_decide") {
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

/// One shape: the fingerprint, every path that has it, and what those paths cost.
#[derive(Clone, Debug)]
pub struct Group {
    pub stages: Stages,
    /// The path numbers (1-based) with this fingerprint.
    pub paths: Vec<usize>,
    pub worst: f64,
    pub mean: f64,
    /// The logic levels the paths have: one number when they agree, a range when they do not.
    pub levels: BTreeSet<u32>,
    /// `from → to` of the worst path, the one a reader can go and look at.
    pub example: String,
    /// Logic nanoseconds by stage, summed over this shape's paths.
    pub ns: BTreeMap<&'static str, f64>,
    /// Routing (`IC`) and logic (`CELL`) nanoseconds of the worst path.
    pub routing: f64,
    pub logic: f64,
    /// The site span of the worst path, when the report named sites.
    pub span: Option<(u32, u32, u32, u32)>,
}

/// The fingerprint of one path: its cell stages, in order, with runs collapsed.
pub fn fingerprint(path: &Critical) -> Stages {
    let mut stages = Stages::new();
    for element in &path.elements {
        if element.kind != "CELL" {
            continue;
        }
        let Some(stage) = stage(element) else {
            continue;
        };
        if stages.last() != Some(&stage) {
            stages.push(stage);
        }
    }
    stages
}

/// Group every path by its fingerprint, worst slack first.
pub fn of(paths: &[Critical]) -> Vec<Group> {
    let mut groups: BTreeMap<Stages, Group> = BTreeMap::new();
    let mut sums: BTreeMap<Stages, f64> = BTreeMap::new();
    for (index, path) in paths.iter().enumerate() {
        let stages = fingerprint(path);
        let group = groups.entry(stages.clone()).or_insert_with(|| Group {
            stages: stages.clone(),
            paths: Vec::new(),
            worst: f64::INFINITY,
            mean: 0.0,
            levels: BTreeSet::new(),
            example: String::new(),
            ns: BTreeMap::new(),
            routing: 0.0,
            logic: 0.0,
            span: None,
        });
        group.paths.push(index + 1);
        if path.slack < group.worst {
            group.worst = path.slack;
            group.example = format!("{} → {}", short(&path.from), short(&path.to));
            group.routing = path.leg("Data", "IC");
            group.logic = path.leg("Data", "Cell");
            group.span = span(path);
        }
        group.levels.insert(path.levels);
        for element in &path.elements {
            if element.kind != "CELL" {
                continue;
            }
            if let Some(stage) = stage(element) {
                *group.ns.entry(stage).or_default() += element.incr;
            }
        }
        *sums.entry(stages).or_default() += path.slack;
    }
    for group in groups.values_mut() {
        if let Some(sum) = sums.get(&group.stages) {
            group.mean = sum / group.paths.len() as f64;
        }
    }
    let mut groups: Vec<Group> = groups.into_values().collect();
    groups.sort_by(|a, b| {
        a.worst
            .total_cmp(&b.worst)
            .then_with(|| b.paths.len().cmp(&a.paths.len()))
    });
    groups
}

/// The map: every path grouped by shape, worst first.
pub fn draw(groups: &[Group], paths: usize) -> String {
    let mut out = String::from("shapes\n\n");
    let _ = writeln!(
        out,
        "  {paths} violated path{}, {} shape{} — names are many, shapes are few\n",
        plural(paths),
        groups.len(),
        plural(groups.len()),
    );
    let _ = writeln!(
        out,
        "  {:>5}  {:>8}  {:>8}  {:<7}  {}",
        "paths", "worst", "mean", "levels", "shape"
    );
    for group in groups {
        let _ = writeln!(
            out,
            "  {:>5}  {:>8.3}  {:>8.3}  {:<7}  {}",
            group.paths.len(),
            group.worst,
            group.mean,
            levels(group),
            join(&group.stages),
        );
    }

    if let Some(worst) = groups.first() {
        let _ = writeln!(out, "\n  the worst shape — {}", join(&worst.stages));
        let _ = writeln!(
            out,
            "    {} path{}: {}, levels {}",
            worst.paths.len(),
            plural(worst.paths.len()),
            numbers(&worst.paths),
            levels(worst),
        );
        let _ = writeln!(out, "    {}", worst.example);
        if worst.routing + worst.logic > 0.0 {
            let share = worst.routing / (worst.routing + worst.logic) * 100.0;
            let _ = writeln!(
                out,
                "    {:.3} ns routing, {:.3} ns logic — {share:.0}% routing",
                worst.routing, worst.logic,
            );
        }
        if let Some((x0, y0, x1, y1)) = worst.span {
            let _ = writeln!(out, "    the walk spans X{x0}–X{x1}, Y{y0}–Y{y1}");
        }
        let _ = writeln!(
            out,
            "\n    where its logic time goes, summed over those paths"
        );
        let mut ranked: Vec<(&str, f64)> = worst.ns.iter().map(|(s, ns)| (*s, *ns)).collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (stage, ns) in ranked {
            let _ = writeln!(out, "      {stage:<10} {ns:>8.3} ns");
        }
    }

    let _ = writeln!(out, "\n  one path per shape");
    for group in groups {
        let _ = writeln!(
            out,
            "    {:>7.3}  {}  — {}",
            group.worst,
            group.example,
            join(&group.stages),
        );
    }
    out
}

/// The map as JSON: one object per shape, with the paths and the cost that go with it.
pub fn json(groups: &[Group]) -> String {
    let shapes = groups
        .iter()
        .map(|group| {
            Json::Object(vec![
                (
                    "stages",
                    Json::Array(
                        group
                            .stages
                            .iter()
                            .map(|stage| Json::text(*stage))
                            .collect(),
                    ),
                ),
                (
                    "paths",
                    Json::Array(
                        group
                            .paths
                            .iter()
                            .map(|n| Json::Number(*n as u64))
                            .collect(),
                    ),
                ),
                ("count", Json::Number(group.paths.len() as u64)),
                ("worst", Json::Float(group.worst)),
                ("mean", Json::Float(group.mean)),
                (
                    "levels",
                    Json::Array(
                        group
                            .levels
                            .iter()
                            .map(|n| Json::Number(u64::from(*n)))
                            .collect(),
                    ),
                ),
                ("example", Json::text(group.example.clone())),
                ("routing", Json::Float(group.routing)),
                ("logic", Json::Float(group.logic)),
                (
                    "stages_ns",
                    Json::Object(
                        group
                            .ns
                            .iter()
                            .map(|(stage, ns)| (*stage, Json::Float(*ns)))
                            .collect(),
                    ),
                ),
            ])
        })
        .collect();
    Json::Object(vec![("shapes", Json::Array(shapes))]).render()
}

/// Read the report, group it, and render it.
pub fn map(directory: &Path, json: bool) -> Result<String, String> {
    let paths = paths::read(directory)?;
    let groups = of(&paths);
    Ok(if json {
        self::json(&groups)
    } else {
        draw(&groups, paths.len())
    })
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

/// The part of a netlist name a reader would use: the signal, or the cell before its pin.
pub(crate) fn short(name: &str) -> String {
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

fn join(stages: &[&'static str]) -> String {
    stages.join(" → ")
}

fn levels(group: &Group) -> String {
    match (group.levels.iter().next(), group.levels.iter().next_back()) {
        (Some(first), Some(last)) if first == last => first.to_string(),
        (Some(first), Some(last)) => format!("{first}-{last}"),
        _ => "-".to_string(),
    }
}

fn numbers(paths: &[usize]) -> String {
    let mut out = String::new();
    for (index, path) in paths.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "{path}");
    }
    out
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

    fn cell(name: &str, incr: f64, site: &str) -> Element {
        Element {
            incr,
            kind: "CELL".to_string(),
            fanout: 2,
            site: site.to_string(),
            name: name.to_string(),
            ..Default::default()
        }
    }

    fn path(slack: f64, levels: u32, cells: Vec<Element>) -> Critical {
        Critical {
            slack,
            levels,
            from: "core:sp_core_0|sp_pc_q[19]~DUPLICATE".to_string(),
            to: "core:sp_core_0|sp_crawdad_pmp_entry:sp_entry_7|sp_addr[18]_NEW218_OTERM9184"
                .to_string(),
            elements: cells,
            ..Default::default()
        }
    }

    const MATCHER: &[&str] = &[
        "core:sp_core_0|sp_pc_q[19]~DUPLICATE",
        "ic|spade_machine_inst|sp_core_0|sp_check_regions_0|sp_hits_0|sp_covers_3|LessThan0~4|datad",
        "ic|spade_machine_inst|sp_core_0|sp_check_regions_0|sp_decide_0|_e_2418[0]~0|datad",
        "ic|spade_machine_inst|sp_core_0|Equal65~43|combout",
        "ic|spade_machine_inst|sp_core_0|sp_bank_0|sp_entry_7|sp_addr[18]_NEW218|dataf",
    ];

    #[test]
    fn a_matcher_path_fingerprints_as_the_cone_it_walks() {
        let cells = MATCHER
            .iter()
            .map(|name| cell(name, 0.5, "LABCELL_X17_Y16_N39"))
            .collect();
        assert_eq!(
            fingerprint(&path(-2.653, 11, cells)),
            vec!["pc", "compare", "priority", "decision", "pmp"]
        );
    }

    #[test]
    fn repeated_stages_collapse_and_the_clock_is_not_a_stage() {
        let cells = vec![
            cell("clk_74a~input|o", 0.8, "IOIBUF_X38_Y0_N1"),
            cell(
                "ic|spade_machine_inst|sp_core_0|sp_check_regions_0|sp_hits_0|sp_covers_3|LessThan0~4|combout",
                0.5,
                "LABCELL_X17_Y16_N39",
            ),
            cell(
                "ic|spade_machine_inst|sp_core_0|sp_check_regions_0|sp_hits_0|sp_covers_3|LessThan0~6|combout",
                0.5,
                "LABCELL_X17_Y16_N48",
            ),
            cell("clk_74a~inputCLKENA0|outclk", 0.3, "CLKCTRL_G4"),
        ];
        assert_eq!(fingerprint(&path(-1.0, 3, cells)), vec!["compare"]);
    }

    #[test]
    fn two_bits_of_the_same_cone_are_one_shape() {
        let a = path(
            -2.653,
            11,
            MATCHER
                .iter()
                .map(|name| cell(name, 0.5, "LABCELL_X17_Y16_N39"))
                .collect(),
        );
        let b = path(
            -2.492,
            11,
            MATCHER
                .iter()
                .map(|name| cell(&name.replace("19", "27"), 0.4, "LABCELL_X18_Y17_N1"))
                .collect(),
        );
        let groups = of(&[a, b]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].paths, vec![1, 2]);
        assert_eq!(groups[0].worst, -2.653);
        assert!((groups[0].mean - -2.5725).abs() < 1e-9);
        assert_eq!(
            groups[0].levels.iter().copied().collect::<Vec<_>>(),
            vec![11]
        );
        assert!(groups[0].ns.get("compare").copied().unwrap_or(0.0) > 0.0);
    }

    #[test]
    fn a_plain_register_and_a_plain_lut_are_still_shapes() {
        let cells = vec![
            cell("core:sp_core_0|sp_state_q", 0.2, "FF_X24_Y23_N14"),
            cell(
                "ic|spade_machine_inst|sp_core_0|_e_123|combout",
                0.4,
                "LABCELL_X1_Y1_N0",
            ),
        ];
        assert_eq!(fingerprint(&path(-0.5, 2, cells)), vec!["state", "mux"]);
    }

    #[test]
    fn a_hierarchy_row_is_not_a_cell() {
        let cells = vec![cell("core:sp_core_0", 0.0, "LABCELL_X1_Y1_N0")];
        assert!(fingerprint(&path(-0.1, 1, cells)).is_empty());
    }
}
