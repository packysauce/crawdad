//! The core's phases, rendered: one variant per state the transition table names.
//!
//! `core.spade` used to declare the enum and then write one `match` per phase to turn it into
//! booleans — twenty-eight lines that said only "this state is this state". The list those lines
//! encode is [`STATES`], which the typestate model already keeps, which `#[machine]` already
//! validates against `next`'s arms, and which `map typestate` already draws. This view is the RTL
//! rendering of that one list, so a phase cannot exist in the model and be missing from the
//! hardware, or the other way round.
//!
//! What is *not* rendered is `next_state`. `#[machine]` derives `EDGES` from the arms of `next`,
//! and an edge set is unordered by construction — the guard priority that makes a chain of
//! `if`s correct is not in it. The transition stays hand-written until the table keeps the order;
//! emitting a reordered machine from an unordered table would be a different machine that
//! happens to have the same edges.

use std::fmt::Write as _;

use soc::Board;

use soc::typestate::{State, STATES};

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

    out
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
}
