//! Constrained-random programs, and the state the simulator says they end with.
//!
//! This is the dynamic credential. Directed vectors prove the cases somebody thought of; a
//! generator that never runs out of seeds is what finds the rest, and the reference is still
//! `riscv/isa` — the same executable spec every other bench diffed against.
//!
//! What is *forbidden* is as much of the design as what is allowed:
//!
//! - no `C`, no `A` and no `M`: the core implements none of them — it traps on the rows it cannot
//!   execute rather than retiring them, and a generator that emitted one would be testing a trap
//!   (or, worse, a silently wrong answer) instead of the datapath;
//! - no trap: no `ecall`, no `ebreak`, no unaligned access, no unknown CSR, so a disagreement is
//!   always about the datapath and never about which handler ran;
//! - no backward branch: a program must always terminate, and "stop when the pc leaves its own
//!   words" is the only stop condition the harness needs.
//!
//! Branches and jumps skip one instruction forward, which exercises the program counter without
//! inventing a loop oracle. Data addresses are relative to one base register the program sets up
//! first, so every access lands inside the memory the bench models.

use isa::{Alu, AluImm, Branch, Csr, CsrOp, Instr, Load, Offset, Shamt, Shift, Simm, Store, UImm, Upper, Xreg};

use crate::run;

/// Where a program keeps its data: above any program this generator produces, and inside the
/// 16 KiB the bench models.
pub const DATA: u32 = 0x400;

/// How many words of memory the harness compares after the program has run.
pub const MEM_WORDS: usize = 16;

/// One program, and everything that must be true after it.
pub struct Case {
    pub program: Vec<u32>,
    pub regs: [u32; 32],
    /// `MEM_WORDS` words from [`DATA`], as the simulator left them.
    pub mem: Vec<u32>,
    /// Instructions retired, which is how many `rvfi_valid` pulses a correct core produces.
    pub retired: u32,
}

impl Case {
    /// The program as hex, one word a line: what `$readmemh` wants.
    pub fn program_hex(&self) -> String {
        self.program.iter().map(|w| format!("{w:08x}")).collect::<Vec<_>>().join("\n")
    }

    /// The expected state: thirty-two registers, then the memory window, then the retire count.
    /// The count is last so the two arrays keep the indices the bench reads them at.
    pub fn want_hex(&self) -> String {
        self.regs
            .iter()
            .chain(self.mem.iter())
            .chain([self.retired].iter())
            .map(|w| format!("{w:08x}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// A generator small enough to read: xorshift64*, so a seed means the same program on every
/// machine and in every language that copies these nine lines.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        // Zero is a fixed point of xorshift, so a seed of zero is shifted off it.
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform below `n`.
    pub fn below(&mut self, n: u32) -> u32 {
        (self.next() % n as u64) as u32
    }

    pub fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[self.below(xs.len() as u32) as usize]
    }
}

/// One program of `ops` instructions, run in the simulator.
pub fn case(seed: u64, ops: usize) -> Case {
    let mut rng = Rng::new(seed);
    let program = build(&mut rng, ops);
    let words: Vec<u32> = program.iter().map(|i| i.encode()).collect();
    let ended = run::simulate(&words, false);
    let base = DATA as usize;
    let mem = (0..MEM_WORDS)
        .map(|i| {
            let at = base + i * 4;
            let b = &ended.bytes;
            u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
        })
        .collect();
    Case {
        program: words,
        regs: ended.regs,
        mem,
        retired: ended.retired as u32,
    }
}

/// The program itself, before encoding: the generator works in `Instr`, so it cannot produce a
/// word the table would not accept.
fn build(rng: &mut Rng, ops: usize) -> Vec<Instr> {
    let mut out = Vec::with_capacity(ops + 1);
    let x31 = Xreg::new(31);
    out.push(Instr::AluImm {
        k: AluImm::Add,
        rd: x31,
        rs1: Xreg::ZERO,
        imm: Simm(DATA as i32),
    });
    // Three registers with arbitrary content, so a store has something to store: a register file
    // of zeros makes every memory check pass for the wrong reason.
    for r in 28..31u8 {
        out.push(Instr::Upper {
            k: Upper::Lui,
            rd: Xreg::new(r),
            imm: UImm(rng.next() as u32 & 0xFFFF_F000),
        });
    }

    for _ in 0..ops {
        let rd = reg(rng);
        let rs1 = reg(rng);
        let rs2 = reg(rng);
        let instr = match rng.below(13) {
            0 => Instr::Upper {
                k: rng.pick(&[Upper::Lui, Upper::Auipc]),
                rd,
                imm: UImm(rng.next() as u32 & 0xFFFF_F000),
            },
            1 => Instr::AluImm {
                k: rng.pick(&[
                    AluImm::Add,
                    AluImm::Slt,
                    AluImm::Sltu,
                    AluImm::Xor,
                    AluImm::Or,
                    AluImm::And,
                ]),
                rd,
                rs1,
                imm: Simm(rng.below(4096) as i32 - 2048),
            },
            2 => Instr::Shift {
                k: rng.pick(&[Shift::Sll, Shift::Srl, Shift::Sra]),
                rd,
                rs1,
                shamt: Shamt(rng.below(32) as u8),
            },
            3 => Instr::Alu {
                k: rng.pick(&[
                    Alu::Add,
                    Alu::Sub,
                    Alu::Sll,
                    Alu::Slt,
                    Alu::Sltu,
                    Alu::Xor,
                    Alu::Srl,
                    Alu::Sra,
                    Alu::Or,
                    Alu::And,
                ]),
                rd,
                rs1,
                rs2,
            },
            4 | 5 => {
                // A load, at an offset that is aligned for its own width.
                let (k, step) = rng.pick(&[
                    (Load::W, 4),
                    (Load::H, 2),
                    (Load::Hu, 2),
                    (Load::B, 1),
                    (Load::Bu, 1),
                ]);
                Instr::Load {
                    k,
                    rd,
                    base: x31,
                    offset: Simm((rng.below(64 / step) * step) as i32),
                }
            }
            6 | 7 => {
                let (k, step) = rng.pick(&[(Store::W, 4), (Store::H, 2), (Store::B, 1)]);
                Instr::Store {
                    k,
                    base: x31,
                    // Half the stores write one of the seeded registers, or every store would be
                    // writing a zero and the memory check would agree for the wrong reason.
                    src: if rng.below(2) == 0 {
                        Xreg::new(28 + rng.below(3) as u8)
                    } else {
                        rs2
                    },
                    offset: Simm((rng.below(64 / step) * step) as i32),
                }
            }
            8 => {
                // The three forms that always read, plus the two that only do when the source is
                // not zero — which is the rule that is easy to get wrong.
                let csr = rng.pick(&[Csr::Mscratch, Csr::Mtvec, Csr::Mepc]);
                if rng.below(2) == 0 {
                    Instr::Csr {
                        k: rng.pick(&[CsrOp::Rw, CsrOp::Rs, CsrOp::Rc]),
                        rd,
                        csr,
                        src: rs1,
                    }
                } else {
                    Instr::CsrImm {
                        k: rng.pick(&[CsrOp::Rwi, CsrOp::Rsi, CsrOp::Rci]),
                        rd,
                        csr,
                        zimm: rng.below(32) as u8,
                    }
                }
            }
            9 | 10 => {
                // A branch that skips exactly one instruction: always a legal target, never a
                // loop. Half of them compare a register with itself, so both outcomes happen.
                let (a, b) = if rng.below(2) == 0 { (rs1, rs1) } else { (rs1, rs2) };
                Instr::Branch {
                    k: rng.pick(&[
                        Branch::Eq,
                        Branch::Ne,
                        Branch::Lt,
                        Branch::Ge,
                        Branch::Ltu,
                        Branch::Geu,
                    ]),
                    rs1: a,
                    rs2: b,
                    target: Offset(8),
                }
            }
            11 => Instr::Jump {
                rd: if rng.below(2) == 0 { Xreg::ZERO } else { rd },
                target: Offset(8),
            },
            _ => Instr::AluImm {
                // A write to `x0`, which must be dropped and must not disturb the zero it reads.
                k: AluImm::Add,
                rd: Xreg::ZERO,
                rs1,
                imm: Simm(rng.below(4096) as i32 - 2048),
            },
        };
        out.push(instr);
    }
    out
}

/// A destination register: `x0` once in a while, so the drop rule is exercised, and never the
/// base register.
fn reg(rng: &mut Rng) -> Xreg {
    let n = rng.below(31);
    Xreg::new(if n == 31 { 0 } else { n as u8 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Step the simulator one instruction at a time and say what it wrote where: for when a
    /// register disagrees and the answer is in memory.
    #[test]
    #[ignore]
    fn trace_memory_writes() {
        let case = case(16, 48);
        let mut bytes = vec![0u8; 0x1000];
        for (i, w) in case.program.iter().enumerate() {
            bytes[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        let mut bus = crate::run::Ram(bytes);
        let mut cpu = isa::Cpu::new();
        let end = (case.program.len() * 4) as u64;
        while cpu.pc.get() < end {
            let at = cpu.pc.get() as usize;
            let w = u32::from_le_bytes([bus.0[at], bus.0[at + 1], bus.0[at + 2], bus.0[at + 3]]);
            let before = bus.0[0x400..0x440].to_vec();
            isa::block_on(cpu.step(&mut bus)).unwrap();
            if bus.0[0x400..0x440] != before {
                println!("{at:04x} {} -> mem changed", isa::disassemble(w));
            }
        }
        for (i, w) in case.mem.iter().enumerate() {
            if *w != 0 {
                println!("mem[{:03x}] = {w:08x}", 0x400 + i * 4);
            }
        }
    }

    /// Print one program and what it ends with, for when the core disagrees with it.
    #[test]
    #[ignore]
    fn print_a_case() {
        let case = case(16, 48);
        for (i, w) in case.program.iter().enumerate() {
            println!("{i:3} {:08x} {}", i * 4, isa::disassemble(*w));
        }
        for (r, v) in case.regs.iter().enumerate() {
            if *v != 0 {
                println!("x{r} = {v:08x}");
            }
        }
    }

    /// The same seed is the same program, on any machine: that is what makes a failure a case
    /// rather than an anecdote.
    #[test]
    fn a_seed_is_a_program() {
        let a = case(7, 24);
        let b = case(7, 24);
        assert_eq!(a.program, b.program);
        assert_eq!(a.regs, b.regs);
        assert_ne!(a.program, case(8, 24).program);
    }

    /// Every seed in a spread of them runs, terminates, and leaves the base register alone. A
    /// generator that can produce a trapped or non-terminating program would make the harness
    /// report a core bug for a generator bug.
    #[test]
    fn every_seed_runs_and_leaves_the_base_alone() {
        for seed in 0..64 {
            let case = case(seed, 32);
            assert!(case.program.len() >= 33);
            assert_eq!(case.regs[31], DATA, "seed {seed} moved the data base");
            assert_eq!(case.regs[0], 0, "seed {seed} wrote to x0");
        }
    }

    /// The programs are not all the same shape. What the generator *guarantees* is structure —
    /// every program moves data and every program branches — so that is what the test asserts;
    /// whether the data is non-zero is a property of how the registers happened to land.
    #[test]
    fn every_program_moves_data_and_moves_the_pc() {
        for seed in 0..32 {
            let program = build(&mut Rng::new(seed), 64);
            let loads = program.iter().filter(|i| matches!(i, Instr::Load { .. })).count();
            let stores = program.iter().filter(|i| matches!(i, Instr::Store { .. })).count();
            let branches = program
                .iter()
                .filter(|i| matches!(i, Instr::Branch { .. } | Instr::Jump { .. }))
                .count();
            assert!(loads > 0, "seed {seed} loads nothing");
            assert!(stores > 0, "seed {seed} stores nothing");
            assert!(branches > 0, "seed {seed} never moves the pc");
            // Every branch target is forward and inside the program: that is what keeps a
            // program terminating, and the harness's stop condition honest.
            for i in &program {
                if let Instr::Branch { target, .. } | Instr::Jump { target, .. } = i {
                    assert_eq!(target.0, 8, "a branch must skip exactly one instruction");
                }
            }
        }
    }

    /// And across seeds the data really reaches memory: a generator that only ever stored zero
    /// would make the memory half of the comparison agree for the wrong reason.
    #[test]
    fn the_seeds_put_data_in_memory() {
        let written: Vec<usize> = (0..16)
            .map(|seed| case(seed, 96).mem.iter().filter(|w| **w != 0).count())
            .collect();
        let seeds = written.iter().filter(|n| **n > 0).count();
        assert!(
            seeds >= 12,
            "only {seeds} of 16 seeds left data in memory: {written:?}"
        );
    }
}
