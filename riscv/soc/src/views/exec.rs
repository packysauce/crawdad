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

use isa::{Alu, AluImm, Instr, Op, Simm, UImm, Upper, Xreg, RV32IM};
use soc::Layout;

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
pub fn spade<M: Layout>() -> String {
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
    s.line("#[no_mangle]");
    s.open(format!("pub fn exec(word: {w}, pc: {w}, rs1: {w}, rs2: {w}) -> Exec"));
    for line in [
        "let op = decode(word);".to_string(),
        "let imm = immediate(word);".to_string(),
        "let rd: uint<5> = trunc(word >> 7);".to_string(),
        format!("let next: {w} = pc +. 4;"),
    ] {
        s.line(line);
    }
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
    s.finish()
}

/// A row of a table this view does not render. The emitters render the machine the table in
/// `spec.rs` describes; a row from a wider ISA reaching here means the view was pointed at the
/// wrong table, and a panic names it.
fn not_this_machine(name: &str) -> Alu {
    panic!("{name} is an RV64 form and this view renders RV32IM")
}

/// The program the bench runs. Every one of these is an instruction `exec` implements; the
/// generator asserts that rather than trusting it.
pub fn program() -> [Instr; 12] {
    let addi = |rd, imm| Instr::AluImm {
        k: AluImm::Add,
        rd: Xreg::new(rd),
        rs1: Xreg::ZERO,
        imm: Simm(imm),
    };
    let alu = |k: Alu, rd, rs1, rs2| Instr::Alu {
        k,
        rd: Xreg::new(rd),
        rs1: Xreg::new(rs1),
        rs2: Xreg::new(rs2),
    };
    [
        addi(1, 5),
        addi(2, 7),
        Instr::Upper {
            k: Upper::Lui,
            rd: Xreg::new(3),
            imm: UImm(0x1234_5000),
        },
        alu(Alu::Add, 4, 1, 2),
        alu(Alu::Sub, 5, 4, 1),
        alu(Alu::And, 6, 4, 5),
        alu(Alu::Or, 7, 5, 2),
        alu(Alu::Xor, 8, 6, 7),
        alu(Alu::Slt, 9, 2, 1),
        alu(Alu::Sltu, 10, 1, 2),
        Instr::Shift {
            k: isa::Shift::Sll,
            rd: Xreg::new(11),
            rs1: Xreg::new(1),
            shamt: isa::Shamt(4),
        },
        Instr::Shift {
            k: isa::Shift::Sra,
            rd: Xreg::new(12),
            rs1: Xreg::new(11),
            shamt: isa::Shamt(2),
        },
    ]
}

/// The output struct's fields in declaration order, which is the order Spade packs them.
const FIELDS: [(&str, u32); 4] = [("NEXT", 32), ("WRITE", 1), ("RD", 5), ("VALUE", 32)];

/// The program, with the register file the simulator ends up with.
pub fn vectors() -> String {
    let program = program();
    let words: Vec<u32> = program.iter().map(|i| i.encode()).collect();
    let (regs, _) = simulate(&words);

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
///
/// The memory comes back too: a program the core runs has stores in it, and the only honest
/// oracle for what landed is the simulator's own bytes.
pub(crate) fn simulate(words: &[u32]) -> ([u32; 32], Vec<u8>) {
    simulate_with(words, false)
}

/// The same, with the timer interrupt held asserted from reset — which is what the bench's `irq`
/// wire does. The simulator's `mip` is a register, so it is set once and stays set until software
/// disarms `mie`; the core's is the wire, and the harness holds it the same way.
pub(crate) fn simulate_with(words: &[u32], irq: bool) -> ([u32; 32], Vec<u8>) {
    struct Words(Vec<u8>);
    impl isa::Bus for Words {
        fn read8(&mut self, a: isa::Addr) -> u32 {
            let a = a.get() as usize;
            self.0[a] as u32
        }
        fn read16(&mut self, a: isa::Addr) -> u32 {
            let a = a.get() as usize;
            u16::from_le_bytes([self.0[a], self.0[a + 1]]) as u32
        }
        fn read32(&mut self, a: isa::Addr) -> u32 {
            let a = a.get() as usize;
            u32::from_le_bytes(self.0[a..a + 4].try_into().unwrap())
        }
        fn write8(&mut self, a: isa::Addr, v: u32) {
            self.0[a.get() as usize] = v as u8;
        }
        fn write16(&mut self, a: isa::Addr, v: u32) {
            let a = a.get() as usize;
            self.0[a..a + 2].copy_from_slice(&(v as u16).to_le_bytes());
        }
        fn write32(&mut self, a: isa::Addr, v: u32) {
            let a = a.get() as usize;
            self.0[a..a + 4].copy_from_slice(&v.to_le_bytes());
        }
    }

    let mut bytes = vec![0u8; 0x1000];
    for (i, w) in words.iter().enumerate() {
        bytes[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    let mut bus = Words(bytes);
    // Step until the pc leaves the program, not a fixed number of times: a program with a loop
    // in it executes more instructions than it has words, and counting words would cut the tail
    // off. The budget is the guard against a program that never leaves.
    let mut cpu = isa::Cpu::new();
    if irq {
        cpu.raise(isa::Interrupt::MachineTimer);
    }
    let end = (words.len() * 4) as u64;
    let mut budget = 10_000;
    while cpu.pc.get() < end {
        assert!(
            budget > 0,
            "the program never leaves its own words (stuck at {:#x})",
            cpu.pc.get()
        );
        cpu.step(&mut bus).expect("the program does not trap");
        budget -= 1;
    }
    (cpu.regs, bus.0)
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
                instr,
                Instr::Upper { .. } | Instr::AluImm { .. } | Instr::Shift { .. } | Instr::Alu { .. }
            );
            assert!(modelled, "{instr} is not modelled by exec yet");
        }
    }
}
