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

// region: families
// Instruction families.
//
// The ISA is a small number of families with a handful of members each, and the RISC-V manual is
// organised that way: `Branch::{Eq, Ne, Lt, Ge, Ltu, Geu}` is one paragraph. Keeping that shape
// means a `match` mirrors the manual, and a new member is a compile error at every place that
// has to handle it.
//
// Every family knows the spelling its members have. Those literals are written once, inside the
// family, in Rust's own case — and the table never repeats them.

/// `lui`, `auipc`: the U-format family, immediate in the top twenty bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Upper {
    Lui,
    Auipc,
}

/// `jal`, `jalr`: the two ways to write the program counter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Jump {
    Jal,
    Jalr,
}

/// The six conditional branches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Branch {
    Eq,
    Ne,
    Lt,
    Ge,
    Ltu,
    Geu,
}

/// The five integer loads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Load {
    B,
    H,
    W,
    Bu,
    Hu,
}

/// The three integer stores.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Store {
    B,
    H,
    W,
}

/// Register-immediate arithmetic, including the three shifts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AluImm {
    Add,
    Slt,
    Sltu,
    Xor,
    Or,
    And,
    Sll,
    Srl,
    Sra,
}

/// Register-register arithmetic, including the three shifts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alu {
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
}

/// What remains: a hint, and the two environment calls.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Misc {
    Fence,
    Ecall,
    Ebreak,
}

impl Upper {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Upper::Lui => "lui",
            Upper::Auipc => "auipc",
        }
    }
}

impl Jump {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Jump::Jal => "jal",
            Jump::Jalr => "jalr",
        }
    }
}

impl Branch {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Branch::Eq => "beq",
            Branch::Ne => "bne",
            Branch::Lt => "blt",
            Branch::Ge => "bge",
            Branch::Ltu => "bltu",
            Branch::Geu => "bgeu",
        }
    }
}

impl Load {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Load::B => "lb",
            Load::H => "lh",
            Load::W => "lw",
            Load::Bu => "lbu",
            Load::Hu => "lhu",
        }
    }
}

impl Store {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Store::B => "sb",
            Store::H => "sh",
            Store::W => "sw",
        }
    }
}

impl AluImm {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            AluImm::Add => "addi",
            AluImm::Slt => "slti",
            AluImm::Sltu => "sltiu",
            AluImm::Xor => "xori",
            AluImm::Or => "ori",
            AluImm::And => "andi",
            AluImm::Sll => "slli",
            AluImm::Srl => "srli",
            AluImm::Sra => "srai",
        }
    }
}

impl Alu {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Alu::Add => "add",
            Alu::Sub => "sub",
            Alu::Sll => "sll",
            Alu::Slt => "slt",
            Alu::Sltu => "sltu",
            Alu::Xor => "xor",
            Alu::Srl => "srl",
            Alu::Sra => "sra",
            Alu::Or => "or",
            Alu::And => "and",
        }
    }
}

impl Misc {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Misc::Fence => "fence",
            Misc::Ecall => "ecall",
            Misc::Ebreak => "ebreak",
        }
    }
}

/// Any instruction: the row tag, so a table stays one const array of one type.
///
/// The wrapper is the price of that const array, and it earns it: `Op::Branch(Branch::Eq)` says
/// which family the instruction belongs to at every call site that names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Upper(Upper),
    Jump(Jump),
    Branch(Branch),
    Load(Load),
    Store(Store),
    AluImm(AluImm),
    Alu(Alu),
    Misc(Misc),
}

impl Op {
    /// The mnemonic, as a `const fn` so a compile-time check can name an instruction. Each family
    /// supplies its own members' spellings, so nothing is written twice.
    pub const fn name(self) -> &'static str {
        match self {
            Op::Upper(k) => k.name(),
            Op::Jump(k) => k.name(),
            Op::Branch(k) => k.name(),
            Op::Load(k) => k.name(),
            Op::Store(k) => k.name(),
            Op::AluImm(k) => k.name(),
            Op::Alu(k) => k.name(),
            Op::Misc(k) => k.name(),
        }
    }
}

impl core::fmt::Display for Op {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.name())
    }
}
// endregion: families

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

/// One opcode: its format, and every instruction that shares it.
///
/// The format is a property of the opcode, not of the instruction, so it is written once per
/// class instead of once per row. Adding an extension means adding a class, or a row to one.
/// `Copy` so a const fn can read a row out of the table; the rows are plain data.
#[derive(Clone, Copy)]
pub struct Class {
    pub opcode: u32,
    pub format: Format,
    pub rows: &'static [Row],
}

/// One instruction: what tells it apart inside its class, and what it does.
///
/// The `Option` fields are the discriminator: `None` where the format has no such field.
/// That is what makes `lui` one word and `srai` two, without a sentinel in the data.
#[derive(Clone, Copy)]
pub struct Row {
    pub op: Op,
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
pub const fn plain(op: Op) -> Row {
    Row {
        op,
        funct3: None,
        funct7: None,
        imm: None,
    }
}

/// `funct3` decides: loads, stores, branches, ALU-immediate.
pub const fn f3(op: Op, funct3: u32) -> Row {
    Row {
        op,
        funct3: Some(funct3),
        funct7: None,
        imm: None,
    }
}

/// `funct3` and `funct7` decide: R-type, and the shifts.
pub const fn f7(op: Op, funct3: u32, funct7: u32) -> Row {
    Row {
        op,
        funct3: Some(funct3),
        funct7: Some(funct7),
        imm: None,
    }
}

/// The immediate field decides too: `ecall`, `ebreak`, and the privileged instructions that
/// share their opcode with the CSR instructions.
pub const fn imm(op: Op, funct3: u32, funct7: u32, imm: u32) -> Row {
    Row {
        op,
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
// region: table
pub const RV32I: &[Class] = &[
    Class::new(0b0110111, Format::U, &[plain(Op::Upper(Upper::Lui))]),
    Class::new(0b0010111, Format::U, &[plain(Op::Upper(Upper::Auipc))]),
    Class::new(0b1101111, Format::J, &[plain(Op::Jump(Jump::Jal))]),
    Class::new(0b1100111, Format::I, &[f3(Op::Jump(Jump::Jalr), 0)]),
    Class::new(
        0b1100011,
        Format::B,
        &[
            f3(Op::Branch(Branch::Eq), 0),
            f3(Op::Branch(Branch::Ne), 1),
            f3(Op::Branch(Branch::Lt), 4),
            f3(Op::Branch(Branch::Ge), 5),
            f3(Op::Branch(Branch::Ltu), 6),
            f3(Op::Branch(Branch::Geu), 7),
        ],
    ),
    Class::new(
        0b0000011,
        Format::I,
        &[
            f3(Op::Load(Load::B), 0),
            f3(Op::Load(Load::H), 1),
            f3(Op::Load(Load::W), 2),
            f3(Op::Load(Load::Bu), 4),
            f3(Op::Load(Load::Hu), 5),
        ],
    ),
    Class::new(
        0b0100011,
        Format::S,
        &[
            f3(Op::Store(Store::B), 0),
            f3(Op::Store(Store::H), 1),
            f3(Op::Store(Store::W), 2),
        ],
    ),
    Class::new(
        0b0010011,
        Format::I,
        &[
            f3(Op::AluImm(AluImm::Add), 0),
            f3(Op::AluImm(AluImm::Slt), 2),
            f3(Op::AluImm(AluImm::Sltu), 3),
            f3(Op::AluImm(AluImm::Xor), 4),
            f3(Op::AluImm(AluImm::Or), 6),
            f3(Op::AluImm(AluImm::And), 7),
            f7(Op::AluImm(AluImm::Sll), 1, 0b0000000),
            f7(Op::AluImm(AluImm::Srl), 5, 0b0000000),
            f7(Op::AluImm(AluImm::Sra), 5, 0b0100000),
        ],
    ),
    Class::new(
        0b0110011,
        Format::R,
        &[
            f7(Op::Alu(Alu::Add), 0, 0b0000000),
            f7(Op::Alu(Alu::Sub), 0, 0b0100000),
            f7(Op::Alu(Alu::Sll), 1, 0b0000000),
            f7(Op::Alu(Alu::Slt), 2, 0b0000000),
            f7(Op::Alu(Alu::Sltu), 3, 0b0000000),
            f7(Op::Alu(Alu::Xor), 4, 0b0000000),
            f7(Op::Alu(Alu::Srl), 5, 0b0000000),
            f7(Op::Alu(Alu::Sra), 5, 0b0100000),
            f7(Op::Alu(Alu::Or), 6, 0b0000000),
            f7(Op::Alu(Alu::And), 7, 0b0000000),
        ],
    ),
    Class::new(0b0001111, Format::I, &[f3(Op::Misc(Misc::Fence), 0)]),
    // The privileged opcode. Zicsr joins this class in M1:
    //   f3(Op::csrrw, 1), f3(Op::csrrs, 2), f3(Op::csrrc, 3),
    //   f3(Op::csrrwi, 5), f3(Op::csrrsi, 6), f3(Op::csrrci, 7),
    //   imm(Op::mret, 0, 0b0011000, 2), imm(Op::wfi, 0, 0b0001000, 5),
    Class::new(
        0b1110011,
        Format::I,
        &[
            imm(Op::Misc(Misc::Ecall), 0, 0b0000000, 0),
            imm(Op::Misc(Misc::Ebreak), 0, 0b0000000, 1),
        ],
    ),
];
// endregion: table

/// How many instructions the table holds, without walking it by hand.
pub fn count() -> usize {
    RV32I.iter().map(|class| class.rows.len()).sum()
}

/// Sign-extend the low `bits` of `value`.
const fn sext(value: u32, bits: u32) -> u32 {
    let shift = 32 - bits;
    (((value << shift) as i32) >> shift) as u32
}

const fn imm_i(w: u32) -> u32 {
    sext(w >> 20, 12)
}

const fn imm_s(w: u32) -> u32 {
    sext(((w >> 25) << 5) | ((w >> 7) & 0x1f), 12)
}

const fn imm_b(w: u32) -> u32 {
    let hi = ((w >> 31) & 1) << 12;
    let mid = ((w >> 7) & 1) << 11;
    let lo = ((w >> 25) & 0x3f) << 5;
    let low = ((w >> 8) & 0xf) << 1;
    sext(hi | mid | lo | low, 13)
}

const fn imm_u(w: u32) -> u32 {
    w & 0xffff_f000
}

const fn imm_j(w: u32) -> u32 {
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
pub const fn decode_in(table: &[Class], word: u32) -> Result<Decoded, Trap> {
    let opcode = word & 0x7f;
    let funct3 = (word >> 12) & 0x7;
    let funct7 = word >> 25;
    // The immediate field, for the instructions told apart by it.
    let imm_field = (word >> 20) & 0x1f;

    // `for` is not const, so the search is a while over indices. Same algorithm.
    let mut c = 0;
    while c < table.len() {
        let class = table[c];
        if class.opcode == opcode {
            let mut r = 0;
            while r < class.rows.len() {
                let row = class.rows[r];
                if matches_opt(row.funct3, funct3)
                    && matches_opt(row.funct7, funct7)
                    && matches_opt(row.imm, imm_field)
                {
                    return Ok(Decoded {
                        op: row.op,
                        rd: ((word >> 7) & 0x1f) as u8,
                        rs1: ((word >> 15) & 0x1f) as u8,
                        rs2: ((word >> 20) & 0x1f) as u8,
                        imm: immediate(class.format, word),
                    });
                }
                r += 1;
            }
        }
        c += 1;
    }
    Err(Trap::Illegal(word))
}

/// Decode against the base integer set.
pub const fn decode(word: u32) -> Result<Decoded, Trap> {
    decode_in(RV32I, word)
}

/// `None` matches anything; `Some(want)` matches only that value. `Option::is_some_and` is not
/// const, and this is the whole of its job.
const fn matches_opt(got: Option<u32>, want: u32) -> bool {
    match got {
        None => true,
        Some(w) => w == want,
    }
}

/// The immediate, sign-extended, laid out as the class\'s format says.
const fn immediate(format: Format, word: u32) -> u32 {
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
            let name = d.op.name();
            match d.op {
                Op::Upper(Upper::Lui) | Op::Upper(Upper::Auipc) => {
                    format!("{name} x{}, {:#x}", d.rd, d.imm >> 12)
                }
                Op::Jump(Jump::Jal) => format!("{name} x{}, {}", d.rd, d.imm as i32),
                Op::Jump(Jump::Jalr) => format!("{name} x{}, {}(x{})", d.rd, d.imm as i32, d.rs1),
                Op::Branch(Branch::Eq)
                | Op::Branch(Branch::Ne)
                | Op::Branch(Branch::Lt)
                | Op::Branch(Branch::Ge)
                | Op::Branch(Branch::Ltu)
                | Op::Branch(Branch::Geu) => {
                    format!("{name} x{}, x{}, {}", d.rs1, d.rs2, d.imm as i32)
                }
                Op::Load(Load::B)
                | Op::Load(Load::H)
                | Op::Load(Load::W)
                | Op::Load(Load::Bu)
                | Op::Load(Load::Hu) => {
                    format!("{name} x{}, {}(x{})", d.rd, d.imm as i32, d.rs1)
                }
                Op::Store(Store::B) | Op::Store(Store::H) | Op::Store(Store::W) => {
                    format!("{name} x{}, {}(x{})", d.rs2, d.imm as i32, d.rs1)
                }
                Op::AluImm(AluImm::Add)
                | Op::AluImm(AluImm::Slt)
                | Op::AluImm(AluImm::Sltu)
                | Op::AluImm(AluImm::Xor)
                | Op::AluImm(AluImm::Or)
                | Op::AluImm(AluImm::And) => {
                    format!("{name} x{}, x{}, {}", d.rd, d.rs1, d.imm as i32)
                }
                Op::AluImm(AluImm::Sll) | Op::AluImm(AluImm::Srl) | Op::AluImm(AluImm::Sra) => {
                    format!("{name} x{}, x{}, {}", d.rd, d.rs1, d.imm & 0x1f)
                }
                Op::Alu(Alu::Add)
                | Op::Alu(Alu::Sub)
                | Op::Alu(Alu::Sll)
                | Op::Alu(Alu::Slt)
                | Op::Alu(Alu::Sltu)
                | Op::Alu(Alu::Xor)
                | Op::Alu(Alu::Srl)
                | Op::Alu(Alu::Sra)
                | Op::Alu(Alu::Or)
                | Op::Alu(Alu::And) => format!("{name} x{}, x{}, x{}", d.rd, d.rs1, d.rs2),
                Op::Misc(Misc::Fence) | Op::Misc(Misc::Ecall) | Op::Misc(Misc::Ebreak) => {
                    name.to_string()
                }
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

        // One arm per family, then one per member. The initialiser arms read like the manual:
        // the family says what kind of thing happens, the member says which.
        match d.op {
            Op::Upper(k) => {
                let value = match k {
                    Upper::Lui => d.imm,
                    Upper::Auipc => self.pc.wrapping_add(d.imm),
                };
                self.set(d.rd, value);
            }
            Op::Jump(k) => {
                let target = match k {
                    Jump::Jal => self.pc.wrapping_add(d.imm),
                    Jump::Jalr => a.wrapping_add(d.imm) & !1,
                };
                self.set(d.rd, next);
                next = target;
            }
            Op::Branch(k) => {
                let taken = match k {
                    Branch::Eq => a == b,
                    Branch::Ne => a != b,
                    Branch::Lt => (a as i32) < (b as i32),
                    Branch::Ge => (a as i32) >= (b as i32),
                    Branch::Ltu => a < b,
                    Branch::Geu => a >= b,
                };
                if taken {
                    next = self.pc.wrapping_add(d.imm);
                }
            }
            Op::Load(k) => {
                let addr = a.wrapping_add(d.imm);
                // Width and sign belong to the member, and so does the alignment it requires.
                let value = match k {
                    Load::B => sext(bus.read8(addr), 8),
                    Load::Bu => bus.read8(addr) & 0xff,
                    Load::H | Load::Hu => {
                        if addr & 1 != 0 {
                            return Err(Trap::LoadMisaligned(addr));
                        }
                        let half = bus.read16(addr);
                        match k {
                            Load::H => sext(half, 16),
                            _ => half & 0xffff,
                        }
                    }
                    Load::W => {
                        if addr & 3 != 0 {
                            return Err(Trap::LoadMisaligned(addr));
                        }
                        bus.read32(addr)
                    }
                };
                self.set(d.rd, value);
            }
            Op::Store(k) => {
                let addr = a.wrapping_add(d.imm);
                match k {
                    Store::B => bus.write8(addr, b & 0xff),
                    Store::H => {
                        if addr & 1 != 0 {
                            return Err(Trap::StoreMisaligned(addr));
                        }
                        bus.write16(addr, b & 0xffff);
                    }
                    Store::W => {
                        if addr & 3 != 0 {
                            return Err(Trap::StoreMisaligned(addr));
                        }
                        bus.write32(addr, b);
                    }
                }
            }
            Op::AluImm(k) => {
                let value = match k {
                    AluImm::Add => a.wrapping_add(d.imm),
                    AluImm::Slt => ((a as i32) < (d.imm as i32)) as u32,
                    AluImm::Sltu => (a < d.imm) as u32,
                    AluImm::Xor => a ^ d.imm,
                    AluImm::Or => a | d.imm,
                    AluImm::And => a & d.imm,
                    AluImm::Sll => a << (d.imm & 0x1f),
                    AluImm::Srl => a >> (d.imm & 0x1f),
                    AluImm::Sra => ((a as i32) >> (d.imm & 0x1f)) as u32,
                };
                self.set(d.rd, value);
            }
            Op::Alu(k) => {
                let value = match k {
                    Alu::Add => a.wrapping_add(b),
                    Alu::Sub => a.wrapping_sub(b),
                    Alu::Sll => a << (b & 0x1f),
                    Alu::Slt => ((a as i32) < (b as i32)) as u32,
                    Alu::Sltu => (a < b) as u32,
                    Alu::Xor => a ^ b,
                    Alu::Srl => a >> (b & 0x1f),
                    Alu::Sra => ((a as i32) >> (b & 0x1f)) as u32,
                    Alu::Or => a | b,
                    Alu::And => a & b,
                };
                self.set(d.rd, value);
            }
            Op::Misc(k) => match k {
                Misc::Fence => {}
                Misc::Ecall => return Err(Trap::Ecall),
                Misc::Ebreak => return Err(Trap::Ebreak),
            },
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
                    .unwrap_or_else(|e| panic!("{} did not decode: {e:?}", row.op.name()));
                assert_eq!(d.op, row.op, "{} decoded as {:?}", row.op.name(), d.op);
                assert!(
                    disassemble(word).starts_with(row.op.name()),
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
    fn the_decoder_is_the_table() {
        // A table with one branch in it. Nothing in the decoder knows `beq` exists, so the
        // same call decodes it here and rejects `bne` — which is the whole extension story:
        // M1 adds rows and `Op` variants, not decoder code.
        static ONE_BRANCH: &[Class] = &[Class::new(
            0b1100011,
            Format::B,
            &[f3(Op::Branch(Branch::Eq), 0)],
        )];

        // The unit structs own the names `beq` and `bne`, so the words are `w_beq`, `w_bne`.
        let w_beq = 0b1100011;
        let w_bne = 1 << 12 | 0b1100011;

        assert_eq!(decode(w_beq).unwrap().op.name(), "beq");
        assert_eq!(decode(w_bne).unwrap().op.name(), "bne");
        assert_eq!(decode_in(ONE_BRANCH, w_beq).unwrap().op.name(), "beq");
        assert_eq!(
            decode_in(ONE_BRANCH, w_bne),
            Err(Trap::Illegal(w_bne)),
            "a table without bne does not know it"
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

#[cfg(test)]
mod compile_time {
    use super::*;

    /// The decoder runs at compile time, so a table can be checked where it is written and a
    /// generated file can name its instructions without waiting for a run.
    const BEQ_WORD: u32 = 0b1100011;
    const DECODED: Decoded = match decode(BEQ_WORD) {
        Ok(d) => d,
        Err(_) => panic!("beq does not decode"),
    };
    const BEQ_NAME: &str = DECODED.op.name();

    #[test]
    fn the_decoder_is_const() {
        assert_eq!(BEQ_NAME, "beq");
        assert_eq!(DECODED.imm, 0);

        // And a bad word is a compile-time answer too, not a runtime surprise.
        const BAD: Result<Decoded, Trap> = decode(0);
        assert!(BAD.is_err());
    }
}
