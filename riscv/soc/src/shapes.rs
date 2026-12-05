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

use crate::graph::{self, Graph, Walk};
use crate::html::Json;
use crate::paths::Critical;

/// The cell vocabulary moved to the graph, where the nodes are made; these are re-exported so a
/// reader of the maps has one spelling.
pub use crate::graph::{short, stage};

/// The stages a path walks, in order, with consecutive repeats collapsed.
pub type Stages = Vec<&'static str>;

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

/// The fingerprint of one path, by building its one-walk graph.
pub fn fingerprint(path: &Critical) -> Stages {
    let graph = Graph::of(std::slice::from_ref(path));
    graph
        .walks
        .first()
        .map(|walk| stages_of(&graph, walk))
        .unwrap_or_default()
}

/// The stages of one walk: the node kinds, in order, with runs collapsed. This is the traversal
/// the shapes are grouped by.
fn stages_of(graph: &Graph, walk: &Walk) -> Stages {
    let mut stages = Stages::new();
    for &node in &walk.nodes {
        let stage = graph.nodes[node].stage;
        if stages.last() != Some(&stage) {
            stages.push(stage);
        }
    }
    stages
}

/// Group every path by its fingerprint, worst slack first.
pub fn of(paths: &[Critical]) -> Vec<Group> {
    of_graph(&Graph::of(paths))
}

/// Group a graph's walks by the stages they traverse.
pub fn of_graph(graph: &Graph) -> Vec<Group> {
    let mut groups: BTreeMap<Stages, Group> = BTreeMap::new();
    let mut sums: BTreeMap<Stages, f64> = BTreeMap::new();
    for (index, walk) in graph.walks.iter().enumerate() {
        let stages = stages_of(graph, walk);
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
        if walk.slack < group.worst {
            group.worst = walk.slack;
            group.example = format!("{} → {}", walk.from, walk.to);
            group.routing = walk.routing;
            group.logic = walk.logic;
            group.span = walk.span;
        }
        group.levels.insert(walk.levels);
        for (stage, ns) in &walk.stages_ns {
            *group.ns.entry(*stage).or_default() += *ns;
        }
        *sums.entry(stages).or_default() += walk.slack;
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

/// Read the report as a graph, group its walks, and render them.
pub fn map(directory: &Path, json: bool) -> Result<String, String> {
    let graph = graph::read(directory)?;
    let groups = of_graph(&graph);
    Ok(if json {
        self::json(&groups)
    } else {
        draw(&groups, graph.walks.len())
    })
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
    use crate::paths::Element;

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
