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
    /// The row's mnemonic, carried along so a trace never has to search the table.
    pub mnemonic: &'static str,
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

/// One opcode: its format, and every instruction that shares it.
///
/// The format is a property of the opcode, not of the instruction, so it is written once per
/// class instead of once per row. Adding an extension means adding a class, or a row to one.
pub struct Class {
    pub opcode: u32,
    pub format: Format,
    pub rows: &'static [Row],
}

/// One instruction: what tells it apart inside its class, and what it does.
///
/// The `Option` fields are the discriminator: `None` where the format has no such field.
/// That is what makes `lui` one word and `srai` two, without a sentinel in the data.
pub struct Row {
    pub op: Op,
    pub mnemonic: &'static str,
    pub funct3: Option<u32>,
    pub funct7: Option<u32>,
    /// The immediate field has to equal this. Only the privileged instructions need it,
    /// and it is the field `csrrw` will spend on its CSR number.
    pub imm: Option<u32>,
}

impl Class {
    pub const fn new(opcode: u32, format: Format, rows: &'static [Row]) -> Class {
        Class {
            opcode,
            format,
            rows,
        }
    }
}

/// The opcode alone decides: U, J, and anything with a single encoding.
pub const fn plain(op: Op, mnemonic: &'static str) -> Row {
    Row {
        op,
        mnemonic,
        funct3: None,
        funct7: None,
        imm: None,
    }
}

/// `funct3` decides: loads, stores, branches, ALU-immediate.
pub const fn f3(op: Op, mnemonic: &'static str, funct3: u32) -> Row {
    Row {
        op,
        mnemonic,
        funct3: Some(funct3),
        funct7: None,
        imm: None,
    }
}

/// `funct3` and `funct7` decide: R-type, and the shifts.
pub const fn f7(op: Op, mnemonic: &'static str, funct3: u32, funct7: u32) -> Row {
    Row {
        op,
        mnemonic,
        funct3: Some(funct3),
        funct7: Some(funct7),
        imm: None,
    }
}

/// The immediate field decides too: `ecall`, `ebreak`, and the privileged instructions that
/// share their opcode with the CSR instructions.
pub const fn imm(op: Op, mnemonic: &'static str, funct3: u32, funct7: u32, imm: u32) -> Row {
    Row {
        op,
        mnemonic,
        funct3: Some(funct3),
        funct7: Some(funct7),
        imm: Some(imm),
    }
}

/// Every RV32I instruction, once per opcode class.
///
/// Reading it: one line per class (opcode, format, rows), one line per instruction. Adding an
/// extension is a row here — the decoder is a search over this data and never changes. M1's
/// Zicsr and the privileged returns land in the `0b1110011` class beside `ecall`, because that
/// is the opcode the ISA gives them.
pub const RV32I: &[Class] = &[
    Class::new(0b0110111, Format::U, &[plain(Op::Lui, "lui")]),
    Class::new(0b0010111, Format::U, &[plain(Op::Auipc, "auipc")]),
    Class::new(0b1101111, Format::J, &[plain(Op::Jal, "jal")]),
    Class::new(0b1100111, Format::I, &[f3(Op::Jalr, "jalr", 0)]),
    Class::new(
        0b1100011,
        Format::B,
        &[
            f3(Op::Beq, "beq", 0),
            f3(Op::Bne, "bne", 1),
            f3(Op::Blt, "blt", 4),
            f3(Op::Bge, "bge", 5),
            f3(Op::Bltu, "bltu", 6),
            f3(Op::Bgeu, "bgeu", 7),
        ],
    ),
    Class::new(
        0b0000011,
        Format::I,
        &[
            f3(Op::Lb, "lb", 0),
            f3(Op::Lh, "lh", 1),
            f3(Op::Lw, "lw", 2),
            f3(Op::Lbu, "lbu", 4),
            f3(Op::Lhu, "lhu", 5),
        ],
    ),
    Class::new(
        0b0100011,
        Format::S,
        &[
            f3(Op::Sb, "sb", 0),
            f3(Op::Sh, "sh", 1),
            f3(Op::Sw, "sw", 2),
        ],
    ),
    Class::new(
        0b0010011,
        Format::I,
        &[
            f3(Op::Addi, "addi", 0),
            f3(Op::Slti, "slti", 2),
            f3(Op::Sltiu, "sltiu", 3),
            f3(Op::Xori, "xori", 4),
            f3(Op::Ori, "ori", 6),
            f3(Op::Andi, "andi", 7),
            f7(Op::Slli, "slli", 1, 0b0000000),
            f7(Op::Srli, "srli", 5, 0b0000000),
            f7(Op::Srai, "srai", 5, 0b0100000),
        ],
    ),
    Class::new(
        0b0110011,
        Format::R,
        &[
            f7(Op::Add, "add", 0, 0b0000000),
            f7(Op::Sub, "sub", 0, 0b0100000),
            f7(Op::Sll, "sll", 1, 0b0000000),
            f7(Op::Slt, "slt", 2, 0b0000000),
            f7(Op::Sltu, "sltu", 3, 0b0000000),
            f7(Op::Xor, "xor", 4, 0b0000000),
            f7(Op::Srl, "srl", 5, 0b0000000),
            f7(Op::Sra, "sra", 5, 0b0100000),
            f7(Op::Or, "or", 6, 0b0000000),
            f7(Op::And, "and", 7, 0b0000000),
        ],
    ),
    Class::new(0b0001111, Format::I, &[f3(Op::Fence, "fence", 0)]),
    // The privileged opcode. Zicsr joins this class in M1:
    //   f3(Op::Csrrw, "csrrw", 1), f3(Op::Csrrs, "csrrs", 2), f3(Op::Csrrc, "csrrc", 3),
    //   f3(Op::Csrrwi, "csrrwi", 5), f3(Op::Csrrsi, "csrrsi", 6), f3(Op::Csrrci, "csrrci", 7),
    //   imm(Op::Mret, "mret", 0, 0b0011000, 2), imm(Op::Wfi, "wfi", 0, 0b0001000, 5),
    Class::new(
        0b1110011,
        Format::I,
        &[
            imm(Op::Ecall, "ecall", 0, 0b0000000, 0),
            imm(Op::Ebreak, "ebreak", 0, 0b0000000, 1),
        ],
    ),
];

/// How many instructions the table holds, without walking it by hand.
pub fn count() -> usize {
    RV32I.iter().map(|class| class.rows.len()).sum()
}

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

/// Decode one word against a table. Unrecognised encodings are an illegal instruction trap.
///
/// The table is a parameter so an extension can be decoded — or a test can decode a smaller
/// world — without the decoder knowing about either.
pub fn decode_in(table: &[Class], word: u32) -> Result<Decoded, Trap> {
    let opcode = word & 0x7f;
    let funct3 = (word >> 12) & 0x7;
    let funct7 = word >> 25;
    // The immediate field, for the instructions told apart by it.
    let imm_field = (word >> 20) & 0x1f;

    for class in table {
        if class.opcode != opcode {
            continue;
        }
        for row in class.rows {
            if row.funct3.is_some_and(|want| want != funct3) {
                continue;
            }
            if row.funct7.is_some_and(|want| want != funct7) {
                continue;
            }
            if row.imm.is_some_and(|want| want != imm_field) {
                continue;
            }
            return Ok(Decoded {
                op: row.op,
                mnemonic: row.mnemonic,
                rd: ((word >> 7) & 0x1f) as u8,
                rs1: ((word >> 15) & 0x1f) as u8,
                rs2: ((word >> 20) & 0x1f) as u8,
                imm: immediate(class.format, word),
            });
        }
    }
    Err(Trap::Illegal(word))
}

/// Decode against the base integer set.
pub fn decode(word: u32) -> Result<Decoded, Trap> {
    decode_in(RV32I, word)
}

/// The immediate, sign-extended, laid out as the class's format says.
fn immediate(format: Format, word: u32) -> u32 {
    match format {
        Format::R => 0,
        Format::I => imm_i(word),
        Format::S => imm_s(word),
        Format::B => imm_b(word),
        Format::U => imm_u(word),
        Format::J => imm_j(word),
    }
}
/// A disassembly, for traces and tests. Wrong is better than silent, so unknown words say so.
pub fn disassemble(word: u32) -> String {
    match decode(word) {
        Ok(d) => {
            let name = d.mnemonic;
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
                Op::Add
                | Op::Sub
                | Op::Sll
                | Op::Slt
                | Op::Sltu
                | Op::Xor
                | Op::Srl
                | Op::Sra
                | Op::Or
                | Op::And => format!("{name} x{}, x{}, x{}", d.rd, d.rs1, d.rs2),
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
        Cpu {
            regs: [0; 32],
            pc: 0,
            retired: 0,
        }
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
            Ram {
                bytes: vec![0; size],
                out: Vec::new(),
            }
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
        assert_eq!(count(), 40, "RV32I is 40 instructions");
    }

    /// Every row decodes to itself, from a word built out of that row's own discriminators.
    ///
    /// This is the test that keeps the table honest: a wrong funct3, a missing funct7 or a
    /// forgotten immediate shows up as a row that cannot find itself.
    #[test]
    fn every_row_decodes_to_itself() {
        for class in RV32I {
            for row in class.rows {
                let funct7 = row.funct7.unwrap_or(0);
                let funct3 = row.funct3.unwrap_or(0);
                let rs2 = row.imm.unwrap_or(3);
                let word =
                    funct7 << 25 | rs2 << 20 | 2 << 15 | funct3 << 12 | 1 << 7 | class.opcode;
                let d = decode(word)
                    .unwrap_or_else(|e| panic!("{} did not decode: {e:?}", row.mnemonic));
                assert_eq!(d.op, row.op, "{} decoded as {:?}", row.mnemonic, d.op);
                assert!(
                    disassemble(word).starts_with(row.mnemonic),
                    "{}",
                    disassemble(word)
                );
            }
        }
    }

    /// Adding an extension is data, not code: a new class decodes with the decoder as it is.
    ///
    /// The rows here are the shape M1 will add — the CSR instructions live in the same opcode
    /// class as `ecall`, which is exactly why they cannot be bolted on as a separate table.
    #[test]
    fn a_new_class_needs_no_decoder_change() {
        static EXTENDED: &[Class] = &[
            Class::new(
                0b0010011,
                Format::I,
                &[f3(Op::Addi, "addi", 0), f3(Op::Xori, "xori", 4)],
            ),
            Class::new(
                0b1110011,
                Format::I,
                &[
                    imm(Op::Ecall, "ecall", 0, 0b0000000, 0),
                    imm(Op::Ebreak, "ebreak", 0, 0b0000000, 1),
                    // What Zicsr adds, in one line each, once Op grows the variants.
                    f7(Op::Fence, "csrrw", 1, 0b0000000),
                    imm(Op::Ecall, "mret", 0, 0b0011000, 2),
                ],
            ),
        ];

        // A word this table knows and the default one does not.
        let mret = 0b0011000 << 25 | 2 << 20 | 0b1110011;
        assert_eq!(
            decode(mret),
            Err(Trap::Illegal(mret)),
            "base RV32I has no mret"
        );
        let d = decode_in(EXTENDED, mret).expect("the extended table knows it");
        assert_eq!(d.mnemonic, "mret");

        // And the class it lives in still decodes its neighbours.
        let csrrw = 1 << 12 | 0b1110011;
        assert_eq!(decode_in(EXTENDED, csrrw).unwrap().mnemonic, "csrrw");
        assert_eq!(
            decode(csrrw),
            Err(Trap::Illegal(csrrw)),
            "and neither does the base set"
        );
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
            lui(1, 0x00001), // x1 = 0x1000, the console
            addi(2, 0, 'H' as i32),
            sb(2, 1, 0),
            addi(2, 0, 'i' as i32),
            sb(2, 1, 0),
            addi(2, 0, '\n' as i32),
            sb(2, 1, 0),
            lui(1, 0x00002), // x1 = 0x2000, the exit device
            sb(0, 1, 0),
            beq(0, 0, 0), // spin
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
            addi(3, 2, 0),  // x3 = 7
            beq(2, 3, 8),   // taken: skip the next instruction
            addi(4, 0, 99), // should not run
            addi(4, 0, 42),
        ];
        let mut ram = Ram::new(0x1000);
        ram.load(&program);
        let mut cpu = Cpu::new();
        for _ in 0..5 {
            cpu.step(&mut ram).unwrap();
        }
        assert_eq!(cpu.regs[3], 7);
        assert_eq!(
            cpu.regs[4], 42,
            "the branch skipped the 99 and landed on the 42"
        );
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
