//! The core's program: what it runs, and what `riscv/isa` says it must end with.
//!
//! `exec_vectors.vh` puts one instruction at a time through the datapath. This is the program
//! that goes through the *machine* — fetch, register file, memory, write-back — and the oracle
//! is the simulator, down to the bytes in memory. A core that fetches wrongly, or shifts a byte
//! into the wrong lane, disagrees here and nowhere else.

use std::fmt::Write as _;

use isa::{AluImm, Instr, Load, Simm, Store, Xreg};

use super::exec::simulate;

/// Where the program puts its data. Above the code, and inside the 4 KiB the bench models.
pub const DATA: u32 = 0x400;

/// Sixteen instructions, one for each thing that can go wrong: a store at each width, a load at
/// each width and signedness, and a lane that is not zero.
pub fn program() -> Vec<Instr> {
    let addi = |rd: u8, imm: i32| Instr::AluImm {
        k: AluImm::Add,
        rd: Xreg::new(rd),
        rs1: Xreg::ZERO,
        imm: Simm(imm),
    };
    let store = |k: Store, base: u8, src: u8, offset: i32| Instr::Store {
        k,
        base: Xreg::new(base),
        src: Xreg::new(src),
        offset: Simm(offset),
    };
    let load = |k: Load, rd: u8, base: u8, offset: i32| Instr::Load {
        k,
        rd: Xreg::new(rd),
        base: Xreg::new(base),
        offset: Simm(offset),
    };
    vec![
        addi(1, DATA as i32),      // x1 = the base
        addi(2, 0x123),            // x2 = a word
        store(Store::W, 1, 2, 0),  // word at +0
        addi(3, 0x7f),             // x3 = a small byte
        store(Store::B, 1, 3, 4),  // byte at +4
        load(Load::Bu, 4, 1, 4),   // unsigned: 0x7f
        load(Load::B, 5, 1, 4),    // signed, and positive
        addi(6, -1),               // x6 = all ones
        store(Store::B, 1, 6, 5),  // byte at +5, so it straddles nothing
        load(Load::B, 7, 1, 5),    // signed: 0xffff_ffff
        load(Load::Bu, 8, 1, 5),   // unsigned: 0xff
        load(Load::W, 9, 1, 0),    // the word back
        store(Store::H, 1, 9, 8),  // halfword at +8
        load(Load::H, 10, 1, 8),   // signed halfword, and positive
        load(Load::Hu, 11, 1, 8),  // unsigned halfword
        load(Load::W, 12, 1, 4),   // a word that is mostly a byte
    ]
}

/// The program, the register file it ends with, and the bytes it left in memory.
pub fn vectors() -> String {
    let words: Vec<u32> = program().iter().map(|i| i.encode()).collect();
    let (regs, bytes) = simulate(&words);

    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/isa/src/lib.rs by the `machine` crate — do not edit."
    );
    let _ = writeln!(out, "//");
    let _ = writeln!(
        out,
        "// A program with memory in it, and the state `riscv/isa` ends with after running it:"
    );
    let _ = writeln!(
        out,
        "// every register, and the words it stored. The bench runs the same words through the"
    );
    let _ = writeln!(out, "// core and compares both.");
    out.push('\n');

    let _ = writeln!(out, "localparam CORE_WORDS = {};", words.len());
    let _ = writeln!(out, "localparam CORE_DATA = 32'h{:08x};", DATA);
    let _ = writeln!(out, "localparam [31:0] CORE_PROGRAM [0:CORE_WORDS-1] = '{{");
    let _ = writeln!(out, "    {}", hexes(&words));
    let _ = writeln!(out, "}};");
    out.push('\n');

    let _ = writeln!(out, "localparam CORE_MEM_WORDS = 16;");
    let _ = writeln!(
        out,
        "localparam [31:0] CORE_MEM [0:CORE_MEM_WORDS-1] = '{{"
    );
    let data: Vec<u32> = (0..16)
        .map(|i| {
            let at = DATA as usize + i * 4;
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        })
        .collect();
    let _ = writeln!(out, "    {}", hexes(&data));
    let _ = writeln!(out, "}};");
    out.push('\n');

    let _ = writeln!(out, "localparam [31:0] CORE_WANT [0:31] = '{{");
    let _ = writeln!(out, "    {}", hexes(&regs));
    let _ = writeln!(out, "}};");
    out
}

fn hexes(values: &[u32]) -> String {
    values
        .iter()
        .map(|v| format!("32'h{v:08x}"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The program has to exercise every lane and both signednesses, or it is not a memory
    /// test: five loads, three stores, and at least one access at a lane that is not zero.
    #[test]
    fn the_program_covers_the_widths() {
        let program = program();
        assert_eq!(program.len(), 16);
        let loads = program
            .iter()
            .filter(|i| matches!(i, Instr::Load { .. }))
            .count();
        let stores = program
            .iter()
            .filter(|i| matches!(i, Instr::Store { .. }))
            .count();
        assert_eq!(loads, 8, "every width, both signednesses, and two words");
        assert_eq!(stores, 4, "b twice, h and w");
        assert!(program.iter().any(|i| matches!(
            i,
            Instr::Load {
                offset: Simm(4 | 5 | 8),
                ..
            }
        )));
    }

    /// The oracle really moved data: if every expected word were zero, the bench would pass on a
    /// core that never wrote anything.
    #[test]
    fn the_simulator_sees_the_stores() {
        let words: Vec<u32> = program().iter().map(|i| i.encode()).collect();
        let (regs, bytes) = simulate(&words);
        let at = DATA as usize;
        assert_eq!(&bytes[at..at + 2], &[0x23, 0x01]);
        assert_eq!(bytes[at + 4], 0x7f);
        assert_eq!(bytes[at + 5], 0xff);
        assert_eq!(regs[7], 0xffff_ffff, "lb sign-extends");
        assert_eq!(regs[8], 0xff, "lbu does not");
        assert_eq!(
            regs[12], 0x0000_ff7f,
            "the word built from the two bytes at +4 and +5"
        );
    }
}
