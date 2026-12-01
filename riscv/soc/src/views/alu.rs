//! The ALU, rendered for the hardware.
//!
//! `isa::alu` is the reference: the simulator executes through it, so it is the meaning of the
//! ten operators. This view turns the same ten into Spade — and into the vectors that prove the
//! two implementations agree, operator by operator and corner by corner.
//!
//! Nothing here is signed. A RISC-V immediate is a pattern, an adder adds patterns, and the two
//! operators that care about sign (`slt`, `sra`) get it by flipping the sign bit and by filling
//! with ones, which is what the compiler would have to synthesise anyway.

use std::fmt::Write as _;

use isa::{Alu, Op, RV32IM};
use soc::Layout;

use crate::emit::Spade;

/// The `Alu` members, in the order the table first mentions them. That order is the wire value
/// the vectors encode, so it has to come from the table and not from a list kept by hand.
pub fn members() -> Vec<Alu> {
    let mut out: Vec<Alu> = Vec::new();
    for class in RV32IM {
        for row in class.rows {
            if let Op::Alu(k) = row.op {
                if !out.contains(&k) {
                    out.push(k);
                }
            }
        }
    }
    out
}

/// How one operator is built out of unsigned pieces. `w` is the machine's word, spelled the way
/// Spade spells it.
fn expr(k: Alu, w: &str) -> String {
    match k {
        Alu::Add => format!("a +. b"),
        Alu::Sub => format!("a -. b"),
        Alu::Sll => format!("{{\n            let y: {w} = trunc(a << s);\n            y\n        }}"),
        // Signed less-than: flipping the sign bit makes the unsigned compare agree with the
        // signed one, which is the cheapest correct form.
        Alu::Slt => "if (a ^ 0x8000_0000) < (b ^ 0x8000_0000) { 1 } else { 0 }".to_string(),
        Alu::Sltu => "if a < b { 1 } else { 0 }".to_string(),
        Alu::Xor => "a ^ b".to_string(),
        Alu::Srl => format!("{{\n            let y: {w} = trunc(a >> s);\n            y\n        }}"),
        // Arithmetic shift: copy the sign down. `0xFFFF_FFFF - (0xFFFF_FFFF >> s)` is the mask of
        // the top `s` bits without a shift by thirty-two anywhere.
        Alu::Sra => format!(
            "{{\n            let fill: {w} = trunc(0xFFFF_FFFF >> s);\n            \
             let down: {w} = trunc(a >> s);\n            let mask: {w} = 0xFFFF_FFFF -. fill;\n            \
             if ((a >> 31) & 1) == 1 {{ down | mask }} else {{ down }}\n        }}"
        ),
        Alu::Or => "a | b".to_string(),
        Alu::And => "a & b".to_string(),
        // The word forms belong to `RV64IM`; the machine's ALU is rendered at its own width, and
        // a thirty-two-bit body cannot be a sixty-four-bit one.
        Alu::Addw | Alu::Subw | Alu::Sllw | Alu::Srlw | Alu::Sraw => {
            panic!("{} is an RV64 form and this view renders RV32IM", k.name())
        }
    }
}

/// The ALU, as Spade.
pub fn spade<M: Layout>() -> String {
    let mut s = Spade::new(
        "riscv/isa/src/lib.rs",
        &["The ten register-register operators. `isa::alu` is the meaning; tb_alu checks this."],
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
    s.comment(&[
        "The amount is the low five bits of the operand, kept at full width so the shift",
        "stays inside the word.",
    ]);
    s.line(format!("let s: {w} = b & 0x1F;"));
    s.open("match op");
    for k in members() {
        s.arm(format_args!("AluOp::{}", variant(k.name())), &expr(k, &w));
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
            want.push(format!("32'h{:08x}", isa::alu(*k, x, y)));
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
