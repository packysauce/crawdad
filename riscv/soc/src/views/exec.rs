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

use super::isa::variant;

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
pub fn spade() -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/isa/src/lib.rs by the `machine` crate — do not edit."
    );
    let _ = writeln!(out, "//");
    let _ = writeln!(
        out,
        "// One instruction, executed: the tag from the decode, the immediate from the format, the"
    );
    let _ = writeln!(
        out,
        "// answer from the ALU. Memory, traps and the register file are not here."
    );
    out.push('\n');
    let _ = writeln!(out, "use super::alu::alu;");
    let _ = writeln!(out, "use super::alu::AluOp;");
    let _ = writeln!(out, "use super::decode::decode;");
    let _ = writeln!(out, "use super::decode::immediate;");
    let _ = writeln!(out, "use super::decode::Op;");
    out.push('\n');
    let _ = writeln!(out, "// Where it goes, whether it writes, and what.");
    let _ = writeln!(out, "struct Exec {{");
    let _ = writeln!(out, "    next: uint<32>,");
    let _ = writeln!(out, "    write: bool,");
    let _ = writeln!(out, "    rd: uint<5>,");
    let _ = writeln!(out, "    value: uint<32>,");
    let _ = writeln!(out, "}}");
    out.push('\n');
    let _ = writeln!(out, "#[no_mangle]");
    let _ = writeln!(
        out,
        "pub fn exec(word: uint<32>, pc: uint<32>, rs1: uint<32>, rs2: uint<32>) -> Exec {{"
    );
    let _ = writeln!(out, "    let op = decode(word);");
    let _ = writeln!(out, "    let imm = immediate(word);");
    let _ = writeln!(out, "    let rd: uint<5> = trunc(word >> 7);");
    let _ = writeln!(out, "    let next: uint<32> = pc +. 4;");
    let _ = writeln!(out, "    match op {{");
    for class in RV32IM {
        for row in class.rows {
            let _ = writeln!(
                out,
                "        Op::{} => {},",
                variant(row.op.name()),
                effect(row.op)
            );
        }
    }
    // The illegal word, which the trap unit will claim. Until then it retires.
    let _ = writeln!(
        out,
        "        Op::Illegal => Exec {{ next: next, write: false, rd: 0, value: 0 }},"
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out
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
    let regs = simulate(&words);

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
fn simulate(words: &[u32]) -> [u32; 32] {
    struct Words(Vec<u8>);
    impl isa::Bus for Words {
        fn read8(&mut self, a: u32) -> u32 {
            self.0[a as usize] as u32
        }
        fn read16(&mut self, a: u32) -> u32 {
            u16::from_le_bytes([self.0[a as usize], self.0[a as usize + 1]]) as u32
        }
        fn read32(&mut self, a: u32) -> u32 {
            u32::from_le_bytes(self.0[a as usize..a as usize + 4].try_into().unwrap())
        }
        fn write8(&mut self, a: u32, v: u32) {
            self.0[a as usize] = v as u8;
        }
        fn write16(&mut self, a: u32, v: u32) {
            self.0[a as usize..a as usize + 2].copy_from_slice(&(v as u16).to_le_bytes());
        }
        fn write32(&mut self, a: u32, v: u32) {
            self.0[a as usize..a as usize + 4].copy_from_slice(&v.to_le_bytes());
        }
    }

    let mut bytes = vec![0u8; 0x1000];
    for (i, w) in words.iter().enumerate() {
        bytes[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    let mut bus = Words(bytes);
    let mut cpu = isa::Cpu::new();
    for _ in words {
        cpu.step(&mut bus).expect("the program does not trap");
    }
    cpu.regs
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
