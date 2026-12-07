//! The core's `mcause` values, rendered from the instruction set's own table.
//!
//! `core.spade` wrote ten `let CAUSE_MISALIGNED_FETCH: uint<32> = 0;` and nine more, next to a
//! `Trap::cause` in `isa` that computes the same numbers one variant at a time. The trap file is
//! the same in both places; the table is the one the RTL can read.

use std::fmt::Write as _;

use isa::CAUSES;
use soc::Board;

use crate::views::banner;

/// The field's name in the generated struct: `("misaligned_fetch", 0)` is `misaligned_fetch`.
fn field(name: &str) -> &str {
    name
}

pub fn render<M: Board>() -> String {
    let mut out = String::new();
    banner::<M>(&mut out, "//");
    out.push('\n');

    let _ = writeln!(
        out,
        "// The `mcause` values this machine raises. One field per entry of `isa::CAUSES`, whose"
    );
    let _ = writeln!(
        out,
        "// numbers `Trap::cause` computes — the trap file and the hardware cannot disagree."
    );
    let _ = writeln!(out, "pub struct Causes {{");
    for (name, _) in CAUSES {
        let _ = writeln!(out, "    {}: uint<32>,", field(name));
    }
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(out, "pub fn causes() -> Causes {{");
    let _ = writeln!(out, "    Causes {{");
    for (name, code) in CAUSES {
        let _ = writeln!(out, "        {}: 0x{:08x},", field(name), code);
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_field_per_cause_with_the_table_s_code() {
        let out = render::<soc::machine::Pocket>();
        for (name, code) in CAUSES {
            assert!(
                out.contains(&format!("    {name}: uint<32>,")),
                "no field for {name}:\n{out}"
            );
            assert!(
                out.contains(&format!("        {name}: 0x{code:08x},")),
                "wrong code for {name} ({code:#x}):\n{out}"
            );
        }
        assert_eq!(out.matches(": uint<32>,").count(), CAUSES.len(), "{out}");
    }

    /// The core reads every one of them; a name that is rendered and never read is a name the
    /// core invented for itself.
    #[test]
    fn the_core_reads_the_rendered_names() {
        let core = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../src/core.spade"
        ))
        .expect("the core's Spade");
        for (name, _) in CAUSES {
            assert!(
                core.contains(&format!("codes.{name}")),
                "core.spade never reads `codes.{name}`"
            );
        }
    }
}
