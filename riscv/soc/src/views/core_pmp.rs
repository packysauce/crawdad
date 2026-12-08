//! The PMP decision, as the RTL reads it: one permission-bit table and one set of codes.
//!
//! `pmp_match.spade` wrote the permission select as a three-arm `if` and the decision codes as
//! the bare numbers `0`, `1`, `2`, `3`, `4`. Both are `isa::pmp`'s already — `permission_bit` and
//! `code` are `const fn`s there, evaluated by the compiler and by the const tests in
//! `isa::pmp::const_decision`. This view makes the RTL read the same table, so a code cannot be
//! changed on one side of the boundary and left on the other.
//!
//! What is *not* rendered is the deny chain itself. The chain's shape is the hardware's business —
//! the fitter builds a sixteen-deep select as a carry chain, and reordering it from Rust would
//! be a second opinion about synthesis. What is rendered is the arithmetic each arm performs.

use std::fmt::Write as _;

use isa::pmp::{code, permission_bit, Access, Decision, Denial, Unspecified};
use soc::Board;

use crate::views::banner;

/// The access encodings the core issues: 0 is a load, 1 a store, 2 a fetch.
const ACCESSES: [(&str, Access); 3] = [
    ("load", Access::Read),
    ("store", Access::Write),
    ("fetch", Access::Execute),
];

/// Every code `mcause`'s PMP vocabulary can carry, in the RTL's own order.
fn decisions() -> [(&'static str, Decision); 5] {
    [
        ("allow", Decision::Allow),
        ("no_match", Decision::Deny(Denial::NoMatch)),
        ("partial", Decision::Deny(Denial::PartialMatch)),
        ("permission", Decision::Deny(Denial::Permission)),
        (
            "reserved_rw",
            Decision::Unspecified(Unspecified::ReservedReadWrite),
        ),
    ]
}

/// What this build leaves out — a build input, the way `--release` is, not a second table.
///
/// The machine table declares what a core *can* have; `CRAWDAD_WITHOUT=pmp` says what this build
/// *does* have. The generated `enabled()` is a literal, so a build without the check folds every
/// branch that reads it and the matcher's comparators stop being instantiated at all.
fn left_out(capability: &str) -> bool {
    std::env::var("CRAWDAD_WITHOUT")
        .map(|list| list.split(',').any(|name| name.trim() == capability))
        .unwrap_or(false)
}

pub fn render<M: Board>() -> String {
    let mut out = String::new();
    banner::<M>(&mut out, "//");
    out.push('\n');

    let enabled = !left_out("pmp");
    let _ = writeln!(
        out,
        "/// Does this build check accesses against the PMP? A literal from `CRAWDAD_WITHOUT`, so"
    );
    let _ = writeln!(
        out,
        "/// `if enabled() {{ … }} else {{ true }}` in the core folds to one answer and the tree in"
    );
    let _ = writeln!(out, "/// the other arm is never built.");
    let _ = writeln!(out, "pub fn enabled() -> bool {{ {enabled} }}");
    out.push('\n');

    let _ = writeln!(
        out,
        "// The `mcause` vocabulary of a PMP denial, from `isa::pmp::code`. A code is a number the"
    );
    let _ = writeln!(
        out,
        "// trap frame carries, so it is named here rather than written at each arm."
    );
    let _ = writeln!(out, "pub struct Codes {{");
    for (name, _) in decisions() {
        let _ = writeln!(out, "    {name}: uint<3>,");
    }
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(out, "pub fn codes() -> Codes {{");
    let _ = writeln!(out, "    Codes {{");
    for (name, decision) in decisions() {
        let _ = writeln!(out, "        {name}: {},", code(decision));
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(
        out,
        "/// The `pmpcfg` permission bit an access reads. A table, not `1 << access`: the fourth"
    );
    let _ = writeln!(
        out,
        "/// encoding has no permission bit of its own, and a shift would read the lock bit."
    );
    let _ = writeln!(out, "pub fn permission_bit(access: uint<2>) -> uint<8> {{");
    let _ = writeln!(out, "    match access {{");
    for (name, access) in ACCESSES {
        let _ = writeln!(out, "        {} => {},  // {name}", access as u8, permission_bit(access));
    }
    let _ = writeln!(
        out,
        "        _ => {},  // the reserved encoding reads execute's bit, as the `else` arm did",
        permission_bit(Access::Execute)
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered() -> String {
        render::<soc::machine::Pocket>()
    }

    #[test]
    fn every_code_is_the_table_s_number() {
        let out = rendered();
        for (name, decision) in decisions() {
            assert!(
                out.contains(&format!("        {name}: {},", code(decision))),
                "no code for {name} ({}):\n{out}",
                code(decision)
            );
        }
        assert_eq!(out.matches(": uint<3>,").count(), decisions().len(), "{out}");
    }

    #[test]
    fn the_permission_bits_are_the_table_s() {
        let out = rendered();
        for (_, access) in ACCESSES {
            assert!(
                out.contains(&format!("{} => {},", access as u8, permission_bit(access))),
                "no permission bit for {access:?}:\n{out}"
            );
        }
        assert!(
            out.contains(&format!("_ => {},", permission_bit(Access::Execute))),
            "the reserved encoding must fall through to execute:\n{out}"
        );
    }
}
