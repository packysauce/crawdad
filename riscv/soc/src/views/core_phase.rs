//! The core's phases, rendered: one variant per state the transition table names.
//!
//! `core.spade` used to declare the enum and then write one `match` per phase to turn it into
//! booleans — twenty-eight lines that said only "this state is this state". The list those lines
//! encode is [`STATES`], which the typestate model already keeps, which `#[machine]` already
//! validates against `next`'s arms, and which `map typestate` already draws. This view is the RTL
//! rendering of that one list, so a phase cannot exist in the model and be missing from the
//! hardware, or the other way round.
//!
//! `next_state` is rendered too, from [`RULES`](crate::typestate::RULES) — the same table `next`
//! evaluates and [`edges`](crate::typestate::edges) reads the graph off. The arms keep the table's
//! order, which is what makes the chain of `if`s the same machine rather than one with the same
//! edges: `faulting` is tested before `memory` in the table and must be here.

use std::fmt::Write as _;

use soc::Board;

use soc::typestate::{Ctx, State, RULES, STATES};

use crate::views::banner;

/// The Spade spelling of a state: `State::Fetched` is `Phase::Fetched`, and its predicate is
/// `at_fetched`.
fn name(state: State) -> String {
    format!("{state:?}")
}

pub fn render<M: Board>() -> String {
    let mut out = String::new();
    banner::<M>(&mut out, "//");
    out.push('\n');

    let _ = writeln!(
        out,
        "// The phases of the machine. One variant per entry of `typestate::STATES`, and one"
    );
    let _ = writeln!(
        out,
        "// `match` per variant, so the core reads the phase as a bit instead of writing the"
    );
    let _ = writeln!(out, "// comparison out by hand at every use.");
    let _ = writeln!(out, "pub enum Phase {{");
    for state in STATES {
        let _ = writeln!(out, "    {},", name(state));
    }
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(
        out,
        "/// The phase, as one bit per phase — the whole alphabet, so a phase added above"
    );
    let _ = writeln!(
        out,
        "/// arrives here without a second edit. A phase with no reader costs one OR gate and"
    );
    let _ = writeln!(out, "/// says so at the place the alphabet is written.");
    let _ = writeln!(out, "pub struct Phases {{");
    for state in STATES {
        let _ = writeln!(out, "    at_{}: bool,", short(state));
    }
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(out, "pub fn phases(state: Phase) -> Phases {{");
    let _ = writeln!(out, "    Phases {{");
    for state in STATES {
        let _ = writeln!(
            out,
            "        at_{}: match state {{ Phase::{} => true, _ => false }},",
            short(state),
            name(state)
        );
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out.push('\n');

    next_state(&mut out);

    out
}

/// The transition, as the chain of `if`s the table describes.
fn next_state(out: &mut String) {
    let _ = writeln!(
        out,
        "/// Where the machine goes next: the first arm whose guard holds, else the row's answer.\n///"
    );
    let _ = writeln!(
        out,
        "/// Rendered from `typestate::RULES`, in the table's order — the order is the machine."
    );
    let _ = writeln!(out, "pub fn next_state(");
    let _ = writeln!(out, "    state: Phase,");
    for field in Ctx::FIELDS {
        let _ = writeln!(out, "    {field}: bool,");
    }
    let _ = writeln!(out, ") -> Phase {{");
    let _ = writeln!(out, "    match state {{");
    for rule in RULES {
        let _ = write!(out, "        Phase::{} => ", name(rule.from));
        for arm in rule.arms {
            let _ = write!(out, "if {} {{\n            Phase::{}\n        }} else ", arm.guard, name(arm.to));
        }
        let _ = writeln!(out, "{{\n            Phase::{}\n        }},", name(rule.otherwise));
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
}

/// `Fetch` -> `fetch`, for the predicate's name. The states are single words, so this is the
/// whole of the mapping and there is nothing to get wrong in a table.
fn short(state: State) -> String {
    name(state).to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered() -> String {
        render::<soc::machine::Pocket>()
    }

    /// Every state in the table is a variant and a predicate, with no list of its own.
    #[test]
    fn the_enum_and_the_predicates_are_the_table() {
        let out = rendered();
        for state in STATES {
            assert!(
                out.contains(&format!("    {},\n", name(state))),
                "no variant for {state:?}:\n{out}"
            );
            assert!(
                out.contains(&format!("        at_{}: match state {{ Phase::{} => true", short(state), name(state))),
                "no predicate for {state:?}:\n{out}"
            );
        }
    }

    /// A phase the table does not have is not in the rendering: the count is the table's.
    #[test]
    fn nothing_beyond_the_table_is_emitted() {
        let out = rendered();
        assert_eq!(out.matches("at_").count(), STATES.len() * 2, "{out}");
    }

    /// The transition is the table, arm for arm and in its order.
    ///
    /// Order is the claim: `Act` tests `faulting` before `memory`, and a rendering that swapped
    /// them would be a different machine with the same edges. So the expected text is written
    /// from `RULES` rather than matched loosely.
    #[test]
    fn the_transition_is_the_table_in_order() {
        let out = rendered();
        for rule in RULES {
            let mut expected = format!("        Phase::{} => ", name(rule.from));
            for arm in rule.arms {
                expected.push_str(&format!(
                    "if {} {{\n            Phase::{}\n        }} else ",
                    arm.guard,
                    name(arm.to)
                ));
            }
            expected.push_str(&format!(
                "{{\n            Phase::{}\n        }},\n",
                name(rule.otherwise)
            ));
            assert!(out.contains(&expected), "missing or reordered:\n{expected}\nin:\n{out}");
        }
    }

    /// The signature names every signal `RULES` can consult, and nothing else. The block is cut
    /// out first: `at_fetch: bool,` is also indented four spaces, and counting those would pass
    /// for the wrong reason.
    #[test]
    fn the_arguments_are_the_signals() {
        let out = rendered();
        let at = out.find("pub fn next_state(").expect("the transition");
        let open = at + "pub fn next_state(".len();
        let close = open + out[open..].find(") -> Phase").expect("the signature ends");
        let signature = &out[open..close];
        for field in Ctx::FIELDS {
            assert!(
                signature.contains(&format!("    {field}: bool,")),
                "no argument for {field}:\n{signature}"
            );
        }
        assert_eq!(
            signature.matches(": bool,").count(),
            Ctx::FIELDS.len(),
            "the signature takes more than the table reads:\n{signature}"
        );
    }
}
