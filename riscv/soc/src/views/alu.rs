//! The ALU, rendered for the hardware — by printing the ALU.
//!
//! There is no Spade string per operator here, and that is the point. `isa::alu` is written once
//! over `isa::word::Word`; the simulator runs it on `Val` at any width, and this view runs the
//! same function on `Sym`, builds the graph, and prints it. A wrong arm cannot exist because
//! there are no arms.
//!
//! What the printer can still get wrong is syntax, so `views::parse` checks the file against the
//! Spade grammar the bitstream is built with; and what it can get wrong is *meaning*, so
//! `riscv/verify/run_alu.sh` diffs the printed file against `ALU_SPEC` and `run_equiv.sh` miters
//! it against the netlist it replaced.

use std::fmt::Write as _;

use isa::word::{Arena, Sym};
use isa::{Alu, Op, RV32IM, VariantArray as _};
use soc::Machine;

use crate::emit::Spade;
use crate::expr as spade_expr;

/// The `Alu` members this width actually uses, in the order `isa::Alu` declares them.
///
/// Declaration order is the wire value: `Alu` is generated from the family table, so the order is
/// written once beside the operators and never moves when the instruction table is re-sorted. The
/// table says only *which* ones a thirty-two-bit machine needs — the wide variants are for the
/// sixty-four-bit reading of the same ALU.
pub fn members() -> Vec<Alu> {
    let used: Vec<Alu> = RV32IM
        .iter()
        .flat_map(|class| class.rows.iter())
        .filter_map(|row| match row.op {
            Op::Alu(k) => Some(k),
            _ => None,
        })
        .collect();
    Alu::VARIANTS.iter().copied().filter(|k| used.contains(k)).collect()
}

/// The ALU, as Spade.
pub fn spade<M: Machine>() -> String {
    let mut s = Spade::new(
        "riscv/isa/src/lib.rs",
        &[
            "The register-register operators, printed from `isa::alu` itself.",
            "",
            "The function is written once, over `isa::word::Word`. The simulator runs it on `Val`;",
            "this file is the same function built on `Sym`, where each operator appends a node, so",
            "the ALU is not a second opinion about the hardware — it is the hardware's source, with",
            "the names kept. A per-operator Spade string cannot drift because there are none.",
            "",
            "Nothing is signed. An adder adds bit patterns, and the two operators that care about",
            "sign get it by flipping the sign bit (`slt`) and by filling with ones (`sra`), which is",
            "what the compiler would have to synthesise anyway.",
        ],
    );
    s.open("pub enum AluOp");
    for k in members() {
        s.line(format!("{}, // {}", variant(k.name()), k.name()));
    }
    s.close("");
    s.blank();
    s.line("#[no_mangle]");
    let w = crate::views::word::<M>();
    s.open(format!("pub fn alu(op: AluOp, a: {w}, b: {w}) -> {w}"));
    let arena = Arena::default();
    let a = Sym::<M::Shape>::new(&arena, arena.var("a"));
    let b = Sym::<M::Shape>::new(&arena, arena.var("b"));
    s.open("match op");
    for k in members() {
        let root = isa::alu(k, a, b);
        s.arm(
            format_args!("AluOp::{}", variant(k.name())),
            &spade_expr::body(&arena, root.id(), &w),
        );
    }
    s.close("");
    s.close("");
    s.finish()
}

/// `add` -> `Add`.
fn variant(name: &str) -> String {
    let mut s = String::new();
    let mut up = true;
    for ch in name.chars() {
        if up {
            s.extend(ch.to_uppercase());
            up = false;
        } else {
            s.push(ch);
        }
    }
    s
}

/// Operand pairs. Every one of these is a corner for somebody: a shift past thirty-one, an
/// overflow into the sign bit, an operand that is only the sign bit, and two patterns with
/// nothing in common so a mask that drops bits shows up.
pub const PAIRS: [(u32, u32); 8] = [
    (0, 0),
    (7, 33),
    (1, 31),
    (0xffff_ffff, 1),
    (0x8000_0000, 0xffff_ffff),
    (0x7fff_ffff, 0xffff_ffff),
    (0x8000_0000, 0x8000_0000),
    (0xdead_beef, 0x0f0f_0f0f),
];

/// The vectors: every operator against every pair, with the answer the ISA crate gives.
pub fn vectors() -> String {
    let ops = members();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/isa/src/lib.rs by the `machine` crate — do not edit."
    );
    let _ = writeln!(out, "//");
    let _ = writeln!(
        out,
        "// Every operator against every operand pair. The answers come from `isa::alu`, which is"
    );
    let _ = writeln!(out, "// also what the simulator executes, so this is a differential test.");
    out.push('\n');
    let _ = writeln!(out, "localparam ALU_OPS = {};", ops.len());
    // The specification's cases, then the corner pairs for every operator.
    let cases = isa::ALU_SPEC.len() + ops.len() * PAIRS.len();
    let _ = writeln!(out, "localparam ALU_CASES = {cases};");
    out.push('\n');

    // The enum's own width, so the bench never has to part-select an array element.
    let width = (ops.len() as f32).log2().ceil().max(1.0) as usize;
    let mut which = Vec::new();
    let mut a = Vec::new();
    let mut b = Vec::new();
    let mut want = Vec::new();
    // The specification first: answers from the manual, so the rendered ALU is compared against
    // something other than the function that rendered it.
    for &(k, x, y, w) in isa::ALU_SPEC {
        let i = ops.iter().position(|o| *o == k).expect("spec op in table");
        which.push(format!("{width}'d{i}"));
        a.push(format!("32'h{x:08x}"));
        b.push(format!("32'h{y:08x}"));
        want.push(format!("32'h{w:08x}"));
    }
    // Then the breadth: every operator against every corner pair, where the answer is the
    // function's — which the specification above keeps honest.
    for (i, k) in ops.iter().enumerate() {
        for (x, y) in PAIRS {
            which.push(format!("{width}'d{i}"));
            a.push(format!("32'h{x:08x}"));
            b.push(format!("32'h{y:08x}"));
            want.push(format!("32'h{:08x}", isa::alu32(*k, x, y)));
        }
    }
    let _ = writeln!(out, "localparam [{width}-1:0] ALU_OP [0:ALU_CASES-1] = '{{");
    let _ = writeln!(out, "    {}", which.join(", "));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [31:0] ALU_A [0:ALU_CASES-1] = '{{");
    let _ = writeln!(out, "    {}", a.join(", "));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [31:0] ALU_B [0:ALU_CASES-1] = '{{");
    let _ = writeln!(out, "    {}", b.join(", "));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [31:0] ALU_WANT [0:ALU_CASES-1] = '{{");
    let _ = writeln!(out, "    {}", want.join(", "));
    let _ = writeln!(out, "}};");
    out.push('\n');

    // The names, so a failure says `sra` instead of 7.
    let _ = writeln!(
        out,
        "// A trace that names the operator is worth the eight bytes. Taken from the table, so it"
    );
    let _ = writeln!(out, "// cannot name an operator that is not there.");
    let _ = writeln!(
        out,
        "function automatic [8*10-1:0] alu_name(input [{width}-1:0] which);"
    );
    let _ = writeln!(out, "    case (which)");
    for (i, k) in ops.iter().enumerate() {
        let mut padded = k.name().to_string();
        while padded.len() < 10 {
            padded.push(' ');
        }
        let _ = writeln!(out, "        {i}: alu_name = \"{padded}\";");
    }
    let _ = writeln!(out, "        default: alu_name = \"?         \";");
    let _ = writeln!(out, "    endcase");
    let _ = writeln!(out, "endfunction");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every operator the table knows is implemented, and no other. `expr` is a `match`, so this
    /// is the compiler's job; what it cannot see is an operator the table has and `members` drops.
    #[test]
    fn the_operators_come_from_the_table() {
        let ops = members();
        assert_eq!(ops.len(), 10, "ten register-register operators in RV32IM");
        assert_eq!(ops[0], Alu::Add);
        assert!(ops.contains(&Alu::And));
    }
}
