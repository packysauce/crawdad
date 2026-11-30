//! RV32I as data: encodings, a decoder, a disassembler, and an instruction-set simulator.
//!
//! One table describes the instructions, and everything else reads it: the decoder, the
//! disassembler, and (in time) the Spade decode the hardware uses. The simulator is the
//! reference the hardware is diffed against, so it is written to be obviously correct rather
//! than fast.
//!
//! Only the base integer set is here. Zicsr, M, A and C come later, and each records its own
//! reason in docs/CPU.md.

#![forbid(unsafe_code)]

/// The instruction formats: how the immediate is spread through the word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    R,
    I,
    S,
    B,
    U,
    J,
}

/// What an operation does, once the fields are extracted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Lui,
    Auipc,
    Jal,
    Jalr,
    Beq,
    Bne,
    Blt,
    Bge,
    Bltu,
    Bgeu,
    Lb,
    Lh,
    Lw,
    Lbu,
    Lhu,
    Sb,
    Sh,
    Sw,
    Addi,
    Slti,
    Sltiu,
    Xori,
    Ori,
    Andi,
    Slli,
    Srli,
    Srai,
    Add,
    Sub,
    Sll,
    Slt,
    Sltu,
    Xor,
    Srl,
    Sra,
    Or,
    And,
    Fence,
    Ecall,
    Ebreak,
}

/// A decoded instruction: the fields, and what to do with them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Decoded {
    pub op: Op,
    pub rd: u8,
    pub rs1: u8,
    pub rs2: u8,
    /// Already sign-extended, already shifted where the format says so.
    pub imm: u32,
}

/// A trap the core can raise.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trap {
    Illegal(u32),
    LoadMisaligned(u32),
    StoreMisaligned(u32),
    Ecall,
    Ebreak,
}

/// One row of the instruction table: the shape the docs and the decoder both read.
pub struct Spec {
    pub mnemonic: &'static str,
    pub op: Op,
    pub format: Format,
    pub opcode: u32,
    /// `u32::MAX` where the format has no funct3 (U and J: those bits are the immediate).
    pub funct3: u32,
    /// `u32::MAX` where the format has no funct7.
    pub funct7: u32,
    /// `u32::MAX` unless the instruction is only itself for one exact immediate
    /// (`ecall` and `ebreak` are identical except for it).
    pub imm: u32,
}

/// Every RV32I instruction, once. The decoder is a search over this table.
pub const RV32I: &[Spec] = &[
    Spec { mnemonic: "lui", op: Op::Lui, format: Format::U, opcode: 0b0110111, funct3: u32::MAX, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "auipc", op: Op::Auipc, format: Format::U, opcode: 0b0010111, funct3: u32::MAX, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "jal", op: Op::Jal, format: Format::J, opcode: 0b1101111, funct3: u32::MAX, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "jalr", op: Op::Jalr, format: Format::I, opcode: 0b1100111, funct3: 0, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "beq", op: Op::Beq, format: Format::B, opcode: 0b1100011, funct3: 0, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "bne", op: Op::Bne, format: Format::B, opcode: 0b1100011, funct3: 1, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "blt", op: Op::Blt, format: Format::B, opcode: 0b1100011, funct3: 4, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "bge", op: Op::Bge, format: Format::B, opcode: 0b1100011, funct3: 5, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "bltu", op: Op::Bltu, format: Format::B, opcode: 0b1100011, funct3: 6, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "bgeu", op: Op::Bgeu, format: Format::B, opcode: 0b1100011, funct3: 7, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "lb", op: Op::Lb, format: Format::I, opcode: 0b0000011, funct3: 0, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "lh", op: Op::Lh, format: Format::I, opcode: 0b0000011, funct3: 1, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "lw", op: Op::Lw, format: Format::I, opcode: 0b0000011, funct3: 2, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "lbu", op: Op::Lbu, format: Format::I, opcode: 0b0000011, funct3: 4, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "lhu", op: Op::Lhu, format: Format::I, opcode: 0b0000011, funct3: 5, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "sb", op: Op::Sb, format: Format::S, opcode: 0b0100011, funct3: 0, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "sh", op: Op::Sh, format: Format::S, opcode: 0b0100011, funct3: 1, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "sw", op: Op::Sw, format: Format::S, opcode: 0b0100011, funct3: 2, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "addi", op: Op::Addi, format: Format::I, opcode: 0b0010011, funct3: 0, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "slti", op: Op::Slti, format: Format::I, opcode: 0b0010011, funct3: 2, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "sltiu", op: Op::Sltiu, format: Format::I, opcode: 0b0010011, funct3: 3, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "xori", op: Op::Xori, format: Format::I, opcode: 0b0010011, funct3: 4, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "ori", op: Op::Ori, format: Format::I, opcode: 0b0010011, funct3: 6, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "andi", op: Op::Andi, format: Format::I, opcode: 0b0010011, funct3: 7, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "slli", op: Op::Slli, format: Format::I, opcode: 0b0010011, funct3: 1, funct7: 0b0000000, imm: u32::MAX },
    Spec { mnemonic: "srli", op: Op::Srli, format: Format::I, opcode: 0b0010011, funct3: 5, funct7: 0b0000000, imm: u32::MAX },
    Spec { mnemonic: "srai", op: Op::Srai, format: Format::I, opcode: 0b0010011, funct3: 5, funct7: 0b0100000, imm: u32::MAX },
    Spec { mnemonic: "add", op: Op::Add, format: Format::R, opcode: 0b0110011, funct3: 0, funct7: 0b0000000, imm: u32::MAX },
    Spec { mnemonic: "sub", op: Op::Sub, format: Format::R, opcode: 0b0110011, funct3: 0, funct7: 0b0100000, imm: u32::MAX },
    Spec { mnemonic: "sll", op: Op::Sll, format: Format::R, opcode: 0b0110011, funct3: 1, funct7: 0b0000000, imm: u32::MAX },
    Spec { mnemonic: "slt", op: Op::Slt, format: Format::R, opcode: 0b0110011, funct3: 2, funct7: 0b0000000, imm: u32::MAX },
    Spec { mnemonic: "sltu", op: Op::Sltu, format: Format::R, opcode: 0b0110011, funct3: 3, funct7: 0b0000000, imm: u32::MAX },
    Spec { mnemonic: "xor", op: Op::Xor, format: Format::R, opcode: 0b0110011, funct3: 4, funct7: 0b0000000, imm: u32::MAX },
    Spec { mnemonic: "srl", op: Op::Srl, format: Format::R, opcode: 0b0110011, funct3: 5, funct7: 0b0000000, imm: u32::MAX },
    Spec { mnemonic: "sra", op: Op::Sra, format: Format::R, opcode: 0b0110011, funct3: 5, funct7: 0b0100000, imm: u32::MAX },
    Spec { mnemonic: "or", op: Op::Or, format: Format::R, opcode: 0b0110011, funct3: 6, funct7: 0b0000000, imm: u32::MAX },
    Spec { mnemonic: "and", op: Op::And, format: Format::R, opcode: 0b0110011, funct3: 7, funct7: 0b0000000, imm: u32::MAX },
    Spec { mnemonic: "fence", op: Op::Fence, format: Format::I, opcode: 0b0001111, funct3: 0, funct7: u32::MAX, imm: u32::MAX },
    Spec { mnemonic: "ecall", op: Op::Ecall, format: Format::I, opcode: 0b1110011, funct3: 0, funct7: u32::MAX, imm: 0 },
    Spec { mnemonic: "ebreak", op: Op::Ebreak, format: Format::I, opcode: 0b1110011, funct3: 0, funct7: u32::MAX, imm: 1 },
];

/// Sign-extend the low `bits` of `value`.
const fn sext(value: u32, bits: u32) -> u32 {
    let shift = 32 - bits;
    (((value << shift) as i32) >> shift) as u32
}

fn imm_i(w: u32) -> u32 {
    sext(w >> 20, 12)
}

fn imm_s(w: u32) -> u32 {
    sext(((w >> 25) << 5) | ((w >> 7) & 0x1f), 12)
}

fn imm_b(w: u32) -> u32 {
    let hi = ((w >> 31) & 1) << 12;
    let mid = ((w >> 7) & 1) << 11;
    let lo = ((w >> 25) & 0x3f) << 5;
    let low = ((w >> 8) & 0xf) << 1;
    sext(hi | mid | lo | low, 13)
}

fn imm_u(w: u32) -> u32 {
    w & 0xffff_f000
}

fn imm_j(w: u32) -> u32 {
    let hi = ((w >> 31) & 1) << 20;
    let ten = ((w >> 12) & 0xff) << 12;
    let one = ((w >> 20) & 1) << 11;
    let low = ((w >> 21) & 0x3ff) << 1;
    sext(hi | ten | one | low, 21)
}

/// Decode one word. Unrecognised encodings are an illegal instruction trap.
pub fn decode(word: u32) -> Result<Decoded, Trap> {
    let opcode = word & 0x7f;
    let rd = ((word >> 7) & 0x1f) as u8;
    let funct3 = (word >> 12) & 0x7;
    let funct7 = word >> 25;
    let rs1 = ((word >> 15) & 0x1f) as u8;
    let rs2 = ((word >> 20) & 0x1f) as u8;

    for spec in RV32I {
        if spec.opcode != opcode {
            continue;
        }
        // U and J carry the immediate where funct3 would be, so those rows must not match on it.
        if spec.funct3 != u32::MAX && spec.funct3 != funct3 {
            continue;
        }
        if spec.funct7 != u32::MAX && spec.funct7 != funct7 {
            continue;
        }
        if spec.imm != u32::MAX && spec.imm != rs2 as u32 {
            // ecall and ebreak: the immediate field is a constant in rs2's position.
            continue;
        }
        let imm = match spec.format {
            Format::R => 0,
            Format::I => imm_i(word),
            Format::S => imm_s(word),
            Format::B => imm_b(word),
            Format::U => imm_u(word),
            Format::J => imm_j(word),
        };
        return Ok(Decoded { op: spec.op, rd, rs1, rs2, imm });
    }
    Err(Trap::Illegal(word))
}

/// A disassembly, for traces and tests. Wrong is better than silent, so unknown words say so.
pub fn disassemble(word: u32) -> String {
    match decode(word) {
        Ok(d) => {
            let name = RV32I.iter().find(|s| s.op == d.op).map(|s| s.mnemonic).unwrap_or("?");
            match d.op {
                Op::Lui | Op::Auipc => format!("{name} x{}, {:#x}", d.rd, d.imm >> 12),
                Op::Jal => format!("{name} x{}, {}", d.rd, d.imm as i32),
                Op::Jalr => format!("{name} x{}, {}(x{})", d.rd, d.imm as i32, d.rs1),
                Op::Beq | Op::Bne | Op::Blt | Op::Bge | Op::Bltu | Op::Bgeu => {
                    format!("{name} x{}, x{}, {}", d.rs1, d.rs2, d.imm as i32)
                }
                Op::Lb | Op::Lh | Op::Lw | Op::Lbu | Op::Lhu => {
                    format!("{name} x{}, {}(x{})", d.rd, d.imm as i32, d.rs1)
                }
                Op::Sb | Op::Sh | Op::Sw => {
                    format!("{name} x{}, {}(x{})", d.rs2, d.imm as i32, d.rs1)
                }
                Op::Addi | Op::Slti | Op::Sltiu | Op::Xori | Op::Ori | Op::Andi => {
                    format!("{name} x{}, x{}, {}", d.rd, d.rs1, d.imm as i32)
                }
                Op::Slli | Op::Srli | Op::Srai => {
                    format!("{name} x{}, x{}, {}", d.rd, d.rs1, d.imm & 0x1f)
                }
                Op::Add | Op::Sub | Op::Sll | Op::Slt | Op::Sltu | Op::Xor | Op::Srl | Op::Sra
                | Op::Or | Op::And => format!("{name} x{}, x{}, x{}", d.rd, d.rs1, d.rs2),
                Op::Fence | Op::Ecall | Op::Ebreak => name.to_string(),
            }
        }
        Err(_) => format!("{word:08x} .word"),
    }
}

/// Everything a program can observe: memory, and how it answers.
pub trait Bus {
    fn read8(&mut self, addr: u32) -> u32;
    fn read16(&mut self, addr: u32) -> u32;
    fn read32(&mut self, addr: u32) -> u32;
    fn write8(&mut self, addr: u32, value: u32);
    fn write16(&mut self, addr: u32, value: u32);
    fn write32(&mut self, addr: u32, value: u32);
}

/// The architectural state: the register file and the program counter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cpu {
    pub regs: [u32; 32],
    pub pc: u32,
    /// Instructions retired, for traces and for the differential harness.
    pub retired: u64,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    pub const fn new() -> Self {
        Cpu { regs: [0; 32], pc: 0, retired: 0 }
    }

    fn reg(&self, index: u8) -> u32 {
        if index == 0 {
            0
        } else {
            self.regs[index as usize]
        }
    }

    fn set(&mut self, index: u8, value: u32) {
        if index != 0 {
            self.regs[index as usize] = value;
        }
    }

    /// Execute one instruction. `Err` is a trap; the caller decides what a trap means.
    pub fn step(&mut self, bus: &mut impl Bus) -> Result<(), Trap> {
        let word = bus.read32(self.pc);
        let d = decode(word)?;

        let a = self.reg(d.rs1);
        let b = self.reg(d.rs2);
        let mut next = self.pc.wrapping_add(4);

        match d.op {
            Op::Lui => self.set(d.rd, d.imm),
            Op::Auipc => self.set(d.rd, self.pc.wrapping_add(d.imm)),
            Op::Jal => {
                self.set(d.rd, next);
                next = self.pc.wrapping_add(d.imm);
            }
            Op::Jalr => {
                let target = a.wrapping_add(d.imm) & !1;
                self.set(d.rd, next);
                next = target;
            }
            Op::Beq | Op::Bne | Op::Blt | Op::Bge | Op::Bltu | Op::Bgeu => {
                let taken = match d.op {
                    Op::Beq => a == b,
                    Op::Bne => a != b,
                    Op::Blt => (a as i32) < (b as i32),
                    Op::Bge => (a as i32) >= (b as i32),
                    Op::Bltu => a < b,
                    _ => a >= b,
                };
                if taken {
                    next = self.pc.wrapping_add(d.imm);
                }
            }
            Op::Lb => {
                let addr = a.wrapping_add(d.imm);
                self.set(d.rd, sext(bus.read8(addr), 8));
            }
            Op::Lh => {
                let addr = a.wrapping_add(d.imm);
                if addr & 1 != 0 {
                    return Err(Trap::LoadMisaligned(addr));
                }
                self.set(d.rd, sext(bus.read16(addr), 16));
            }
            Op::Lw => {
                let addr = a.wrapping_add(d.imm);
                if addr & 3 != 0 {
                    return Err(Trap::LoadMisaligned(addr));
                }
                self.set(d.rd, bus.read32(addr));
            }
            Op::Lbu => {
                let addr = a.wrapping_add(d.imm);
                self.set(d.rd, bus.read8(addr) & 0xff);
            }
            Op::Lhu => {
                let addr = a.wrapping_add(d.imm);
                if addr & 1 != 0 {
                    return Err(Trap::LoadMisaligned(addr));
                }
                self.set(d.rd, bus.read16(addr) & 0xffff);
            }
            Op::Sb => {
                let addr = a.wrapping_add(d.imm);
                bus.write8(addr, b & 0xff);
            }
            Op::Sh => {
                let addr = a.wrapping_add(d.imm);
                if addr & 1 != 0 {
                    return Err(Trap::StoreMisaligned(addr));
                }
                bus.write16(addr, b & 0xffff);
            }
            Op::Sw => {
                let addr = a.wrapping_add(d.imm);
                if addr & 3 != 0 {
                    return Err(Trap::StoreMisaligned(addr));
                }
                bus.write32(addr, b);
            }
            Op::Addi => self.set(d.rd, a.wrapping_add(d.imm)),
            Op::Slti => self.set(d.rd, ((a as i32) < (d.imm as i32)) as u32),
            Op::Sltiu => self.set(d.rd, (a < d.imm) as u32),
            Op::Xori => self.set(d.rd, a ^ d.imm),
            Op::Ori => self.set(d.rd, a | d.imm),
            Op::Andi => self.set(d.rd, a & d.imm),
            Op::Slli => self.set(d.rd, a << (d.imm & 0x1f)),
            Op::Srli => self.set(d.rd, a >> (d.imm & 0x1f)),
            Op::Srai => self.set(d.rd, ((a as i32) >> (d.imm & 0x1f)) as u32),
            Op::Add => self.set(d.rd, a.wrapping_add(b)),
            Op::Sub => self.set(d.rd, a.wrapping_sub(b)),
            Op::Sll => self.set(d.rd, a << (b & 0x1f)),
            Op::Slt => self.set(d.rd, ((a as i32) < (b as i32)) as u32),
            Op::Sltu => self.set(d.rd, (a < b) as u32),
            Op::Xor => self.set(d.rd, a ^ b),
            Op::Srl => self.set(d.rd, a >> (b & 0x1f)),
            Op::Sra => self.set(d.rd, ((a as i32) >> (b & 0x1f)) as u32),
            Op::Or => self.set(d.rd, a | b),
            Op::And => self.set(d.rd, a & b),
            Op::Fence => {}
            Op::Ecall => return Err(Trap::Ecall),
            Op::Ebreak => return Err(Trap::Ebreak),
        }

        self.pc = next;
        self.retired += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat memory: enough for a program, and an oracle for what was written.
    struct Ram {
        bytes: Vec<u8>,
        pub out: Vec<u8>,
    }

    impl Ram {
        fn new(size: usize) -> Self {
            Ram { bytes: vec![0; size], out: Vec::new() }
        }

        fn load(&mut self, words: &[u32]) {
            for (i, w) in words.iter().enumerate() {
                self.bytes[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
            }
        }
    }

    impl Bus for Ram {
        fn read8(&mut self, a: u32) -> u32 {
            self.bytes[a as usize] as u32
        }
        fn read16(&mut self, a: u32) -> u32 {
            u16::from_le_bytes([self.bytes[a as usize], self.bytes[a as usize + 1]]) as u32
        }
        fn read32(&mut self, a: u32) -> u32 {
            u32::from_le_bytes(self.bytes[a as usize..a as usize + 4].try_into().unwrap())
        }
        fn write8(&mut self, a: u32, v: u32) {
            self.bytes[a as usize] = v as u8;
            if (0x1000..0x2000).contains(&a) {
                self.out.push(v as u8);
            }
        }
        fn write16(&mut self, a: u32, v: u32) {
            self.bytes[a as usize..a as usize + 2].copy_from_slice(&(v as u16).to_le_bytes());
        }
        fn write32(&mut self, a: u32, v: u32) {
            self.bytes[a as usize..a as usize + 4].copy_from_slice(&v.to_le_bytes());
        }
    }

    const fn lui(rd: u32, imm20: u32) -> u32 {
        (imm20 << 12) | (rd << 7) | 0x37
    }
    const fn addi(rd: u32, rs1: u32, imm: i32) -> u32 {
        ((imm as u32 & 0xfff) << 20) | (rs1 << 15) | (rd << 7) | 0x13
    }
    const fn sb(rs2: u32, rs1: u32, imm: i32) -> u32 {
        let imm = imm as u32 & 0xfff;
        ((imm >> 5) << 25) | (rs2 << 20) | (rs1 << 15) | ((imm & 0x1f) << 7) | 0x23
    }
    const fn beq(rs1: u32, rs2: u32, imm: i32) -> u32 {
        let imm = imm as u32;
        (((imm >> 12) & 1) << 31)
            | (((imm >> 5) & 0x3f) << 25)
            | (rs2 << 20)
            | (rs1 << 15)
            | (((imm >> 1) & 0xf) << 8)
            | (((imm >> 11) & 1) << 7)
            | 0x63
    }

    #[test]
    fn the_table_has_every_rv32i_instruction() {
        assert_eq!(RV32I.len(), 40, "RV32I is 40 instructions");
    }

    #[test]
    fn every_row_decodes_to_itself() {
        for spec in RV32I {
            // A word with this row's opcode/funct fields, plus arbitrary register numbers.
            let funct7 = if spec.funct7 == u32::MAX { 0 } else { spec.funct7 };
            let funct3 = if spec.funct3 == u32::MAX { 0 } else { spec.funct3 };
            // ecall/ebreak are told apart by the immediate field, which sits where rs2 does.
            let rs2 = if spec.imm == u32::MAX { 3 } else { spec.imm } << 20;
            let word = funct7 << 25 | rs2 | 2 << 15 | funct3 << 12 | 1 << 7 | spec.opcode;
            match decode(word) {
                Ok(d) => assert_eq!(d.op, spec.op, "{} decoded as {:?}", spec.mnemonic, d.op),
                Err(e) => panic!("{} did not decode: {e:?}", spec.mnemonic),
            }
            assert!(disassemble(word).starts_with(spec.mnemonic), "{}", disassemble(word));
        }
    }

    #[test]
    fn immediates_sign_extend() {
        // addi x1, x0, -1
        let d = decode(0xfff0_0093).unwrap();
        assert_eq!(d.imm, 0xffff_ffff);
        // lui x1, 0x80000
        let d = decode(0x8000_00b7).unwrap();
        assert_eq!(d.imm, 0x8000_0000);
    }

    #[test]
    fn an_unknown_word_traps() {
        assert_eq!(decode(0x0000_0000), Err(Trap::Illegal(0)));
    }

    /// The same program the hardware's ROM carries: `Hi\n` to the console, then a store to the
    /// exit device. Console and exit are at 0x1000 and 0x2000 here; the addresses do not matter
    /// to the ISS, only that the bytes arrive.
    #[test]
    fn the_first_program_prints_and_exits() {
        let program = [
            lui(1, 0x00001),     // x1 = 0x1000, the console
            addi(2, 0, 'H' as i32),
            sb(2, 1, 0),
            addi(2, 0, 'i' as i32),
            sb(2, 1, 0),
            addi(2, 0, '\n' as i32),
            sb(2, 1, 0),
            lui(1, 0x00002),     // x1 = 0x2000, the exit device
            sb(0, 1, 0),
            beq(0, 0, 0),        // spin
        ];
        let mut ram = Ram::new(0x4000);
        ram.load(&program);
        let mut cpu = Cpu::new();
        for _ in 0..100 {
            let _ = cpu.step(&mut ram);
        }
        assert_eq!(ram.out, b"Hi\n");
        assert_eq!(cpu.pc, 36, "spinning on the last instruction");
        assert_eq!(cpu.regs[0], 0, "x0 stays zero");
    }

    #[test]
    fn arithmetic_and_branches() {
        let program = [
            addi(1, 0, 10),
            addi(2, 1, -3),
            addi(3, 2, 0),       // x3 = 7
            beq(2, 3, 8),        // taken: skip the next instruction
            addi(4, 0, 99),      // should not run
            addi(4, 0, 42),
        ];
        let mut ram = Ram::new(0x1000);
        ram.load(&program);
        let mut cpu = Cpu::new();
        for _ in 0..5 {
            cpu.step(&mut ram).unwrap();
        }
        assert_eq!(cpu.regs[3], 7);
        assert_eq!(cpu.regs[4], 42, "the branch skipped the 99 and landed on the 42");
    }

    #[test]
    fn misaligned_accesses_trap() {
        let program = [addi(1, 0, 2), 0x0000_a103 /* lw x2, 0(x1) */];
        let mut ram = Ram::new(0x1000);
        ram.load(&program);
        let mut cpu = Cpu::new();
        cpu.step(&mut ram).unwrap();
        assert_eq!(cpu.step(&mut ram), Err(Trap::LoadMisaligned(2)));
    }
}
