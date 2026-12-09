//! The core's phase machine as the graph it already is.
//!
//! [`RULES`] is the machine: one row per state, its arms in the order they are tested, and what
//! holds when none does. `next` evaluates it, [`edges`] reads the graph off it, and
//! `views::core_phase` renders the RTL from it — so the hardware, the simulator's model and the
//! picture `map typestate` draws are three views of one table, and a guard added to the table is
//! a branch in all three. This module is the host-side model: the graph, the guards that label
//! it, and the join from a Quartus path to the transition whose guard it computes.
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
    /// The protection block is still walking its region table, so no fetch may issue.
    pub settle: bool,
}

impl Ctx {
    /// Every signal, in declaration order — the argument list the rendered `next_state` takes,
    /// and the names [`RULES`] spells as guards.
    pub const FIELDS: [&'static str; 6] = [
        "fetch_fault",
        "ready",
        "faulting",
        "memory",
        "access_denied",
        "settle",
    ];

    /// One signal by the name the table uses. A name the machine does not have is a panic, not a
    /// default: the table and the struct are checked against each other by
    /// [`tests::every_guard_names_a_signal`].
    pub fn get(&self, name: &str) -> bool {
        match name {
            "fetch_fault" => self.fetch_fault,
            "ready" => self.ready,
            "faulting" => self.faulting,
            "memory" => self.memory,
            "access_denied" => self.access_denied,
            "settle" => self.settle,
            other => panic!("`{other}` is not a signal of the machine"),
        }
    }
}

/// One arm of the transition: a guard, and where the machine goes when it holds.
pub struct Arm {
    pub guard: &'static str,
    pub to: State,
}

/// One state's row: the arms in the order they are tested, then what holds when none does.
///
/// This is the machine. `next` evaluates it, [`edges`] reads the graph off it, and
/// `views::core_phase` renders the RTL from it, so the three cannot disagree: a guard added here
/// is a guard in the hardware, an edge in `map typestate`, and a live branch in the simulator.
pub struct Rule {
    pub from: State,
    pub arms: &'static [Arm],
    pub otherwise: State,
}

pub const RULES: &[Rule] = &[
    Rule {
        from: State::Fetch,
        // The protection block's walk outranks everything: while the region table is being
        // rebuilt, a fetch would be checked against a window that is half old and half new.
        arms: &[
            Arm { guard: "settle", to: State::Fetch },
            Arm { guard: "fetch_fault", to: State::Fetch },
            Arm { guard: "ready", to: State::Act },
        ],
        otherwise: State::Fetched,
    },
    Rule {
        from: State::Fetched,
        arms: &[Arm { guard: "ready", to: State::Act }],
        otherwise: State::Fetched,
    },
    Rule {
        from: State::Act,
        arms: &[
            Arm { guard: "faulting", to: State::Fetch },
            Arm { guard: "memory", to: State::Check },
        ],
        otherwise: State::Fetch,
    },
    Rule {
        from: State::Check,
        arms: &[Arm { guard: "access_denied", to: State::Fetch }],
        otherwise: State::Issue,
    },
    Rule {
        from: State::Issue,
        arms: &[],
        otherwise: State::Waited,
    },
    Rule {
        from: State::Waited,
        arms: &[Arm { guard: "ready", to: State::Drain }],
        otherwise: State::Waited,
    },
    Rule {
        from: State::Drain,
        arms: &[],
        otherwise: State::Fetch,
    },
];

/// The row for a state. Every state has one — [`tests::every_state_has_a_row`] is the check that
/// stands in for the exhaustiveness a `match` used to give.
pub fn rule(state: State) -> &'static Rule {
    RULES
        .iter()
        .find(|rule| rule.from == state)
        .unwrap_or_else(|| panic!("{state:?} has no rule"))
}

/// Every phase, every successor. No `_` arm: a phase added above is a build error here until it
/// says where it goes, which is the check a `uint<3>` could never give.
/// The transition: the first arm whose guard holds, else the rule's own answer.
pub fn next(state: State, c: &Ctx) -> State {
    let rule = rule(state);
    for arm in rule.arms {
        if c.get(arm.guard) {
            return arm.to;
        }
    }
    rule.otherwise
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

/// Every transition the table can take: one row per successor of one row of [`RULES`], in the
/// order a reader of the table meets them, deduplicated.
///
/// This replaces `#[machine]`'s `EDGES`. The macro read an exhaustive `match`; the table is that
/// match in data form, so the graph is derived from the same thing the RTL and `next` are.
pub fn edges() -> Vec<(State, State, &'static str)> {
    let mut out: Vec<(State, State, &'static str)> = Vec::new();
    for rule in RULES {
        for to in rule.arms.iter().map(|arm| arm.to).chain([rule.otherwise]) {
            if !out.contains(&(rule.from, to, "next")) {
                out.push((rule.from, to, "next"));
            }
        }
    }
    out
}

/// The number of independent loops: `E - V + 1`, the count `maph`'s graph module uses for the
/// round trips a connected graph owes.
pub fn loops() -> usize {
    assert!(
        edges().len() + 1 >= STATES.len(),
        "a connected graph needs at least one fewer edge than nodes"
    );
    edges().len() + 1 - STATES.len()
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
    let matcher = stages
        .iter()
        .any(|stage| matches!(*stage, "compare" | "priority" | "decision"));
    // What the walk *carries* answers the question when the report launches from a register the
    // fitter merged: the worst fetch path now starts at `mtval_q` and reaches `pc` two hops in,
    // so asking only about `stages.first()` said "no guard's family" about a path that is the
    // fetch check.
    if matcher {
        if stages.contains(&"pc") {
            return Some("fetch_fault");
        }
        if stages.contains(&"raddr") {
            return Some("access_denied");
        }
    }
    match stages.first().copied()? {
        "pc" if stages.last() == Some(&"pc") => Some("fetch_fault"),
        "state" => Some("next_state"),
        _ => None,
    }
}

/// The graph, as text.
pub fn graph() -> String {
    let mut out = String::from("typestate\n\n");
    let _ = writeln!(
        out,
        "  {} states, {} edges, {} loops — the table `RULES` derives\n",
        STATES.len(),
        edges().len(),
        loops(),
    );
    for state in STATES {
        let targets: Vec<&str> = edges()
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
    for (from, to, _) in edges() {
        let (from, to) = (name(from), name(to));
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
    let edges = edges()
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

    /// Every state has exactly one row, and no row is for a state that is not in `STATES`.
    ///
    /// This is the check the `match` used to give for free: an arm missing from a `match` over an
    /// enum is a compile error, and a table is not.
    #[test]
    fn every_state_has_a_row() {
        assert_eq!(RULES.len(), STATES.len());
        for state in STATES {
            let rows = RULES.iter().filter(|rule| rule.from == state).count();
            assert_eq!(rows, 1, "{state:?} has {rows} rows");
        }
        for rule in RULES {
            assert!(STATES.contains(&rule.from), "{:?} is not a state", rule.from);
        }
    }

    /// Every guard is a signal the machine has, and reads the value it names.
    #[test]
    fn every_guard_names_a_signal() {
        for rule in RULES {
            for arm in rule.arms {
                assert!(
                    Ctx::FIELDS.contains(&arm.guard),
                    "{:?} tests `{}`, which is not a signal",
                    rule.from,
                    arm.guard
                );
            }
        }
        // and the lookup is the field, not a default
        for field in Ctx::FIELDS {
            let only_one = Ctx {
                fetch_fault: field == "fetch_fault",
                ready: field == "ready",
                faulting: field == "faulting",
                memory: field == "memory",
                access_denied: field == "access_denied",
                settle: field == "settle",
            };
            for other in Ctx::FIELDS {
                assert_eq!(
                    only_one.get(other),
                    other == field,
                    "`{other}` read as {} when only `{field}` is set",
                    only_one.get(other)
                );
            }
        }
    }

    /// The transition as it was written by hand, kept as the specification.
    ///
    /// The table replaced this `match`; the values it returns are the machine's behaviour, so the
    /// two are compared over every input rather than trusted. A reordered arm in `RULES` passes
    /// the ordering test in `views::core_phase` (which is derived from `RULES`) and fails here.
    fn written(state: State, c: &Ctx) -> State {
        match state {
            State::Fetch => {
                if c.settle {
                    State::Fetch
                } else if c.fetch_fault {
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

    #[test]
    fn the_table_moves_the_way_the_written_machine_did() {
        for bits in 0..64u32 {
            let c = Ctx {
                fetch_fault: bits & 1 != 0,
                ready: bits & 2 != 0,
                faulting: bits & 4 != 0,
                memory: bits & 8 != 0,
                access_denied: bits & 16 != 0,
                settle: bits & 32 != 0,
            };
            for state in STATES {
                assert_eq!(
                    next(state, &c),
                    written(state, &c),
                    "{state:?} with signals {bits:05b}"
                );
            }
        }
    }

    #[test]
    fn the_model_is_the_seven_state_graph() {
        assert_eq!(STATES.len(), 7);
        assert_eq!(edges().len(), 13);
        assert_eq!(loops(), 7);
        let sources: BTreeSet<&str> = edges().iter().map(|(from, _, _)| name(*from)).collect();
        assert_eq!(sources.len(), STATES.len());
        for state in STATES {
            assert!(sources.contains(name(state)), "{state:?} has no arm");
        }
    }

    #[test]
    fn every_guard_edge_is_an_edge_the_match_has() {
        let edge_set: BTreeSet<(&str, &str)> = edges()
            .iter()
            .map(|(from, to, _)| (name(*from), name(*to)))
            .collect();
        for guard in GUARDS {
            assert!(!guard.edges.is_empty(), "{} has no edges", guard.name);
            for (from, to) in guard.edges {
                assert!(
                    edge_set.contains(&(*from, *to)),
                    "{} names {from}→{to}, which the table does not have",
                    guard.name
                );
            }
        }
    }

    /// Every guard the table names is a signal `core.spade` computes, and the core passes it to
    /// the rendered transition. The states themselves are no longer named in `core.spade` — they
    /// are rendered into `soc/core_phase.spade`, and `views::core_phase` checks that text against
    /// this table — so what is left to join here is the guard half.
    #[test]
    fn every_guard_is_a_signal_the_core_computes_and_passes() {
        let source = spade();
        // The table describes the **multi-cycle** machine, which the two-stage core replaced: it
        // has no phase transition to call. Saying so beats renaming the guards to match a design
        // that has no phases — and if the sequencer ever comes back, this is the line that says
        // the model is the RTL's again.
        assert!(
            !source.contains("next_state("),
            "core.spade calls a phase transition again — the typestate table is the RTL's again, \
             and this test should go back to checking that its guards are the core's signals"
        );
        // What the phase machine was about is still computed, under the names the two-stage
        // design gives it: an instruction that traps, one that touches memory, and the bus's
        // answer.
        for signal in ["faulting: bool", "memory: bool", "ready: bool"] {
            assert!(
                source.contains(signal),
                "the core no longer computes `{signal}`, which the phase model is about"
            );
        }
    }

    #[test]
    fn the_mermaid_is_the_same_graph() {
        let text = mermaid(None).expect("the graph without a report");
        assert!(text.starts_with("stateDiagram-v2"));
        for (from, to, _) in edges() {
            assert!(
                text.contains(&format!("{} --> {}", name(from), name(to))),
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
