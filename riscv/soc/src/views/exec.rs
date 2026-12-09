//! One instruction, executed — the arithmetic half of a datapath, and the program that proves it.
//!
//! `exec` is a pure function of (word, pc, the two operands it reads): decode the tag, take the
//! immediate, run the ALU, and say which register to write and where to go next. Memory, traps
//! and the register file are somebody else's cycle.
//!
//! The vectors are not written by hand either: the program is a list of `Instr` values, the
//! expected register file comes from running that program in `riscv/isa`, and the bench compares
//! the generated core against the simulator instruction for instruction.

use std::fmt::Write as _;

use isa::{Alu, AluImm, AluOp, Instr, Lui, Op, RV32IM, Simm, UImm, Upper, Xreg};
use soc::Machine;

use super::isa::variant;
use crate::emit::Spade;

/// What one instruction does to the machine.
fn effect(op: Op) -> String {
    let retire = "Exec { next: next, write: false, rd: 0, value: 0 }";
    // The operator's Spade name is generated from the same `variant` the ALU used, so the two
    // enums cannot drift apart.
    let call = |k: Alu, operand: &str| format!("alu(AluOp::{}, rs1, {operand})", variant(k.name()));
    match op {
        Op::Upper(Upper::Lui) => "Exec { next: next, write: true, rd: rd, value: imm }".to_string(),
        Op::Upper(Upper::Auipc) => {
            "Exec { next: next, write: true, rd: rd, value: pc +. imm }".to_string()
        }
        Op::AluImm(k) => {
            let k = match k {
                AluImm::Add => Alu::Add,
                AluImm::Slt => Alu::Slt,
                AluImm::Sltu => Alu::Sltu,
                AluImm::Xor => Alu::Xor,
                AluImm::Or => Alu::Or,
                AluImm::And => Alu::And,
                // The word forms are `RV64IM`'s, and the machine this view renders is RV32's.
                // Saying so is better than rendering a thirty-two-bit ALU as if it were one.
                AluImm::Addw => not_this_machine("addiw"),
            };
            format!(
                "Exec {{ next: next, write: true, rd: rd, value: {} }}",
                call(k, "imm")
            )
        }
        Op::Shift(k) => {
            let k = match k {
                isa::Shift::Sll => Alu::Sll,
                isa::Shift::Srl => Alu::Srl,
                isa::Shift::Sra => Alu::Sra,
                isa::Shift::Sllw => not_this_machine("slliw"),
                isa::Shift::Srlw => not_this_machine("srliw"),
                isa::Shift::Sraw => not_this_machine("sraiw"),
            };
            format!(
                "Exec {{ next: next, write: true, rd: rd, value: {} }}",
                call(k, "imm")
            )
        }
        Op::Alu(k) => format!(
            "Exec {{ next: next, write: true, rd: rd, value: {} }}",
            call(k, "rs2")
        ),
        _ => retire.to_string(),
    }
}

/// The unit, as Spade.
pub fn spade<M: Machine>() -> String {
    let mut s = Spade::new(
        "riscv/isa/src/lib.rs",
        &[
            "One instruction, executed: the tag from the decode, the immediate from the format, the",
            "answer from the ALU. Memory, traps and the register file are not here.",
        ],
    );
    for use_line in [
        "use super::alu::alu;",
        "use super::alu::AluOp;",
        "use super::decode::decode;",
        "use super::decode::immediate;",
        "use super::decode::Op;",
    ] {
        s.line(use_line);
    }
    s.blank();
    s.line("// Where it goes, whether it writes, and what.");
    s.open("struct Exec");
    let w = crate::views::word::<M>();
    for field in [
        format!("next: {w},"),
        "write: bool,".to_string(),
        "rd: uint<5>,".to_string(),
        format!("value: {w},"),
    ] {
        s.line(field);
    }
    s.close("");
    s.blank();
    // Two entry points, one body. `exec` takes the word, so a bench can test the decode and the
    // execution together; `run` takes what the decode *produced*, so a pipeline can decode in one
    // cycle and execute in the next without the decode's fanout sitting in front of the ALU.
    s.line("#[no_mangle]");
    s.open(format!(
        "pub fn run(op: Op, imm: {w}, rd: uint<5>, pc: {w}, rs1: {w}, rs2: {w}) -> Exec"
    ));
    s.line(format!("let next: {w} = pc +. 4;"));
    s.open("match op");
    for class in RV32IM {
        for row in class.rows {
            s.arm(
                format_args!("Op::{}", variant(row.op.name())),
                &effect(row.op),
            );
        }
    }
    // The illegal word, which the trap unit will claim. Until then it retires.
    s.arm(
        "Op::Illegal",
        "Exec { next: next, write: false, rd: 0, value: 0 }",
    );
    s.close("");
    s.close("");
    s.blank();
    s.line("#[no_mangle]");
    s.open(format!("pub fn exec(word: {w}, pc: {w}, rs1: {w}, rs2: {w}) -> Exec"));
    s.line(format!(
        "run(decode(word), immediate(word), trunc(word >> 7), pc, rs1, rs2)"
    ));
    s.close("");
    s.finish()
}

/// A row of a table this view does not render. The emitters render the machine the table in
/// `machine.rs` describes; a row from a wider ISA reaching here means the view was pointed at the
/// wrong table, and a panic names it.
fn not_this_machine(name: &str) -> Alu {
    panic!("{name} is an RV64 form and this view renders RV32IM")
}

/// The program the bench runs. Every one of these is an instruction `exec` implements; the
/// generator asserts that rather than trusting it.
pub fn program() -> [Instr; 12] {
    let addi = |rd, imm| Instr::Addi(AluOp { k: Alu::Add, rd: Xreg::new(rd), a: Xreg::ZERO, b: Simm(imm) });
    let alu = |k: Alu, rd, rs1, rs2| {
        Instr::of(Op::Alu(k), Xreg::new(rd), Xreg::new(rs1), Xreg::new(rs2), 0)
    };
    [
        addi(1, 5),
        addi(2, 7),
        Instr::Lui(Lui { rd: Xreg::new(3), imm: UImm(0x1234_5000) }),
        alu(Alu::Add, 4, 1, 2),
        alu(Alu::Sub, 5, 4, 1),
        alu(Alu::And, 6, 4, 5),
        alu(Alu::Or, 7, 5, 2),
        alu(Alu::Xor, 8, 6, 7),
        alu(Alu::Slt, 9, 2, 1),
        alu(Alu::Sltu, 10, 1, 2),
        Instr::Slli(AluOp { k: Alu::Sll, rd: Xreg::new(11), a: Xreg::new(1), b: isa::Shamt(4) }),
        Instr::Srai(AluOp { k: Alu::Sra, rd: Xreg::new(12), a: Xreg::new(11), b: isa::Shamt(2) }),
    ]
}

/// The output struct's fields in declaration order, which is the order Spade packs them.
const FIELDS: [(&str, u32); 4] = [("NEXT", 32), ("WRITE", 1), ("RD", 5), ("VALUE", 32)];

/// The program, with the register file the simulator ends up with.
pub fn vectors() -> String {
    let program = program();
    let words: Vec<u32> = program.iter().map(|i| i.encode()).collect();
    let regs = simulate(&words).regs;

    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/isa/src/lib.rs by the `machine` crate — do not edit."
    );
    let _ = writeln!(out, "//");
    let _ = writeln!(
        out,
        "// A program, and the register file `riscv/isa` ends with after running it. The bench runs"
    );
    let _ = writeln!(
        out,
        "// the same words through the generated core and compares every register."
    );
    out.push('\n');
    let _ = writeln!(out, "localparam EXEC_WORDS = {};", words.len());
    let _ = writeln!(out, "localparam [31:0] EXEC_PROGRAM [0:EXEC_WORDS-1] = '{{");
    let _ = writeln!(
        out,
        "    {}",
        words
            .iter()
            .map(|w| format!("32'h{w:08x}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(out, "}};");
    out.push('\n');
    // The output port is one packed struct, so the bench needs its field offsets — the same
    // reason `device_io.vh` exists. Emitted from the declaration above, not sliced by hand.
    let mut top = 0;
    for (name, width) in FIELDS.iter().rev() {
        let msb = top + width - 1;
        let _ = writeln!(
            out,
            "localparam EXEC_{name}_MSB = {msb};\nlocalparam EXEC_{name}_LSB = {top};"
        );
        top += width;
    }
    let _ = writeln!(out, "localparam EXEC_WIDTH = {top};");
    out.push('\n');

    let _ = writeln!(out, "localparam [31:0] EXEC_WANT [0:31] = '{{");
    let _ = writeln!(
        out,
        "    {}",
        regs.iter()
            .map(|r| format!("32'h{r:08x}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(out, "}};");
    out
}

/// Run the words in the ISA simulator, which is the reference the hardware is diffed against.
pub(crate) fn simulate_with(words: &[u32], irq: bool) -> soc::run::Ended {
    soc::run::simulate(words, irq)
}

pub(crate) fn simulate(words: &[u32]) -> soc::run::Ended {
    simulate_with(words, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every instruction in the bench program is one `exec` models. A program that reached the
    /// bench with a load in it would compare two things that both do nothing.
    #[test]
    fn the_program_only_uses_instructions_exec_models() {
        for instr in program() {
            let modelled = matches!(
                instr.op(),
                Op::Upper(_) | Op::AluImm(_) | Op::Shift(_) | Op::Alu(_)
            );
            assert!(modelled, "{instr} is not modelled by exec yet");
        }
    }
}
