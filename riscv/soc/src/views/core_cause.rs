//! The core's `mcause` values, rendered from the instruction set's own table.
//!
//! `core.spade` wrote ten `let CAUSE_MISALIGNED_FETCH: uint<32> = 0;` and nine more, next to a
//! `Trap::cause` in `isa` that computes the same numbers one variant at a time. The trap file is
//! the same in both places; the table is the one the RTL can read.

use std::fmt::Write as _;

use isa::{CAUSES, INTERRUPTS};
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
    out.push('\n');

    // The bits `mip` and `mie` share. A bit *is* the cause code — that is the ISA's arrangement,
    // not ours — so a device raising an interrupt and a handler reading one are looking at the
    // same number from two directions.
    let _ = writeln!(
        out,
        "// The `mip`/`mie` bit each interrupt's device drives. The bit is the cause code, which"
    );
    let _ = writeln!(
        out,
        "// is why the bus can hand the core a mask instead of a wire per interrupt."
    );
    let _ = writeln!(out, "pub struct IrqBits {{");
    for (name, interrupt) in INTERRUPTS {
        let _ = writeln!(out, "    // {}", interrupt.name());
        let _ = writeln!(out, "    {}: uint<32>,", field(name));
    }
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(out, "pub fn irq_bits() -> IrqBits {{");
    let _ = writeln!(out, "    IrqBits {{");
    for (name, interrupt) in INTERRUPTS {
        let _ = writeln!(out, "        {}: 0x{:08x},", field(name), interrupt.bit());
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out.push('\n');

    // Which interrupt is taken when more than one is armed: the list's order, highest priority
    // first, which is the specification's ranking and so the arbitration rule. The last row is an
    // unconditional `else` — `mip` is masked to exactly these bits, so something is always the
    // answer — which makes the function total without a branch that cannot be reached.
    let _ = writeln!(
        out,
        "// The interrupt taken when more than one is armed: the specification's priority order,"
    );
    let _ = writeln!(
        out,
        "// highest first. The last rung is unconditional because `mip` is masked to exactly these"
    );
    let _ = writeln!(out, "// bits, so something here is always the answer.");
    let _ = writeln!(out, "pub fn interrupt_cause(armed: uint<32>) -> uint<32> {{");
    let _ = writeln!(out, "    let bits = irq_bits();");
    let last = INTERRUPTS.len() - 1;
    for (at, (name, interrupt)) in INTERRUPTS.iter().enumerate() {
        let rung = match at {
            0 if last == 0 => format!("    let taken: uint<32> = 0x{:08x}", interrupt.cause()),
            0 => format!(
                "    let taken: uint<32> = if (armed & bits.{}) != 0 {{ 0x{:08x} }}",
                field(name),
                interrupt.cause()
            ),
            at if at == last => format!("        else {{ 0x{:08x} }}", interrupt.cause()),
            _ => format!(
                "        else if (armed & bits.{}) != 0 {{ 0x{:08x} }}",
                field(name),
                interrupt.cause()
            ),
        };
        let _ = writeln!(out, "{rung}{}", if at == last { ";" } else { "" });
    }
    let _ = writeln!(out, "    taken");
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
        // Only the `Causes` struct: `IrqBits` declares `uint<32>` fields too.
        let causes = &out[out.find("pub struct Causes {").unwrap()..out.find("pub fn causes()").unwrap()];
        assert_eq!(causes.matches(": uint<32>,").count(), CAUSES.len(), "{out}");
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
        // An *exception* is named by the core, which is where the decoder decides what went wrong;
        // an *interrupt* is not, because which one was taken is the generated arbitration's answer.
        // So the two halves are read by different files, and each has to read its own half.
        let interrupts = render::<soc::machine::Pocket>();
        for (name, code) in CAUSES {
            let interrupt = code & (1 << 31) != 0;
            let (where_, text) = if interrupt {
                ("interrupt_cause", interrupts.as_str())
            } else {
                ("core.spade", core.as_str())
            };
            let needle = if interrupt {
                format!("0x{code:08x}")
            } else {
                format!("codes.{name}")
            };
            assert!(text.contains(&needle), "{where_} never uses {name} ({needle})");
        }
        // The core's local for this is `irqs`, from `irq_bits()`; the interrupt a pending bit means
        // is the generated arbitration's answer, so only the mask is the core's business.
        for (name, _) in INTERRUPTS {
            assert!(
                core.contains(&format!("irqs.{name}")),
                "core.spade never reads `irqs.{name}`"
            );
        }
    }

    /// One bit per interrupt, and the bit is the cause code — the property the bus relies on when it
    /// ORs a device's line into a mask rather than handing over a wire per interrupt.
    #[test]
    fn a_bit_is_its_cause_code() {
        let out = render::<soc::machine::Pocket>();
        for (name, interrupt) in INTERRUPTS {
            assert!(
                out.contains(&format!("        {name}: 0x{:08x},", interrupt.bit())),
                "no bit for {name}:\n{out}"
            );
            assert_eq!(interrupt.bit(), 1 << interrupt.code().num());
        }
        // And the arbitration order is the list's, highest first.
        let first = INTERRUPTS[0].0;
        assert!(out.contains(&format!("if (armed & bits.{first}) != 0")));
    }
}
