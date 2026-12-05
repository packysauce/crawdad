//! The core's phase machine as the graph it already is.
//!
//! `#[machine]` reads an exhaustive `match` over the state and writes `EDGES`: one row per state an
//! arm can return. `core.spade` has the same seven variants and the same transitions, so the table
//! cannot drift from the hardware — a state added to the enum is a build error in every arm. This
//! module is the host-side model: the graph, the guards that label it, and the join from a Quartus
//! path to the transition whose guard it computes.
//!
//! The shapes arrive from [`crate::shapes`]: a path that starts at `pc` and walks the matcher is
//! the `fetch_fault` cone, and one that starts at `request_addr` is `access_denied`. The attribution
//! is a judgement, so it is written here as a function with a test, not inferred from a cell name.
//!
//! A graph with `V` states and `E` transitions owes `E - V + 1` loop checks — `maph`'s first number.
//! Those are round trips, not timing: the weights are the paths, and the loops only say how many
//! ways the machine can return to where it was.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use soc_macros::machine;

use crate::html::Json;

/// A phase of the machine. The variant *is* the state encoding: `uint<3>` was a number whose
/// ordering meant nothing to the compiler, and a `match` over an enum has to name every
/// transition. The same sentence as `core.spade`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum State {
    Fetch,
    Fetched,
    Act,
    Check,
    Issue,
    Waited,
    Drain,
}

/// The signals the transition reads, as a value the model can be evaluated against.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ctx {
    pub fetch_fault: bool,
    pub ready: bool,
    pub faulting: bool,
    pub memory: bool,
    pub access_denied: bool,
}

/// Every phase, every successor. No `_` arm: a phase added above is a build error here until it
/// says where it goes, which is the check a `uint<3>` could never give.
#[machine]
pub fn next(state: State, c: &Ctx) -> State {
    match state {
        State::Fetch => {
            if c.fetch_fault {
                State::Fetch
            } else if c.ready {
                State::Act
            } else {
                State::Fetched
            }
        }
        State::Fetched => {
            if c.ready {
                State::Act
            } else {
                State::Fetched
            }
        }
        State::Act => {
            if c.faulting {
                State::Fetch
            } else if c.memory {
                State::Check
            } else {
                State::Fetch
            }
        }
        State::Check => {
            if c.access_denied {
                State::Fetch
            } else {
                State::Issue
            }
        }
        State::Issue => State::Waited,
        State::Waited => {
            if c.ready {
                State::Drain
            } else {
                State::Waited
            }
        }
        State::Drain => State::Fetch,
    }
}

/// Every state, in the order `core.spade` declares them. The macro cannot see the enum, so this
/// list is kept honest by [`tests::the_model_is_the_seven_state_graph`].
pub const STATES: [State; 7] = [
    State::Fetch,
    State::Fetched,
    State::Act,
    State::Check,
    State::Issue,
    State::Waited,
    State::Drain,
];

/// One guard, and the arms of the `match` that read it.
///
/// The edge list is the arm's **successor set**, not the true branch alone: the cone that computes
/// `fetch_fault` is live whichever way the branch goes, so the weight belongs on every edge of the
/// arm. `note` is what a person calls the cone, and every name occurs in `core.spade` — a test
/// fails if the guard or the Spade drifts.
pub struct Guard {
    pub name: &'static str,
    pub edges: &'static [(&'static str, &'static str)],
    pub note: &'static str,
}

pub const GUARDS: &[Guard] = &[
    Guard {
        name: "fetch_fault",
        edges: &[("Fetch", "Fetch"), ("Fetch", "Act"), ("Fetch", "Fetched")],
        note: "the fetch-side PMP check",
    },
    Guard {
        name: "access_denied",
        edges: &[("Check", "Fetch"), ("Check", "Issue")],
        note: "the data-side PMP check",
    },
    Guard {
        name: "ready",
        edges: &[
            ("Fetch", "Act"),
            ("Fetch", "Fetched"),
            ("Fetched", "Act"),
            ("Fetched", "Fetched"),
            ("Waited", "Drain"),
            ("Waited", "Waited"),
        ],
        note: "the bus handshake",
    },
    Guard {
        name: "faulting",
        edges: &[("Act", "Fetch"), ("Act", "Check")],
        note: "an instruction fault",
    },
    Guard {
        name: "memory",
        edges: &[("Act", "Fetch"), ("Act", "Check")],
        note: "a load or a store",
    },
];

/// The number of independent loops: `E - V + 1`, the count `maph`'s graph module uses for the
/// round trips a connected graph owes.
pub const fn loops() -> usize {
    assert!(
        EDGES.len() + 1 >= STATES.len(),
        "a connected graph needs at least one fewer edge than nodes"
    );
    EDGES.len() + 1 - STATES.len()
}

/// The name `core.spade` gives a state.
pub fn name(state: State) -> &'static str {
    match state {
        State::Fetch => "Fetch",
        State::Fetched => "Fetched",
        State::Act => "Act",
        State::Check => "Check",
        State::Issue => "Issue",
        State::Waited => "Waited",
        State::Drain => "Drain",
    }
}

/// The guard a shape's cone belongs to, or `None` when the report does not name one.
///
/// The judgement, in one place: a shape that starts at `pc` and walks the matcher is the fetch
/// check; one that starts at `request_addr` is the access check; a shape that reaches back to `pc`
/// after the matcher is the trap/next-PC half of the same `fetch_fault` cone. Everything else is
/// the state decode (`next_state`) or not attributable from the report.
pub fn guard_for(stages: &[&str]) -> Option<&'static str> {
    let source = stages.first().copied()?;
    let matcher = stages
        .iter()
        .any(|stage| matches!(*stage, "compare" | "priority" | "decision"));
    match source {
        "pc" if matcher || stages.last() == Some(&"pc") => Some("fetch_fault"),
        "raddr" if matcher => Some("access_denied"),
        "state" => Some("next_state"),
        _ => None,
    }
}

/// The graph, as text.
pub fn graph() -> String {
    let mut out = String::from("typestate\n\n");
    let _ = writeln!(
        out,
        "  {} states, {} edges, {} loops — the table `EDGES` derives\n",
        STATES.len(),
        EDGES.len(),
        loops(),
    );
    for state in STATES {
        let targets: Vec<&str> = EDGES
            .iter()
            .filter(|(from, _, _)| *from == state)
            .map(|(_, to, _)| name(*to))
            .collect();
        let _ = writeln!(out, "  {:<8} → {}", name(state), targets.join(", "));
    }
    let _ = writeln!(out, "\n  the guards the match reads");
    for guard in GUARDS {
        let edges = guard
            .edges
            .iter()
            .map(|(from, to)| format!("{from}→{to}"))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(out, "  {:<16} {}  — {}", guard.name, edges, guard.note);
    }
    out
}

/// The graph, as Mermaid, with the path weights when a report is given.
pub fn mermaid(directory: Option<&Path>) -> Result<String, String> {
    let weights = match directory {
        Some(directory) => weights(directory)?,
        None => BTreeMap::new(),
    };
    let mut out = String::from("stateDiagram-v2\n");
    for (from, to, _) in EDGES {
        let (from, to) = (name(*from), name(*to));
        let mut labels: Vec<String> = GUARDS
            .iter()
            .filter(|guard| guard.edges.contains(&(from, to)))
            .map(|guard| guard.name.to_string())
            .collect();
        if let Some((_, worst)) = weights.get(&(from, to)) {
            labels.push(format!("{worst:.3} ns"));
        }
        let _ = write!(out, "    {from} --> {to}");
        if !labels.is_empty() {
            let _ = write!(out, ": {}", labels.join(" / "));
        }
        out.push('\n');
    }
    Ok(out)
}

/// The failing paths, attributed to the guard whose cone they compute.
pub fn join(directory: &Path) -> Result<String, String> {
    let graph = crate::graph::read(directory)?;
    let groups = crate::shapes::of_graph(&graph);
    let mut carries: BTreeMap<&'static str, (Vec<usize>, f64)> = BTreeMap::new();
    let mut unmatched = 0usize;
    for group in &groups {
        match guard_for(&group.stages) {
            Some(guard) => {
                let entry = carries
                    .entry(guard)
                    .or_insert_with(|| (Vec::new(), f64::INFINITY));
                entry.0.extend(group.paths.iter().copied());
                entry.1 = entry.1.min(group.worst);
            }
            None => unmatched += group.paths.len(),
        }
    }

    let mut out = self::graph();
    let _ = writeln!(
        out,
        "\n  the failing paths, by the guard whose cone they compute\n"
    );
    let _ = writeln!(
        out,
        "  {:<16} {:>8} {:>9}  edges",
        "guard", "carries", "worst"
    );
    let mut any = false;
    for guard in GUARDS {
        let Some((paths, worst)) = carries.get(guard.name) else {
            continue;
        };
        any = true;
        let edges = guard
            .edges
            .iter()
            .map(|(from, to)| format!("{from}→{to}"))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(
            out,
            "  {:<16} {:>8} {:>9.3}  {}  — {}",
            guard.name,
            paths.len(),
            worst,
            edges,
            guard.note,
        );
    }
    if !any {
        out.push_str("\n  no shape in the report names a guard in the table\n");
    }
    if let Some((paths, _)) = carries.get("next_state") {
        let _ = writeln!(
            out,
            "\n  the state decode (the whole `next_state` match): {} path{}",
            paths.len(),
            plural(paths.len()),
        );
    }
    if unmatched > 0 {
        let _ = writeln!(
            out,
            "\n  {} path{} in no guard's family",
            unmatched,
            plural(unmatched),
        );
    }
    Ok(out)
}

/// The graph as JSON, with the path weights when a report is given.
pub fn json(directory: Option<&Path>) -> Result<String, String> {
    let weights = match directory {
        Some(directory) => weights(directory)?,
        None => BTreeMap::new(),
    };
    let states = STATES
        .iter()
        .map(|state| Json::text(name(*state)))
        .collect();
    let edges = EDGES
        .iter()
        .map(|(from, to, _)| {
            let (from, to) = (name(*from), name(*to));
            let guards: Vec<&str> = GUARDS
                .iter()
                .filter(|guard| guard.edges.contains(&(from, to)))
                .map(|guard| guard.name)
                .collect();
            let (carries, worst) = weights.get(&(from, to)).copied().unwrap_or((0, 0.0));
            Json::Object(vec![
                ("from", Json::text(from)),
                ("to", Json::text(to)),
                (
                    "guards",
                    Json::Array(guards.iter().map(|guard| Json::text(*guard)).collect()),
                ),
                ("carries", Json::Number(carries as u64)),
                (
                    "worst",
                    if carries == 0 {
                        Json::Null
                    } else {
                        Json::Float(worst)
                    },
                ),
            ])
        })
        .collect();
    Ok(Json::Object(vec![
        ("states", Json::Array(states)),
        ("edges", Json::Array(edges)),
        ("loops", Json::Number(loops() as u64)),
    ])
    .render())
}

/// The map, choosing the backend.
pub fn map(directory: Option<&Path>, mermaid: bool, json: bool) -> Result<String, String> {
    if json {
        return self::json(directory);
    }
    if mermaid {
        return self::mermaid(directory);
    }
    match directory {
        Some(directory) => join(directory),
        None => Ok(graph()),
    }
}

fn weights(
    directory: &Path,
) -> Result<BTreeMap<(&'static str, &'static str), (usize, f64)>, String> {
    let graph = crate::graph::read(directory)?;
    let groups = crate::shapes::of_graph(&graph);
    let mut edges: BTreeMap<(&'static str, &'static str), (usize, f64)> = BTreeMap::new();
    for group in &groups {
        let Some(guard) = guard_for(&group.stages) else {
            continue;
        };
        let Some(spec) = GUARDS.iter().find(|spec| spec.name == guard) else {
            continue;
        };
        for (from, to) in spec.edges {
            let entry = edges.entry((*from, *to)).or_insert((0, f64::INFINITY));
            entry.0 += group.paths.len();
            entry.1 = entry.1.min(group.worst);
        }
    }
    Ok(edges)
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
    use std::collections::BTreeSet;

    fn spade() -> String {
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../src/core.spade"))
            .expect("the core's Spade")
    }

    #[test]
    fn the_model_is_the_seven_state_graph() {
        assert_eq!(STATES.len(), 7);
        assert_eq!(EDGES.len(), 13);
        assert_eq!(loops(), 7);
        let sources: BTreeSet<&str> = EDGES.iter().map(|(from, _, _)| name(*from)).collect();
        assert_eq!(sources.len(), STATES.len());
        for state in STATES {
            assert!(sources.contains(name(state)), "{state:?} has no arm");
        }
    }

    #[test]
    fn every_guard_edge_is_an_edge_the_match_has() {
        let edges: BTreeSet<(&str, &str)> = EDGES
            .iter()
            .map(|(from, to, _)| (name(*from), name(*to)))
            .collect();
        for guard in GUARDS {
            assert!(!guard.edges.is_empty(), "{} has no edges", guard.name);
            for (from, to) in guard.edges {
                assert!(
                    edges.contains(&(*from, *to)),
                    "{} names {from}→{to}, which EDGES does not have",
                    guard.name
                );
            }
        }
    }

    #[test]
    fn every_guard_and_state_still_occurs_in_the_spade() {
        let source = spade();
        for guard in GUARDS {
            assert!(
                source.contains(guard.name),
                "{} is not in core.spade",
                guard.name
            );
        }
        for state in STATES {
            assert!(
                source.contains(&format!("Phase::{state:?}")),
                "{state:?} is not a Phase in core.spade"
            );
        }
    }

    #[test]
    fn the_mermaid_is_the_same_graph() {
        let text = mermaid(None).expect("the graph without a report");
        assert!(text.starts_with("stateDiagram-v2"));
        for (from, to, _) in EDGES {
            assert!(
                text.contains(&format!("{} --> {}", name(*from), name(*to))),
                "{from:?}→{to:?} is missing"
            );
        }
    }

    #[test]
    fn the_model_moves_the_way_the_match_says() {
        let mut ctx = Ctx::default();
        assert_eq!(next(State::Fetch, &ctx), State::Fetched);
        ctx.ready = true;
        assert_eq!(next(State::Fetch, &ctx), State::Act);
        ctx.fetch_fault = true;
        assert_eq!(next(State::Fetch, &ctx), State::Fetch);
        ctx.access_denied = true;
        assert_eq!(next(State::Check, &ctx), State::Fetch);
    }

    #[test]
    fn the_matcher_shapes_name_the_guard() {
        assert_eq!(
            guard_for(&["pc", "compare", "priority", "decision", "pmp"]),
            Some("fetch_fault")
        );
        assert_eq!(
            guard_for(&["pc", "compare", "priority", "decision", "mux", "pc"]),
            Some("fetch_fault")
        );
        assert_eq!(
            guard_for(&["raddr", "add", "compare", "decision", "pmp"]),
            Some("access_denied")
        );
        assert_eq!(guard_for(&["state", "mux", "state"]), Some("next_state"));
        assert_eq!(guard_for(&["mtvec", "pc"]), None);
    }
}
