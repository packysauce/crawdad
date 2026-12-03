//! RV32IMAC as data: encodings, a decoder, a disassembler, and an instruction-set simulator.
//!
//! One table describes the instructions, and everything else reads it: the decoder, the
//! disassembler, and the Spade decode the hardware uses. The simulator is the reference the
//! hardware is diffed against, so it is written to be obviously correct rather than fast.
//!
//! Zicsr and A are rows in that table. C is not: a compressed halfword is a shuffle of the
//! arguments of an instruction the table already has, so `expand` turns it into an `Instr` and
//! the rest of the crate never learns that sixteen-bit instructions exist. Each extension's
//! reason is recorded in docs/CPU.md.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

// `disassemble` returns a `String`, which needs an allocator. It is the crate's only text path
// and it is behind `std`, so a kernel that links this crate for its types does not link `alloc`
// with it. Everything else here — the tables, the decoder, the ALU, the simulator — is `core`.
#[cfg(feature = "std")]
extern crate alloc;

pub mod asm;
pub mod op;
pub mod pmp;
pub mod word;

#[cfg(feature = "std")]
use alloc::format;
#[cfg(feature = "std")]
use alloc::string::{String, ToString};

/// The width the crate is instantiated at.
///
/// One line, and it is the only place a width is written down: `Xlen`, the shift mask, the
/// register file and the bus are all this type. An instruction encoding is one word here, so
/// the decoder reads and writes it too.
pub type Word = u32;

/// One machine's shape: how wide its word is, and how wide its addresses are.
///
/// The second number defaults to the first, so a machine whose pointers are its words writes
/// `Riscv<32>` and one whose pointers are narrower writes `Riscv<64, 56>`. The number is a type
/// parameter rather than a bare const because a width is part of what a machine *is*: two boards
/// that differ only in width are two types, and a view that forgets which one it was given does
/// not compile.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Riscv<const WORD: u32, const ADDR: u32 = WORD>;

/// What a shape answers.
///
/// Consts rather than methods because the machine's derived numbers are computed in a `const`
/// context, and a trait method cannot be called from a `const fn` on stable. This is the one place
/// the widths are *stored*: a generic view cannot read a type parameter off a type, so it reads it
/// here instead of naming it a second time.
pub trait Shape {
    const WORD: u32;
    const ADDR: u32;
}

impl<const WORD: u32, const ADDR: u32> Shape for Riscv<WORD, ADDR> {
    const WORD: u32 = WORD;
    const ADDR: u32 = ADDR;
}

/// An address: the unit memory is numbered at.
///
/// The payload is wide enough for any machine this table can describe — a 56-bit physical
/// address is a `u64` with bits to spare — and how many bits a *particular* machine uses is the
/// machine's to declare. A word and an address are the same width on this machine and are still
/// not the same thing: one is what arithmetic runs at, the other is where memory is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
pub struct Addr(pub u64);

impl Addr {
    pub const ZERO: Addr = Addr(0);

    /// The address a word names. An RV32 pointer is a word that happens to be an address.
    pub const fn from_word(word: Word) -> Addr {
        Addr(word as u64)
    }

    /// The word an address fits in. Not the same as the address: a machine wider than its word
    /// loses the top bits here, which is why the conversion is written at each site.
    pub const fn word(self) -> Word {
        self.0 as Word
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    /// The next address after `n` bytes, wrapping the way an address register does.
    pub const fn add(self, n: Word) -> Addr {
        Addr::from_word(self.word().wrapping_add(n))
    }

    /// The same address aligned down to `bits` bytes, which is what a trap vector needs.
    pub const fn align_down(self, bits: Word) -> Addr {
        Addr::from_word(self.word() & !(bits - 1))
    }
}

impl From<Addr> for u64 {
    fn from(a: Addr) -> u64 {
        a.0
    }
}

impl core::ops::Sub for Addr {
    type Output = u32;

    /// The distance between two addresses, which is a size — the one thing a subtraction of two
    /// pointers is allowed to mean.
    fn sub(self, other: Addr) -> u32 {
        self.word().wrapping_sub(other.word())
    }
}

impl core::ops::Add<u32> for Addr {
    type Output = Addr;

    /// A byte offset from an address. Wraps in the word, like every other address sum.
    fn add(self, n: u32) -> Addr {
        Addr::from_word(self.word().wrapping_add(n))
    }
}

impl core::fmt::Display for Addr {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl core::fmt::LowerHex for Addr {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::LowerHex::fmt(&self.0, f)
    }
}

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
    /// `ld`: eight bytes. RV64 only — a thirty-two-bit register cannot hold the answer.
    D,
    /// `lwu`: four bytes, zero-extended to the word. RV64 only.
    Wu,
}

/// The three integer stores.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Store {
    B,
    H,
    W,
    /// `sd`: eight bytes. RV64 only.
    D,
}

/// Register-immediate arithmetic.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AluImm {
    Add,
    Slt,
    Sltu,
    Xor,
    Or,
    And,
    /// `addiw`: an add at thirty-two bits, sign-extended back to the word. RV64 only.
    Addw,
}

/// The three register-immediate shifts, whose immediate is a 5-bit amount rather than a
/// sign-extended value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shift {
    Sll,
    Srl,
    Sra,
    /// The word forms: a five-bit amount, and a thirty-two-bit result sign-extended. RV64 only.
    Sllw,
    Srlw,
    Sraw,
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
    /// The word forms, whose operation happens at thirty-two bits and whose answer is
    /// sign-extended to the word. RV64 only.
    Addw,
    Subw,
    Sllw,
    Srlw,
    Sraw,
}

/// The A extension: load-reserved, store-conditional, and the atomics.
///
/// A family because these are the only instructions that read *and* write memory, and because
/// `lr`/`sc` are a pair: a reservation is state, and `sc` succeeds only on the address it was
/// taken for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Amo {
    Lr,
    Sc,
    Swap,
    Add,
    Xor,
    And,
    Or,
    Min,
    Max,
    Minu,
    Maxu,
    /// The doubleword forms: the same operations on eight bytes. RV64 only.
    LrD,
    ScD,
    SwapD,
    AddD,
    XorD,
    AndD,
    OrD,
    MinD,
    MaxD,
    MinuD,
    MaxuD,
}

/// The M extension: multiply and divide.
///
/// A family of its own because the operands are the point — every member reads two registers and
/// writes one — and because the encodings are one funct7 with eight funct3 values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mul {
    Mul,
    Mulh,
    Mulhsu,
    Mulhu,
    Div,
    Divu,
    Rem,
    Remu,
    /// The word forms of the M extension, at thirty-two bits and sign-extended. RV64 only.
    Mulw,
    Divw,
    Divuw,
    Remw,
    Remuw,
}

/// The six CSR instructions. `i` on the end means the source is a five-bit immediate rather than
/// a register — the one place in RV32I where an operand can be either.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CsrOp {
    Rw,
    Rs,
    Rc,
    Rwi,
    Rsi,
    Rci,
}

/// What remains: a hint, the two environment calls, and the return from a trap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Misc {
    Fence,
    Ecall,
    Ebreak,
    Mret,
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
            Load::D => "ld",
            Load::Wu => "lwu",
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
            Store::D => "sd",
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
            AluImm::Addw => "addiw",
        }
    }
}

impl Shift {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Shift::Sll => "slli",
            Shift::Srl => "srli",
            Shift::Sra => "srai",
            Shift::Sllw => "slliw",
            Shift::Srlw => "srliw",
            Shift::Sraw => "sraiw",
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
            Alu::Addw => "addw",
            Alu::Subw => "subw",
            Alu::Sllw => "sllw",
            Alu::Srlw => "srlw",
            Alu::Sraw => "sraw",
        }
    }
}

impl Mul {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Mul::Mul => "mul",
            Mul::Mulh => "mulh",
            Mul::Mulhsu => "mulhsu",
            Mul::Mulhu => "mulhu",
            Mul::Div => "div",
            Mul::Divu => "divu",
            Mul::Rem => "rem",
            Mul::Remu => "remu",
            Mul::Mulw => "mulw",
            Mul::Divw => "divw",
            Mul::Divuw => "divuw",
            Mul::Remw => "remw",
            Mul::Remuw => "remuw",
        }
    }
}

impl CsrOp {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            CsrOp::Rw => "csrrw",
            CsrOp::Rs => "csrrs",
            CsrOp::Rc => "csrrc",
            CsrOp::Rwi => "csrrwi",
            CsrOp::Rsi => "csrrsi",
            CsrOp::Rci => "csrrci",
        }
    }

    /// The `i` forms take a `zimm` where the others take a register.
    pub const fn immediate(self) -> bool {
        matches!(self, CsrOp::Rwi | CsrOp::Rsi | CsrOp::Rci)
    }
}

/// A control and status register, by the address the encoding carries.
///
/// The set is the one this machine has. An address outside it is an illegal instruction, which is
/// how the missing CSRs stay missing instead of silently reading zero.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Csr {
    Mstatus,
    Mie,
    Mtvec,
    Mscratch,
    Mepc,
    Mcause,
    Mtval,
    Mip,
    Pmpcfg(pmp::CsrIndex<{ pmp::CONFIG_CSRS }>),
    Pmpaddr(pmp::CsrIndex<{ pmp::ENTRIES }>),
}

impl Csr {
    pub const fn address(self) -> Word {
        match self {
            Csr::Mstatus => 0x300,
            Csr::Mie => 0x304,
            Csr::Mtvec => 0x305,
            Csr::Mscratch => 0x340,
            Csr::Mepc => 0x341,
            Csr::Mcause => 0x342,
            Csr::Mtval => 0x343,
            Csr::Mip => 0x344,
            Csr::Pmpcfg(i) => pmp::CONFIG_BASE + i.get() as Word,
            Csr::Pmpaddr(i) => pmp::ADDRESS_BASE + i.get() as Word,
        }
    }

    pub const fn from_address(address: Word) -> Option<Csr> {
        match address {
            0x300 => Some(Csr::Mstatus),
            0x304 => Some(Csr::Mie),
            0x305 => Some(Csr::Mtvec),
            0x340 => Some(Csr::Mscratch),
            0x341 => Some(Csr::Mepc),
            0x342 => Some(Csr::Mcause),
            0x343 => Some(Csr::Mtval),
            0x344 => Some(Csr::Mip),
            x if x >= pmp::CONFIG_BASE && x < pmp::CONFIG_BASE + pmp::CONFIG_CSRS as Word => {
                match pmp::CsrIndex::new((address - pmp::CONFIG_BASE) as u8) {
                    Some(i) => Some(Csr::Pmpcfg(i)),
                    None => None,
                }
            }
            x if x >= pmp::ADDRESS_BASE && x < pmp::ADDRESS_BASE + pmp::ENTRIES as Word => {
                match pmp::CsrIndex::new((address - pmp::ADDRESS_BASE) as u8) {
                    Some(i) => Some(Csr::Pmpaddr(i)),
                    None => None,
                }
            }
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Csr::Mstatus => "mstatus",
            Csr::Mie => "mie",
            Csr::Mtvec => "mtvec",
            Csr::Mscratch => "mscratch",
            Csr::Mepc => "mepc",
            Csr::Mcause => "mcause",
            Csr::Mtval => "mtval",
            Csr::Mip => "mip",
            Csr::Pmpcfg(i) => ["pmpcfg0", "pmpcfg1", "pmpcfg2", "pmpcfg3"][i.get()],
            Csr::Pmpaddr(i) => [
                "pmpaddr0", "pmpaddr1", "pmpaddr2", "pmpaddr3", "pmpaddr4", "pmpaddr5",
                "pmpaddr6", "pmpaddr7", "pmpaddr8", "pmpaddr9", "pmpaddr10", "pmpaddr11",
                "pmpaddr12", "pmpaddr13", "pmpaddr14", "pmpaddr15",
            ][i.get()],
        }
    }
}

/// An interrupt cause, and the bit of `mie`/`mip` a device drives to ask for it.
///
/// The cause codes and the bit positions are both written here, once, so a device model and a
/// handler cannot disagree about which bit is the timer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Interrupt {
    MachineExternal,
    MachineSoftware,
    MachineTimer,
}

impl Interrupt {
    /// Highest priority first, the order the spec ranks them. The first enabled one is taken, so
    /// the list order *is* the arbitration rule.
    pub const ALL: [Interrupt; 3] = [
        Interrupt::MachineExternal,
        Interrupt::MachineSoftware,
        Interrupt::MachineTimer,
    ];

    /// The bit of `mie` and `mip`.
    pub const fn bit(self) -> Word {
        match self {
            Interrupt::MachineSoftware => 1 << 3,
            Interrupt::MachineTimer => 1 << 7,
            Interrupt::MachineExternal => 1 << 11,
        }
    }

    /// `mcause` with the interrupt bit set — the only place bit 31 is written.
    pub const fn cause(self) -> Word {
        1 << 31
            | match self {
                Interrupt::MachineSoftware => 3,
                Interrupt::MachineTimer => 7,
                Interrupt::MachineExternal => 11,
            }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Interrupt::MachineSoftware => "machine software",
            Interrupt::MachineTimer => "machine timer",
            Interrupt::MachineExternal => "machine external",
        }
    }
}

/// The bits of `mstatus` this core implements.
///
/// A raw `Word` with `1 << 3` spelled at each call site is how a core ends up handling one
/// interrupt and then ignoring every later one: `mret` has to put back exactly what trap entry
/// took away, and the two transitions are the only code that touches these bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mstatus(pub Word);

impl Mstatus {
    /// Global interrupt enable.
    const MIE: Word = 1 << 3;
    /// The enable `mret` restores.
    const MPIE: Word = 1 << 7;
    /// The mode `mret` returns to. Machine, because there is no other mode yet.
    const MPP: Word = 0b11 << 11;

    /// Every bit software may write. The rest read as zero rather than as a claim this core
    /// cannot honour.
    pub const IMPLEMENTED: Word = Self::MIE | Self::MPIE | Self::MPP;

    /// The state a boot program reaches just before it takes its first interrupt: everything
    /// implemented turned off except the global enable.
    pub const fn enabled() -> Self {
        Mstatus(Self::MIE)
    }

    pub const fn interrupts_enabled(self) -> bool {
        self.0 & Self::MIE != 0
    }

    /// Trap entry: remember the enable, close the door, and leave a mode for `mret` to read.
    pub const fn enter_trap(self) -> Self {
        let saved = if self.0 & Self::MIE != 0 { Self::MPIE } else { 0 };
        Mstatus((self.0 & !Self::IMPLEMENTED) | saved | Self::MPP)
    }

    /// `mret`: the exact inverse of `enter_trap`, except that the saved enable is left set, which
    /// is what makes the second interrupt behave like the first.
    pub const fn leave_trap(self) -> Self {
        let restored = if self.0 & Self::MPIE != 0 { Self::MIE } else { 0 };
        Mstatus((self.0 & !Self::IMPLEMENTED) | restored | Self::MPIE | Self::MPP)
    }
}

/// The M-mode CSRs, as one value.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Csrs {
    pub mstatus: Mstatus,
    pub mie: Word,
    pub mtvec: Word,
    pub mscratch: Word,
    pub mepc: Word,
    pub mcause: Word,
    pub mtval: Word,
    pub mip: Word,
    pub pmp: pmp::CsrState,
}

impl Csrs {
    pub const fn read(&self, csr: Csr) -> Word {
        match csr {
            Csr::Mstatus => self.mstatus.0,
            Csr::Mie => self.mie,
            Csr::Mtvec => self.mtvec,
            Csr::Mscratch => self.mscratch,
            Csr::Mepc => self.mepc,
            Csr::Mcause => self.mcause,
            Csr::Mtval => self.mtval,
            Csr::Mip => self.mip,
            Csr::Pmpcfg(i) => self.pmp.config(i),
            Csr::Pmpaddr(i) => self.pmp.address(i),
        }
    }

    pub const fn write(&mut self, csr: Csr, value: Word) {
        match csr {
            Csr::Mstatus => self.mstatus = Mstatus(value & Mstatus::IMPLEMENTED),
            Csr::Mie => self.mie = value,
            Csr::Mtvec => self.mtvec = value,
            Csr::Mscratch => self.mscratch = value,
            // With four-byte instructions, `mepc[1:0]` read as zero: a program that writes an
            // unaligned address there gets an aligned one back, and a return cannot land
            // mid-instruction by accident.
            Csr::Mepc => self.mepc = value & !3,
            Csr::Mcause => self.mcause = value,
            Csr::Mtval => self.mtval = value,
            Csr::Mip => self.mip = value,
            Csr::Pmpcfg(i) => self.pmp.write_config(i, value),
            Csr::Pmpaddr(i) => self.pmp.write_address(i, value),
        }
    }

    /// The highest-priority interrupt that is both pending and enabled, if any.
    ///
    /// `mip` is what a device asserts and `mie` is what software allows; the global enable in
    /// `mstatus` gates the pair. Three conditions, three sources, no bit maths outside this fn.
    pub const fn taken(&self) -> Option<Interrupt> {
        if !self.mstatus.interrupts_enabled() {
            return None;
        }
        let ready = self.mip & self.mie;
        let mut i = 0;
        while i < Interrupt::ALL.len() {
            let irq = Interrupt::ALL[i];
            if ready & irq.bit() != 0 {
                return Some(irq);
            }
            i += 1;
        }
        None
    }
}

impl Amo {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Amo::Lr => "lr.w",
            Amo::Sc => "sc.w",
            Amo::Swap => "amoswap.w",
            Amo::Add => "amoadd.w",
            Amo::Xor => "amoxor.w",
            Amo::And => "amoand.w",
            Amo::Or => "amoor.w",
            Amo::Min => "amomin.w",
            Amo::Max => "amomax.w",
            Amo::Minu => "amominu.w",
            Amo::Maxu => "amomaxu.w",
            Amo::LrD => "lr.d",
            Amo::ScD => "sc.d",
            Amo::SwapD => "amoswap.d",
            Amo::AddD => "amoadd.d",
            Amo::XorD => "amoxor.d",
            Amo::AndD => "amoand.d",
            Amo::OrD => "amoor.d",
            Amo::MinD => "amomin.d",
            Amo::MaxD => "amomax.d",
            Amo::MinuD => "amominu.d",
            Amo::MaxuD => "amomaxu.d",
        }
    }

    /// The five-bit operation code, which is what the encoding splits on.
    pub const fn funct5(self) -> Word {
        match self {
            Amo::Add => 0b00000,
            Amo::Swap => 0b00001,
            Amo::Lr => 0b00010,
            Amo::Sc => 0b00011,
            Amo::Xor => 0b00100,
            Amo::Or => 0b01000,
            Amo::And => 0b01100,
            Amo::Min => 0b10000,
            Amo::Max => 0b10100,
            Amo::Minu => 0b11000,
            Amo::Maxu => 0b11100,
            Amo::LrD => 0b00010,
            Amo::ScD => 0b00011,
            Amo::SwapD => 0b00001,
            Amo::AddD => 0b00000,
            Amo::XorD => 0b00100,
            Amo::OrD => 0b01000,
            Amo::AndD => 0b01100,
            Amo::MinD => 0b10000,
            Amo::MaxD => 0b10100,
            Amo::MinuD => 0b11000,
            Amo::MaxuD => 0b11100,
        }
    }

    /// True for the doubleword forms, whose answer does not fit a thirty-two-bit register file.
    pub const fn wide(self) -> bool {
        matches!(
            self,
            Amo::LrD
                | Amo::ScD
                | Amo::SwapD
                | Amo::AddD
                | Amo::XorD
                | Amo::AndD
                | Amo::OrD
                | Amo::MinD
                | Amo::MaxD
                | Amo::MinuD
                | Amo::MaxuD
        )
    }
}

impl Misc {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Misc::Fence => "fence",
            Misc::Ecall => "ecall",
            Misc::Ebreak => "ebreak",
            Misc::Mret => "mret",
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
    Shift(Shift),
    Alu(Alu),
    Mul(Mul),
    Amo(Amo),
    Csr(CsrOp),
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
            Op::Shift(k) => k.name(),
            Op::Alu(k) => k.name(),
            Op::Mul(k) => k.name(),
            Op::Amo(k) => k.name(),
            Op::Csr(k) => k.name(),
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

/// A general-purpose register.
///
/// A newtype so a register cannot be confused with a shift amount or an immediate, and so `x0`
/// is named once: `Cpu::set` is where writes to it disappear.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Xreg(u8);

impl Xreg {
    pub const ZERO: Xreg = Xreg(0);
    /// `ra`: the link register `jal` and `jalr` write and `ret` reads.
    pub const RA: Xreg = Xreg(1);
    /// `sp`: the stack pointer. Nothing in the ISA makes it one — the ABI does — but every piece
    /// of assembly this machine writes starts by giving it a value, so it is named here.
    pub const SP: Xreg = Xreg(2);

    pub const fn new(index: u8) -> Xreg {
        Xreg(index)
    }

    pub const fn number(self) -> u8 {
        self.0
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// The U-format immediate, already in the top twenty bits of a word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UImm(pub Word);

/// A sign-extended 12-bit immediate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Simm(pub i32);

/// A branch or jump displacement in bytes, relative to the instruction.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Offset(pub i32);

/// A shift amount, 0 to 31.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shamt(pub u8);

impl Shamt {
    /// The bits a shift amount can reach: however many bits it takes to index a word.
    ///
    /// `0x1f` on this machine, and the one place the width of the word used to be written down
    /// beside the type that names it.
    pub const MASK: Word = (1 << Word::BITS.trailing_zeros()) - 1;
}

/// One instruction, with the operands its family actually has.
///
/// This is the ISA's term language: `decode` produces it, `Cpu::step` evaluates it, `Display`
/// prints it, and `encode` turns it back into a word. A field only exists on the nodes that have
/// it, so there is no meaningless `imm` on an R-type instruction and no `rs2` on `lui`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Instr {
    /// `lui`, `auipc`
    Upper {
        k: Upper,
        rd: Xreg,
        imm: UImm,
    },
    /// `jal`
    Jump {
        rd: Xreg,
        target: Offset,
    },
    /// `jalr`
    Jalr {
        rd: Xreg,
        base: Xreg,
        offset: Simm,
    },
    Branch {
        k: Branch,
        rs1: Xreg,
        rs2: Xreg,
        target: Offset,
    },
    Load {
        k: Load,
        rd: Xreg,
        base: Xreg,
        offset: Simm,
    },
    Store {
        k: Store,
        base: Xreg,
        src: Xreg,
        offset: Simm,
    },
    AluImm {
        k: AluImm,
        rd: Xreg,
        rs1: Xreg,
        imm: Simm,
    },
    Shift {
        k: Shift,
        rd: Xreg,
        rs1: Xreg,
        shamt: Shamt,
    },
    Alu {
        k: Alu,
        rd: Xreg,
        rs1: Xreg,
        rs2: Xreg,
    },
    Mul {
        k: Mul,
        rd: Xreg,
        rs1: Xreg,
        rs2: Xreg,
    },
    /// `fence`. The immediate encodes the predecessor and successor sets; nothing on this
    /// machine reorders memory yet, so it is carried rather than interpreted.
    /// The A extension. `lr` has no source; `sc` and the atomics read `rs2` and write it back.
    Amo {
        k: Amo,
        rd: Xreg,
        rs1: Xreg,
        rs2: Xreg,
    },
    /// `csrrw` / `csrrs` / `csrrc`: read, modify, write, with the source in a register.
    Csr {
        k: CsrOp,
        rd: Xreg,
        csr: Csr,
        src: Xreg,
    },
    /// `csrrwi` / `csrrsi` / `csrrci`: same, with the source as a five-bit immediate.
    CsrImm {
        k: CsrOp,
        rd: Xreg,
        csr: Csr,
        zimm: u8,
    },
    Fence {
        imm: Word,
    },
    Ecall,
    Ebreak,
    Mret,
}

// region: arithmetic
/// The arithmetic of one width, written once.
///
/// Every body below is the same text at every width; only the type, the signed reading of it and
/// the two numbers that name its boundary change. That is what makes `RV64IM` a second
/// instantiation rather than a second file: `rv32` and `rv64` are one source, compiled twice.
///
/// `alu_imm`, `mul` and `shift` are macro bodies because their specifications are checked in a
/// `const` context, and a trait method cannot be called from a `const fn` on stable: the width
/// parameter is the price of a build-failed table, and it is paid here rather than at every call
/// site. `alu` is the exception, and deliberately: it is written once over [`word::Word`], so it
/// is the simulator at every width *and* the graph the hardware is printed from.
macro_rules! arithmetic {
    ($module:ident, $word:ty, $bits:literal, $doc:literal) => {
        #[doc = $doc]
        pub mod $module {
            // The families are the crate's: a width changes how wide a word is, not what an
            // operator is called.
            use super::{Alu, AluImm, Mul, Shift};

            /// The width's word.
            pub type Word = $word;

            /// How many bits a word is.
            pub const BITS: u32 = $bits;
            /// The bits a shift amount can reach: enough to index a word, as a mask of the
            /// word's own type so it can be applied to an operand.
            pub const SHIFT_MASK: Word = (1 << BITS.trailing_zeros()) - 1;
            /// Every bit set.
            pub const MAX: Word = Word::MAX;
            /// The bit that makes a word negative.
            pub const SIGN: Word = 1 << (BITS - 1);

            /// A width's word as the algebra's value, and back. The one conversion that lets
            /// this module name the shared body.
            const fn from_word(v: Word) -> super::word::Val<$bits> {
                super::word::Val::<$bits>::new(v as u64)
            }

            const fn to_word(v: super::word::Val<$bits>) -> Word {
                v.get() as Word
            }

            /// The register-register operators at this width.
            ///
            /// Not a `const fn`, and not a body: the meaning is [`super::alu`], written once over
            /// [`super::word::Word`]. This is the width's name for it, so a call site that says
            /// `rv32::alu` gets thirty-two-bit arithmetic without a cast at the call site.
            pub fn alu(k: Alu, a: Word, b: Word) -> Word {
                to_word(super::alu(k, from_word(a), from_word(b)))
            }

            /// The register-immediate forms at this width: the name for [`super::alu_imm`].
            pub fn alu_imm(k: AluImm, a: Word, imm: i32) -> Word {
                to_word(super::alu_imm(k, from_word(a), imm))
            }

            /// The three shifts at this width: the name for [`super::shift`].
            pub fn shift(k: Shift, a: Word, shamt: Word) -> Word {
                to_word(super::shift(k, from_word(a), from_word(shamt)))
            }

            /// The M extension at this width: the name for [`super::word::Val::mul`].
            pub fn mul(k: Mul, a: Word, b: Word) -> Word {
                to_word(super::word::Val::<$bits>::mul(k, from_word(a), from_word(b)))
            }

            /// The ALU's specification: answers written from the RISC-V manual, not computed by
            /// [`alu`].
            ///
            /// This is the only place an ALU result is stated rather than derived, and it exists
            /// because of a circularity that is easy to miss: the hardware's ALU is *rendered
            /// from* [`alu`], so a bench comparing the two agrees with itself. If `slt` compared
            /// unsigned, the chip would faithfully do the wrong thing and every generated vector
            /// would pass.
            ///
            /// So the truth lives here, and it is checked twice: as the `const` assertion below,
            /// which makes a wrong operator a build failure rather than a test failure, and as
            /// the anchors the hardware vectors are built from.
            ///
            /// The cases are the ones an implementation gets wrong: the sign boundary, the shift
            /// amount being masked rather than saturating, and the two operators whose names
            /// differ by one letter and whose meaning differs by signedness. They are written
            /// against `SIGN` and `MAX` rather than against `0x8000_0000` and `0xffff_ffff`, so
            /// the sixty-four-bit table is the same thirty-two-bit table with a different word —
            /// which is the whole claim of this rung.
            pub const ALU_SPEC: &[(Alu, Word, Word, Word)] = &[
                // add: wraps, and crosses the sign boundary without caring
                (Alu::Add, 0, 0, 0),
                (Alu::Add, MAX, 1, 0),
                (Alu::Add, SIGN - 1, 1, SIGN),
                // sub: the underflow that makes it a subtraction rather than an addition
                (Alu::Sub, 5, 7, MAX - 1),
                (Alu::Sub, 0, 1, MAX),
                // sll: the amount is masked, so a shift by the width is a shift by zero
                (Alu::Sll, 1, (BITS - 1) as Word, SIGN),
                (Alu::Sll, 1, BITS as Word, 1),
                // slt: signed, so the largest magnitude is the smallest number
                (Alu::Slt, SIGN, SIGN - 1, 1),
                (Alu::Slt, SIGN - 1, SIGN, 0),
                // sltu: the same operands, the other answer — this pair is the point of the table
                (Alu::Sltu, SIGN, SIGN - 1, 0),
                (Alu::Sltu, 1, 2, 1),
                (Alu::Xor, 0xff00, 0x0ff0, 0xf0f0),
                // srl: zero fill
                (Alu::Srl, SIGN, 4, SIGN >> 4),
                (Alu::Srl, MAX, BITS as Word, MAX),
                // sra: sign fill, which is the only difference from srl
                (Alu::Sra, SIGN, 4, MAX << (BITS - 5)),
                (Alu::Sra, MAX, (BITS - 1) as Word, MAX),
                (Alu::Or, 0xf000, 0x000f, 0xf00f),
                (Alu::And, 0xff00, 0x0ff0, 0x0f00),
            ];

            /// The register-immediate arithmetic, where the trap is that `sltiu` compares the
            /// *bit pattern* and `slti` compares the number. Same name, one letter apart.
            pub const ALU_IMM_SPEC: &[(AluImm, Word, i32, Word)] = &[
                (AluImm::Add, MAX, 1, 0),
                (AluImm::Slt, 1, -1, 0),
                (AluImm::Sltu, 1, -1, 1),
                (AluImm::And, MAX, -1, MAX),
                (AluImm::Or, 0, -1, MAX),
                (AluImm::Xor, 0, -1, MAX),
            ];

            // Both tables were checked here, in a `const` context, until the arithmetic became
            // one body over `Word`: a trait method cannot be called from a `const fn` on stable.
            // `cargo test`'s `the_alu_matches_its_specification` now names the offending case.
        }
    };
}

arithmetic!(
    rv32,
    u32,
    32,
    "The arithmetic at thirty-two bits: the width this crate instantiates, and the one the \
     machine in `machine.rs` builds."
);

arithmetic!(
    rv64,
    u64,
    64,
    "The arithmetic at sixty-four bits: the same source as [`rv32`], compiled for `RV64IM`. \
     Nothing above this module knows which one it got."
);

/// The immediate forms are the operator forms with a constant operand, and nothing else: the
/// family exists because the *encoding* differs, not because the arithmetic does.
impl From<AluImm> for Alu {
    fn from(k: AluImm) -> Alu {
        match k {
            AluImm::Add => Alu::Add,
            AluImm::Slt => Alu::Slt,
            AluImm::Sltu => Alu::Sltu,
            AluImm::Xor => Alu::Xor,
            AluImm::Or => Alu::Or,
            AluImm::And => Alu::And,
            AluImm::Addw => Alu::Addw,
        }
    }
}

/// The shifts are the operator forms whose second operand is a field: `sll` *is* `Alu::Sll`.
impl From<Shift> for Alu {
    fn from(k: Shift) -> Alu {
        match k {
            Shift::Sll => Alu::Sll,
            Shift::Srl => Alu::Srl,
            Shift::Sra => Alu::Sra,
            Shift::Sllw => Alu::Sllw,
            Shift::Srlw => Alu::Srlw,
            Shift::Sraw => Alu::Sraw,
        }
    }
}

/// The register-register operators, in one place — and in one language.
///
/// Written over [`word::Word`], so it is every width at once and two things at once: [`Val`]
/// makes it the answer the simulator executes, `Sym` makes it a graph of gates that `riscv/soc`
/// prints as Spade. The ALU is therefore not *checked against* the hardware — it *is* the
/// hardware, in both readings.
///
/// What it costs is the `if`. A symbolic word has no value to branch on, so the sign of `sra` is
/// copied down with `mux` rather than by casting to a signed type, and signedness never appears:
/// `slt` flips the sign bit, which the compiler would have to synthesise anyway.
pub fn alu<W: word::Word>(k: Alu, a: W, b: W) -> W {
    // The amount is the low bits that can index a word: five at thirty-two, six at sixty-four.
    let s = b & b.lit(W::BITS as u64 - 1);
    match k {
        Alu::Add => a + b,
        Alu::Sub => a - b,
        Alu::Sll => a << s,
        Alu::Slt => a.slt(b),
        Alu::Sltu => a.ltu(b),
        Alu::Xor => a ^ b,
        Alu::Srl => a >> s,
        Alu::Sra => a.sra(s),
        Alu::Or => a | b,
        Alu::And => a & b,
        // The word forms: thirty-two bits of arithmetic, five bits of amount, and the answer
        // sign-extended back to the word. `half` and `widen` are the identity at thirty-two bits,
        // which is why this is one body and not two.
        Alu::Addw => (a.half() + b.half()).widen(),
        Alu::Subw => (a.half() - b.half()).widen(),
        Alu::Sllw => (a.half() << (b.half() & b.lit(0x1f))).widen(),
        Alu::Srlw => (a.half() >> (b.half() & b.lit(0x1f))).widen(),
        Alu::Sraw => a.half().widen().sra(b.half() & b.lit(0x1f)).widen(),
    }
}

/// The register-immediate forms. `slti` compares against the signed immediate and `sltiu` against
/// its bit pattern — the same twelve bits read two ways, which is the ISA's own inconsistency and
/// not one of ours. Neither is a second arithmetic: the immediate is a constant word, and the
/// operator is one [`alu`] already has.
pub fn alu_imm<W: word::Word>(k: AluImm, a: W, imm: i32) -> W {
    alu(k.into(), a, a.lit(imm as i64 as u64))
}

/// The three shifts, whose amount is a field rather than a register.
pub fn shift<W: word::Word>(k: Shift, a: W, shamt: W) -> W {
    alu(k.into(), a, shamt)
}

/// The operators at thirty-two bits, which is the width the machine in `machine.rs` builds, and at
/// sixty-four, for the second table. Names for the same body; neither is a second implementation.
pub use op::OpCode;
pub use rv32::alu as alu32;
pub use rv64::alu as alu64;
pub use rv64::mul as mul64;

// The register pairs every operator is tried against. They are part of the specification because
// the rendered hardware is diffed over them: a shift past the width's end, an overflow into the
// sign bit, an operand that is nothing but the sign bit, and two patterns with nothing in common
// so a mask that drops bits shows up.
//
// `riscv/soc` builds the iverilog vectors from this list and `the_rendered_alu_is_the_same_function`
// evaluates the rendered graph over it, so the bench and the check cannot try different corners.
pub const ALU_PAIRS: [(u32, u32); 8] = [
    (0, 0),
    (7, 33),
    (1, 31),
    (0xffff_ffff, 1),
    (0x8000_0000, 0xffff_ffff),
    (0x7fff_ffff, 0xffff_ffff),
    (0x8000_0000, 0x8000_0000),
    (0xdead_beef, 0x0f0f_0f0f),
];

/// The crate's instantiation, so a call site says `isa::alu` and never names a width.
pub use rv32::{alu_imm as alu_imm32, mul as mul32, shift as shift32};
pub use rv32::{ALU_IMM_SPEC, ALU_SPEC};
// endregion: arithmetic

/// What an instruction takes, in the three places an encoding keeps it.
///
/// One accessor rather than a match per consumer: the hardware vectors check their bit
/// extraction against this. `imm` is the bit pattern as a number — a branch's displacement, a
/// `lui`'s value, a CSR address — and is zero where the instruction has no immediate field.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Operands {
    pub rd: u8,
    pub rs1: u8,
    pub rs2: u8,
    pub imm: i32,
}

const fn operands_of(rd: Xreg, rs1: Xreg, rs2: Xreg, imm: i32) -> Operands {
    Operands {
        rd: rd.number(),
        rs1: rs1.number(),
        rs2: rs2.number(),
        imm,
    }
}

impl Instr {
    /// The operands this instruction carries, whoever reads them.
    ///
    /// The immediate-source forms put their `zimm` in the `rs1` field, which is what the hardware
    /// reads there, so that is what this reports.
    pub const fn operands(self) -> Operands {
        match self {
            Instr::Upper { rd, imm, .. } => {
                operands_of(rd, Xreg::ZERO, Xreg::ZERO, imm.0 as i32)
            }
            Instr::Jump { rd, target } => operands_of(rd, Xreg::ZERO, Xreg::ZERO, target.0),
            Instr::Jalr { rd, base, offset } => operands_of(rd, base, Xreg::ZERO, offset.0),
            Instr::Branch {
                rs1, rs2, target, ..
            } => operands_of(Xreg::ZERO, rs1, rs2, target.0),
            Instr::Load {
                rd, base, offset, ..
            } => operands_of(rd, base, Xreg::ZERO, offset.0),
            Instr::Store {
                base, src, offset, ..
            } => operands_of(Xreg::ZERO, base, src, offset.0),
            Instr::AluImm { rd, rs1, imm, .. } => operands_of(rd, rs1, Xreg::ZERO, imm.0),
            Instr::Shift {
                rd, rs1, shamt, ..
            } => operands_of(rd, rs1, Xreg::ZERO, shamt.0 as i32),
            Instr::Alu { rd, rs1, rs2, .. } => operands_of(rd, rs1, rs2, 0),
            Instr::Mul { rd, rs1, rs2, .. } => operands_of(rd, rs1, rs2, 0),
            Instr::Amo { rd, rs1, rs2, .. } => operands_of(rd, rs1, rs2, 0),
            Instr::Csr { rd, csr, src, .. } => {
                operands_of(rd, src, Xreg::ZERO, csr.address() as i32)
            }
            Instr::CsrImm { rd, csr, zimm, .. } => {
                operands_of(rd, Xreg::new(zimm), Xreg::ZERO, csr.address() as i32)
            }
            Instr::Fence { imm } => operands_of(Xreg::ZERO, Xreg::ZERO, Xreg::ZERO, imm as i32),
            Instr::Ecall | Instr::Ebreak | Instr::Mret => {
                operands_of(Xreg::ZERO, Xreg::ZERO, Xreg::ZERO, 0)
            }
        }
    }
}

impl Instr {
    /// The encoding identity: the family and member this node is. `encode` looks its opcode and
    /// discriminator up from the table with it, so packing is not a second copy of the ISA.
    pub const fn op(self) -> Op {
        match self {
            Instr::Upper { k, .. } => Op::Upper(k),
            Instr::Jump { .. } => Op::Jump(Jump::Jal),
            Instr::Jalr { .. } => Op::Jump(Jump::Jalr),
            Instr::Branch { k, .. } => Op::Branch(k),
            Instr::Load { k, .. } => Op::Load(k),
            Instr::Store { k, .. } => Op::Store(k),
            Instr::AluImm { k, .. } => Op::AluImm(k),
            Instr::Shift { k, .. } => Op::Shift(k),
            Instr::Alu { k, .. } => Op::Alu(k),
            Instr::Mul { k, .. } => Op::Mul(k),
            Instr::Amo { k, .. } => Op::Amo(k),
            Instr::Csr { k, .. } | Instr::CsrImm { k, .. } => Op::Csr(k),
            Instr::Fence { .. } => Op::Misc(Misc::Fence),
            Instr::Ecall => Op::Misc(Misc::Ecall),
            Instr::Mret => Op::Misc(Misc::Mret),
            Instr::Ebreak => Op::Misc(Misc::Ebreak),
        }
    }

    /// The word this instruction encodes to, looked up in the table and packed by its format.
    ///
    /// `const` so a program can be a `const` array of `Instr` and reach the hardware already
    /// encoded — which is what the hand-assembled ROM used to be.
    pub const fn encode(self) -> Word {
        let op = self.op();
        let (opcode, format, funct3, funct7, discriminator) = match encoding(op) {
            Some(found) => found,
            None => panic!("instruction is not in the table"),
        };
        let (rd, rs1, rs2, imm) = match self {
            Instr::Upper { rd, imm, .. } => (rd.number() as Word, 0, 0, imm.0),
            Instr::Jump { rd, target } => (rd.number() as Word, 0, 0, target.0 as Word),
            Instr::Jalr { rd, base, offset } => {
                (rd.number() as Word, base.number() as Word, 0, offset.0 as Word)
            }
            Instr::Branch {
                rs1, rs2, target, ..
            } => (0, rs1.number() as Word, rs2.number() as Word, target.0 as Word),
            Instr::Load {
                rd, base, offset, ..
            } => (rd.number() as Word, base.number() as Word, 0, offset.0 as Word),
            Instr::Store {
                base, src, offset, ..
            } => (
                0,
                base.number() as Word,
                src.number() as Word,
                offset.0 as Word,
            ),
            Instr::AluImm { rd, rs1, imm, .. } => {
                (rd.number() as Word, rs1.number() as Word, 0, imm.0 as Word)
            }
            Instr::Shift { rd, rs1, shamt, .. } => {
                (rd.number() as Word, rs1.number() as Word, 0, shamt.0 as Word)
            }
            Instr::Amo { rd, rs1, rs2, .. } => (
                rd.number() as Word,
                rs1.number() as Word,
                rs2.number() as Word,
                0,
            ),
            Instr::Mul { rd, rs1, rs2, .. } => (
                rd.number() as Word,
                rs1.number() as Word,
                rs2.number() as Word,
                0,
            ),
            Instr::Alu { rd, rs1, rs2, .. } => (
                rd.number() as Word,
                rs1.number() as Word,
                rs2.number() as Word,
                0,
            ),
            // The CSR address rides in the immediate field, which is where the encoding puts it.
            Instr::Csr { rd, csr, src, .. } => {
                (rd.number() as Word, src.number() as Word, 0, csr.address())
            }
            Instr::CsrImm { rd, csr, zimm, .. } => {
                (rd.number() as Word, zimm as Word, 0, csr.address())
            }
            Instr::Fence { imm } => (0, 0, 0, imm),
            // `ecall` and `ebreak` are told apart by the immediate field, and the table is
            // where that fact lives.
            Instr::Ecall | Instr::Ebreak | Instr::Mret => (0, 0, 0, discriminator),
        };
        pack(opcode, format, funct3, funct7, rd, rs1, rs2, imm)
    }
}

/// Where an instruction lives: its opcode, its format, and the discriminator bits to write.
const fn encoding(op: Op) -> Option<(Word, Format, Word, Word, Word)> {
    // Both tables, in order: an instruction's encoding does not depend on which ISA names it,
    // and a word form is only in the second one.
    match encoding_in(RV32IM, op) {
        Some(found) => Some(found),
        None => encoding_in(RV64IM, op),
    }
}

const fn encoding_in(
    table: &[Class],
    op: Op,
) -> Option<(Word, Format, Word, Word, Word)> {
    let mut c = 0;
    while c < table.len() {
        let class = table[c];
        let mut r = 0;
        while r < class.rows.len() {
            let row = class.rows[r];
            if same_op(op, row.op) {
                let f3 = match row.funct3 {
                    Some(v) => v,
                    None => 0,
                };
                let f7 = match row.funct7 {
                    Some(v) => v,
                    None => match row.funct5 {
                        // The A extension's funct5 sits at the top; aq and rl are written as zero,
                        // which is what this machine always uses.
                        Some(v) => v << 2,
                        None => 0,
                    },
                };
                let disc = match row.imm {
                    Some(v) => v,
                    None => 0,
                };
                return Some((class.opcode, class.format, f3, f7, disc));
            }
            r += 1;
        }
        c += 1;
    }
    None
}

/// What a CSR instruction writes: `csrrw` replaces, `csrrs` sets the given bits, `csrrc` clears
/// them. The immediate forms are the same three rules with an immediate instead of a register.
const fn csr_write(k: CsrOp, old: Word, value: Word) -> Word {
    match k {
        CsrOp::Rw | CsrOp::Rwi => value,
        CsrOp::Rs | CsrOp::Rsi => old | value,
        CsrOp::Rc | CsrOp::Rci => old & !value,
    }
}

/// The wildcard arm in an `Amo` match that the table says cannot happen. A panic is the honest
/// answer: a row reached here that the table does not describe.
const fn unreachable_is_a_table_bug() -> Word {
    panic!("lr/sc handled above")
}

/// The sixty-four-bit forms of a table this machine decodes but cannot hold. `Cpu` is one width —
/// thirty-two bits — so `ld`, `sd` and the `.d` atomics are decoded, encoded and rendered, and
/// executing one is a named failure rather than a silently truncated answer.
const fn needs_a_wider_machine() -> Word {
    panic!("this instruction needs a register file wider than the one this Cpu has")
}

/// The same failure where the arm has no answer to give.
const fn needs_a_wider_machine_here() {
    let _ = needs_a_wider_machine();
}

/// `Op` has no `==` at const time, so the comparison is spelled out.
const fn same_op(a: Op, b: Op) -> bool {
    match (a, b) {
        (Op::Upper(x), Op::Upper(y)) => same_upper(x, y),
        (Op::Jump(Jump::Jal), Op::Jump(Jump::Jal)) => true,
        (Op::Jump(Jump::Jalr), Op::Jump(Jump::Jalr)) => true,
        (Op::Branch(x), Op::Branch(y)) => x as u8 == y as u8,
        (Op::Load(x), Op::Load(y)) => x as u8 == y as u8,
        (Op::Store(x), Op::Store(y)) => x as u8 == y as u8,
        (Op::AluImm(x), Op::AluImm(y)) => x as u8 == y as u8,
        (Op::Shift(x), Op::Shift(y)) => x as u8 == y as u8,
        (Op::Alu(x), Op::Alu(y)) => x as u8 == y as u8,
        (Op::Mul(x), Op::Mul(y)) => x as u8 == y as u8,
        (Op::Amo(x), Op::Amo(y)) => x as u8 == y as u8,
        (Op::Csr(x), Op::Csr(y)) => x as u8 == y as u8,
        (Op::Misc(x), Op::Misc(y)) => x as u8 == y as u8,
        _ => false,
    }
}

const fn same_upper(a: Upper, b: Upper) -> bool {
    a as u8 == b as u8
}

/// Pack one word: the format decides where the immediate's bits go.
#[allow(clippy::too_many_arguments)]
const fn pack(
    opcode: Word,
    format: Format,
    funct3: Word,
    funct7: Word,
    rd: Word,
    rs1: Word,
    rs2: Word,
    imm: Word,
) -> Word {
    match format {
        Format::R => {
            (funct7 << 25) | (rs2 << 20) | (rs1 << 15) | (funct3 << 12) | (rd << 7) | opcode
        }
        // In an I-format word the funct7 lives *inside* the immediate field — that is how
        // `srai`'s 0b0100000 and its shift amount share bits 31:20. Adding the two is the
        // encoding, not a hack.
        Format::I => {
            (((imm & 0xfff) | (funct7 << 5)) << 20)
                | (rs1 << 15)
                | (funct3 << 12)
                | (rd << 7)
                | opcode
        }
        Format::S => {
            (((imm >> 5) & 0x7f) << 25)
                | (rs2 << 20)
                | (rs1 << 15)
                | (funct3 << 12)
                | ((imm & 0x1f) << 7)
                | opcode
        }
        Format::B => {
            (((imm >> 12) & 1) << 31)
                | (((imm >> 5) & 0x3f) << 25)
                | (rs2 << 20)
                | (rs1 << 15)
                | (funct3 << 12)
                | (((imm >> 1) & 0xf) << 8)
                | (((imm >> 11) & 1) << 7)
                | opcode
        }
        Format::U => (imm & 0xffff_f000) | (rd << 7) | opcode,
        Format::J => {
            (((imm >> 20) & 1) << 31)
                | (((imm >> 1) & 0x3ff) << 21)
                | (((imm >> 11) & 1) << 20)
                | (((imm >> 12) & 0xff) << 12)
                | (rd << 7)
                | opcode
        }
    }
}

impl core::fmt::Display for Xreg {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "x{}", self.0)
    }
}

/// Assembly, for traces and tests.
impl core::fmt::Display for Instr {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match *self {
            Instr::Upper { k, rd, imm } => {
                write!(f, "{} {}, {:#x}", k.name(), rd, imm.0 >> 12)
            }
            Instr::Jump { rd, target } => write!(f, "jal {}, {}", rd, target.0),
            Instr::Jalr { rd, base, offset } => {
                write!(f, "jalr {}, {}({})", rd, offset.0, base)
            }
            Instr::Branch {
                k,
                rs1,
                rs2,
                target,
            } => {
                write!(f, "{} {}, {}, {}", k.name(), rs1, rs2, target.0)
            }
            Instr::Load {
                k,
                rd,
                base,
                offset,
            } => {
                write!(f, "{} {}, {}({})", k.name(), rd, offset.0, base)
            }
            Instr::Store {
                k,
                base,
                src,
                offset,
            } => {
                write!(f, "{} {}, {}({})", k.name(), src, offset.0, base)
            }
            Instr::AluImm { k, rd, rs1, imm } => {
                write!(f, "{} {}, {}, {}", k.name(), rd, rs1, imm.0)
            }
            Instr::Shift { k, rd, rs1, shamt } => {
                write!(f, "{} {}, {}, {}", k.name(), rd, rs1, shamt.0)
            }
            Instr::Alu { k, rd, rs1, rs2 } => {
                write!(f, "{} {}, {}, {}", k.name(), rd, rs1, rs2)
            }
            Instr::Mul { k, rd, rs1, rs2 } => {
                write!(f, "{} {}, {}, {}", k.name(), rd, rs1, rs2)
            }
            Instr::Amo {
                k,
                rd,
                rs1,
                ..
            } if matches!(k, Amo::Lr | Amo::LrD) => write!(f, "{} {}, ({})", k.name(), rd, rs1),
            Instr::Amo { k, rd, rs1, rs2 } => {
                write!(f, "{} {}, {}, ({})", k.name(), rd, rs2, rs1)
            }
            Instr::Csr { k, rd, csr, src } => {
                write!(f, "{} {}, {}, {}", k.name(), rd, csr.name(), src)
            }
            Instr::CsrImm { k, rd, csr, zimm } => {
                write!(f, "{} {}, {}, {}", k.name(), rd, csr.name(), zimm)
            }
            Instr::Fence { .. } => f.write_str("fence"),
            Instr::Ecall => f.write_str("ecall"),
            Instr::Ebreak => f.write_str("ebreak"),
            Instr::Mret => f.write_str("mret"),
        }
    }
}

/// A trap the core can raise, and the cause code that records it.
///
/// The numbers are the ISA's (`mcause` values), written once here rather than at each raise site.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trap {
    Illegal(Word),
    InstructionAccessFault(Addr),
    LoadMisaligned(Addr),
    LoadAccessFault(Addr),
    StoreMisaligned(Addr),
    StoreAccessFault(Addr),
    Ecall,
    Ebreak,
    Interrupt(Interrupt),
    /// A jump to an odd address. With sixteen-bit instructions, two is the alignment that
    /// matters, and the bus no longer catches this for us.
    InstructionMisaligned(Addr),
}

impl Trap {
    /// What `mcause` says.
    pub const fn cause(self) -> Word {
        match self {
            Trap::InstructionMisaligned(_) => 0,
            Trap::InstructionAccessFault(_) => 1,
            Trap::Illegal(_) => 2,
            Trap::Ebreak => 3,
            Trap::LoadMisaligned(_) => 4,
            Trap::LoadAccessFault(_) => 5,
            Trap::StoreMisaligned(_) => 6,
            Trap::StoreAccessFault(_) => 7,
            Trap::Ecall => 11, // from machine mode, which is the only mode there is
            Trap::Interrupt(irq) => irq.cause(),
        }
    }

    /// What `mtval` says: the offending word or address where there is one.
    pub const fn value(self) -> Word {
        match self {
            Trap::Illegal(word) => word,
            Trap::LoadMisaligned(addr)
            | Trap::InstructionAccessFault(addr)
            | Trap::LoadAccessFault(addr)
            | Trap::StoreAccessFault(addr)
            | Trap::StoreMisaligned(addr)
            | Trap::InstructionMisaligned(addr) => addr.word(),
            Trap::Ebreak | Trap::Ecall | Trap::Interrupt(_) => 0,
        }
    }
}

/// One opcode: its format, and every instruction that shares it.
///
/// The format is a property of the opcode, not of the instruction, so it is written once per
/// class instead of once per row. Adding an extension means adding a class, or a row to one.
/// `Copy` so a const fn can read a row out of the table; the rows are plain data.
#[derive(Clone, Copy)]
pub struct Class {
    pub opcode: Word,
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
    pub funct3: Option<Word>,
    /// `Some` where the opcode splits on the top five bits (the A extension). `funct7` cannot
    /// stand in: its low two bits are the aq/rl ordering flags, which this machine does not use
    /// but a program may set.
    pub funct5: Option<Word>,
    pub funct7: Option<Word>,
    /// The immediate field has to equal this. Only the privileged instructions need it,
    /// and it is the field `csrrw` will spend on its CSR number.
    pub imm: Option<Word>,
}

impl Class {
    pub const fn new(opcode: Word, format: Format, rows: &'static [Row]) -> Class {
        Class {
            opcode,
            format,
            rows,
        }
    }
}

impl Row {
    /// The twelve bits above the register fields: funct7, or funct5 with its two ordering bits,
    /// plus the immediate that separates the privileged instructions.
    pub const fn high(&self) -> Word {
        let low = match self.imm {
            Some(imm) => imm,
            None => 0,
        };
        match (self.funct5, self.funct7) {
            (Some(f5), _) => f5 << 7,
            (None, Some(f7)) => (f7 << 5) | low,
            (None, None) => low,
        }
    }
}

/// The opcode alone decides: U, J, and anything with a single encoding.
pub const fn plain(op: Op) -> Row {
    Row {
        op,
        funct3: None,
        funct5: None,
        funct7: None,
        imm: None,
    }
}

/// `funct3` decides: loads, stores, branches, ALU-immediate.
pub const fn f3(op: Op, funct3: Word) -> Row {
    Row {
        op,
        funct3: Some(funct3),
        funct5: None,
        funct7: None,
        imm: None,
    }
}

/// `funct3` and `funct7` decide: R-type, and the shifts.
pub const fn f7(op: Op, funct3: Word, funct7: Word) -> Row {
    Row {
        op,
        funct3: Some(funct3),
        funct5: None,
        funct7: Some(funct7),
        imm: None,
    }
}

/// `funct5` decides: the atomic extensions, whose top five bits name the operation and whose next
/// two are the aq/rl flags.
pub const fn f5(op: Op, funct3: Word, funct5: Word) -> Row {
    Row {
        op,
        funct3: Some(funct3),
        funct5: Some(funct5),
        funct7: None,
        imm: None,
    }
}

/// The immediate field decides too: `ecall`, `ebreak`, and the privileged instructions that
/// share their opcode with the CSR instructions.
pub const fn imm(op: Op, funct3: Word, funct7: Word, imm: Word) -> Row {
    Row {
        op,
        funct3: Some(funct3),
        funct5: None,
        funct7: Some(funct7),
        imm: Some(imm),
    }
}

// One const per opcode class. The rows that do not change are written once and named, so the
// second table cannot disagree with the first about what the two ISAs share.
// region: table

const CLASS_LUI: Class = Class::new(0b0110111, Format::U, &[plain(Op::Upper(Upper::Lui))]);
const CLASS_AUIPC: Class = Class::new(0b0010111, Format::U, &[plain(Op::Upper(Upper::Auipc))]);
const CLASS_JAL: Class = Class::new(0b1101111, Format::J, &[plain(Op::Jump(Jump::Jal))]);
const CLASS_JALR: Class = Class::new(0b1100111, Format::I, &[f3(Op::Jump(Jump::Jalr), 0)]);
const CLASS_BRANCH: Class = Class::new(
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
);

/// The five loads a thirty-two-bit word has. `dle`/`lwu` are one value away, and the class is
/// repeated rather than merged because an opcode's rows are a slice, not a concatenation.
const CLASS_LOAD32: Class = Class::new(
    0b0000011,
    Format::I,
    &[
        f3(Op::Load(Load::B), 0),
        f3(Op::Load(Load::H), 1),
        f3(Op::Load(Load::W), 2),
        f3(Op::Load(Load::Bu), 4),
        f3(Op::Load(Load::Hu), 5),
    ],
);

/// The same class with the two loads only a sixty-four-bit word has.
const CLASS_LOAD64: Class = Class::new(
    0b0000011,
    Format::I,
    &[
        f3(Op::Load(Load::B), 0),
        f3(Op::Load(Load::H), 1),
        f3(Op::Load(Load::W), 2),
        f3(Op::Load(Load::D), 3),
        f3(Op::Load(Load::Bu), 4),
        f3(Op::Load(Load::Hu), 5),
        f3(Op::Load(Load::Wu), 6),
    ],
);

const CLASS_STORE32: Class = Class::new(
    0b0100011,
    Format::S,
    &[
        f3(Op::Store(Store::B), 0),
        f3(Op::Store(Store::H), 1),
        f3(Op::Store(Store::W), 2),
    ],
);

const CLASS_STORE64: Class = Class::new(
    0b0100011,
    Format::S,
    &[
        f3(Op::Store(Store::B), 0),
        f3(Op::Store(Store::H), 1),
        f3(Op::Store(Store::W), 2),
        f3(Op::Store(Store::D), 3),
    ],
);

const CLASS_ALU_IMM: Class = Class::new(
    0b0010011,
    Format::I,
    &[
        f3(Op::AluImm(AluImm::Add), 0),
        f3(Op::AluImm(AluImm::Slt), 2),
        f3(Op::AluImm(AluImm::Sltu), 3),
        f3(Op::AluImm(AluImm::Xor), 4),
        f3(Op::AluImm(AluImm::Or), 6),
        f3(Op::AluImm(AluImm::And), 7),
        f7(Op::Shift(Shift::Sll), 1, 0b0000000),
        f7(Op::Shift(Shift::Srl), 5, 0b0000000),
        f7(Op::Shift(Shift::Sra), 5, 0b0100000),
    ],
);

/// OP-IMM-32: the immediate forms whose answer is thirty-two bits sign-extended.
const CLASS_ALU_IMM_W: Class = Class::new(
    0b0011011,
    Format::I,
    &[
        f3(Op::AluImm(AluImm::Addw), 0),
        f7(Op::Shift(Shift::Sllw), 1, 0b0000000),
        f7(Op::Shift(Shift::Srlw), 5, 0b0000000),
        f7(Op::Shift(Shift::Sraw), 5, 0b0100000),
    ],
);

const CLASS_ALU: Class = Class::new(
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
        // The M extension shares the R-type opcode: one funct7, eight funct3 values.
        f7(Op::Mul(Mul::Mul), 0, 0b0000001),
        f7(Op::Mul(Mul::Mulh), 1, 0b0000001),
        f7(Op::Mul(Mul::Mulhsu), 2, 0b0000001),
        f7(Op::Mul(Mul::Mulhu), 3, 0b0000001),
        f7(Op::Mul(Mul::Div), 4, 0b0000001),
        f7(Op::Mul(Mul::Divu), 5, 0b0000001),
        f7(Op::Mul(Mul::Rem), 6, 0b0000001),
        f7(Op::Mul(Mul::Remu), 7, 0b0000001),
    ],
);

/// OP-32: the register forms whose answer is thirty-two bits sign-extended.
const CLASS_ALU_W: Class = Class::new(
    0b0111011,
    Format::R,
    &[
        f7(Op::Alu(Alu::Addw), 0, 0b0000000),
        f7(Op::Alu(Alu::Subw), 0, 0b0100000),
        f7(Op::Alu(Alu::Sllw), 1, 0b0000000),
        f7(Op::Alu(Alu::Srlw), 5, 0b0000000),
        f7(Op::Alu(Alu::Sraw), 5, 0b0100000),
        f7(Op::Mul(Mul::Mulw), 0, 0b0000001),
        f7(Op::Mul(Mul::Divw), 4, 0b0000001),
        f7(Op::Mul(Mul::Divuw), 5, 0b0000001),
        f7(Op::Mul(Mul::Remw), 6, 0b0000001),
        f7(Op::Mul(Mul::Remuw), 7, 0b0000001),
    ],
);

/// The A extension: funct3 010 selects word-sized atomics; funct5 names the operation.
const CLASS_AMO32: Class = Class::new(
    0b0101111,
    Format::R,
    &[
        f5(Op::Amo(Amo::Lr), 2, 0b00010),
        f5(Op::Amo(Amo::Sc), 2, 0b00011),
        f5(Op::Amo(Amo::Swap), 2, 0b00001),
        f5(Op::Amo(Amo::Add), 2, 0b00000),
        f5(Op::Amo(Amo::Xor), 2, 0b00100),
        f5(Op::Amo(Amo::And), 2, 0b01100),
        f5(Op::Amo(Amo::Or), 2, 0b01000),
        f5(Op::Amo(Amo::Min), 2, 0b10000),
        f5(Op::Amo(Amo::Max), 2, 0b10100),
        f5(Op::Amo(Amo::Minu), 2, 0b11000),
        f5(Op::Amo(Amo::Maxu), 2, 0b11100),
    ],
);

/// The same operations on eight bytes: funct3 011 is the doubleword form of every one of them.
const CLASS_AMO64: Class = Class::new(
    0b0101111,
    Format::R,
    &[
        f5(Op::Amo(Amo::LrD), 3, 0b00010),
        f5(Op::Amo(Amo::ScD), 3, 0b00011),
        f5(Op::Amo(Amo::SwapD), 3, 0b00001),
        f5(Op::Amo(Amo::AddD), 3, 0b00000),
        f5(Op::Amo(Amo::XorD), 3, 0b00100),
        f5(Op::Amo(Amo::AndD), 3, 0b01100),
        f5(Op::Amo(Amo::OrD), 3, 0b01000),
        f5(Op::Amo(Amo::MinD), 3, 0b10000),
        f5(Op::Amo(Amo::MaxD), 3, 0b10100),
        f5(Op::Amo(Amo::MinuD), 3, 0b11000),
        f5(Op::Amo(Amo::MaxuD), 3, 0b11100),
    ],
);

const CLASS_FENCE: Class = Class::new(0b0001111, Format::I, &[f3(Op::Misc(Misc::Fence), 0)]);

/// The privileged opcode. Zicsr joins this class in M1:
///   f3(Op::csrrw, 1), f3(Op::csrrws, 2), ...
const CLASS_SYSTEM: Class = Class::new(
    0b1110011,
    Format::I,
    &[
        imm(Op::Misc(Misc::Ecall), 0, 0b0000000, 0),
        imm(Op::Misc(Misc::Ebreak), 0, 0b0000000, 1),
        imm(Op::Misc(Misc::Mret), 0, 0b0011000, 2),
        // Zicsr: funct3 alone decides — funct7 is part of the CSR address, so these rows
        // must not constrain it.
        f3(Op::Csr(CsrOp::Rw), 1),
        f3(Op::Csr(CsrOp::Rs), 2),
        f3(Op::Csr(CsrOp::Rc), 3),
        f3(Op::Csr(CsrOp::Rwi), 5),
        f3(Op::Csr(CsrOp::Rsi), 6),
        f3(Op::Csr(CsrOp::Rci), 7),
    ],
);

/// Every instruction this machine decodes: RV32I, then the M extension sharing the R-type
/// opcode, then Zicsr and the privileged returns in the class the ISA gives them.
///
/// Reading it: one line per class, one line per instruction inside the class. Adding an
/// extension is a row here — the decoder is a search over this data and never changes.
pub const RV32IM: &[Class] = &[
    CLASS_LUI,
    CLASS_AUIPC,
    CLASS_JAL,
    CLASS_JALR,
    CLASS_BRANCH,
    CLASS_LOAD32,
    CLASS_STORE32,
    CLASS_ALU_IMM,
    CLASS_ALU,
    CLASS_AMO32,
    CLASS_FENCE,
    CLASS_SYSTEM,
];

/// `RV64IM`: the same machine with a sixty-four-bit word.
///
/// Twelve rows are new — `ld`, `sd`, `lwu`, `addiw`, `slliw`, `srliw`, `sraiw`, `mulw`, `divw`,
/// `divuw`, `remw`, `remuw` — plus the ten OP-32 arithmetic forms and the eleven `.d` atomics
/// that a table without them could not call RV64IM. Nothing above this line is new code: the
/// rows are data, and the classes that did not change are the same consts.
pub const RV64IM: &[Class] = &[
    CLASS_LUI,
    CLASS_AUIPC,
    CLASS_JAL,
    CLASS_JALR,
    CLASS_BRANCH,
    CLASS_LOAD64,
    CLASS_STORE64,
    CLASS_ALU_IMM,
    CLASS_ALU_IMM_W,
    CLASS_ALU,
    CLASS_ALU_W,
    CLASS_AMO32,
    CLASS_AMO64,
    CLASS_FENCE,
    CLASS_SYSTEM,
];
// endregion: table

/// How many instructions a table holds, without walking it by hand.
pub fn count_of(table: &[Class]) -> usize {
    table.iter().map(|class| class.rows.len()).sum()
}

/// How many instructions this machine decodes.
pub fn count() -> usize {
    count_of(RV32IM)
}

/// Sign-extend the low `bits` of `value`.
const fn sext(value: Word, bits: Word) -> Word {
    let shift = 32 - bits;
    (((value << shift) as i32) >> shift) as Word
}

const fn imm_i(w: Word) -> Word {
    sext(w >> 20, 12)
}

const fn imm_s(w: Word) -> Word {
    sext(((w >> 25) << 5) | ((w >> 7) & 0x1f), 12)
}

const fn imm_b(w: Word) -> Word {
    let hi = ((w >> 31) & 1) << 12;
    let mid = ((w >> 7) & 1) << 11;
    let lo = ((w >> 25) & 0x3f) << 5;
    let low = ((w >> 8) & 0xf) << 1;
    sext(hi | mid | lo | low, 13)
}

/// The immediate field of a word, by the format that decides where it lives.
///
/// The helpers below are the per-format shuffles; this is the one place the format column of the
/// table is consulted for them, so a rendered extraction has a single thing to agree with.
pub const fn immediate(word: Word, format: Format) -> i32 {
    match format {
        Format::R => 0,
        Format::I => imm_i(word) as i32,
        Format::S => imm_s(word) as i32,
        Format::B => imm_b(word) as i32,
        Format::U => imm_u(word) as i32,
        Format::J => imm_j(word) as i32,
    }
}

const fn imm_u(w: Word) -> Word {
    w & 0xffff_f000
}

const fn imm_j(w: Word) -> Word {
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
pub const fn decode_in(table: &[Class], word: Word) -> Result<Instr, Trap> {
    let opcode = word & 0x7f;
    let funct3 = (word >> 12) & 0x7;
    let funct7 = word >> 25;
    let funct5 = word >> 27;
    // The immediate field, for the instructions told apart by it.
    // Register fields are five bits on every RISC-V machine: widening the word does not widen
    // the register file, so `0x1f` here is the register file's number and not the word's.
    let imm_field = (word >> 20) & 0x1f;
    let rd = Xreg::new(((word >> 7) & 0x1f) as u8);
    let rs1 = Xreg::new(((word >> 15) & 0x1f) as u8);
    let rs2 = Xreg::new(((word >> 20) & 0x1f) as u8);

    // `for` is not const, so the search is a while over indices. Same algorithm.
    let mut c = 0;
    while c < table.len() {
        let class = table[c];
        if class.opcode == opcode {
            let mut r = 0;
            while r < class.rows.len() {
                let row = class.rows[r];
                if matches_opt(row.funct3, funct3)
                    && matches_opt(row.funct5, funct5)
                    && matches_opt(row.funct7, funct7)
                    && matches_opt(row.imm, imm_field)
                {
                    return match build(row.op, word, rd, rs1, rs2) {
                        Some(instr) => Ok(instr),
                        None => Err(Trap::Illegal(word)),
                    };
                }
                r += 1;
            }
        }
        c += 1;
    }
    Err(Trap::Illegal(word))
}

/// Decode against the set this machine implements.
pub const fn decode(word: Word) -> Result<Instr, Trap> {
    decode_in(RV32IM, word)
}

// ---------------------------------------------------------------------------------------------
// The C extension.
//
// RVC is not a second ISA. Every halfword is a bit-shuffle of the arguments of a 32-bit
// instruction, so the table here is a set of shuffles into `Instr` and the *existing* `encode`
// does the packing. Nothing in this section knows an opcode.
// ---------------------------------------------------------------------------------------------

// region: rvc-fields
/// The sixteen bits, under the names the encoding's rows give them.
#[derive(Clone, Copy)]
pub struct Half(pub u16);

impl Half {
    const fn quadrant(self) -> u16 {
        self.0 & 0b11
    }

    const fn funct3(self) -> u16 {
        (self.0 >> 13) & 0b111
    }

    /// `rd` / `rs1`, the five-bit register.
    const fn reg(self) -> u8 {
        ((self.0 >> 7) & 0b1_1111) as u8
    }

    /// `rd'` / `rs1'` / `rs2'`: three bits naming x8 through x15.
    const fn prime(self) -> u8 {
        8 + ((self.0 >> 2) & 0b111) as u8
    }

    const fn prime_high(self) -> u8 {
        8 + ((self.0 >> 7) & 0b111) as u8
    }

    /// `rs2`, the five-bit source.
    const fn reg2(self) -> u8 {
        ((self.0 >> 2) & 0b1_1111) as u8
    }

    const fn bit(self, n: Word) -> Word {
        ((self.0 as Word) >> n) & 1
    }

    /// CI's six-bit immediate: `inst[12]` and `inst[6:2]`, sign-extended.
    const fn imm6(self) -> i32 {
        let v = (self.bit(12) << 5) | ((self.0 as Word >> 2) & 0b1_1111);
        sign_shift_extend(v, 5)
    }

    /// The shared LW/SW offset in quadrant zero: `inst[5], inst[12:10], inst[6], 00`.
    const fn lw_offset(self) -> i32 {
        let word = (self.bit(5) << 4)
            | (self.bit(12) << 3)
            | (((self.0 as Word >> 10) & 0b11) << 1)
            | self.bit(6);
        (word << 2) as i32
    }

    /// C.ADDI4SPN's immediate: `inst[10:7], inst[12:11], inst[5], inst[6], 00`. The two low zeros
    /// are part of the field, so this is already a byte offset and 1020 is the top of its range.
    const fn addi4spn(self) -> Word {
        (((self.0 as Word >> 7) & 0b1111) << 6)
            | (((self.0 as Word >> 11) & 0b11) << 4)
            | (self.bit(5) << 3)
            | (self.bit(6) << 2)
    }

    /// The CJ displacement, whose bits are deliberately scrambled: `inst[12], inst[8],
    /// inst[10:9], inst[6], inst[7], inst[2], inst[11], inst[5:3], 0`.
    const fn cj_offset(self) -> i32 {
        let v = (self.bit(12) << 11)
            | (self.bit(11) << 4)
            | (((self.0 as Word >> 9) & 0b11) << 8)
            | (self.bit(8) << 10)
            | (self.bit(7) << 6)
            | (self.bit(6) << 7)
            | (((self.0 as Word >> 3) & 0b111) << 1)
            | (self.bit(2) << 5);
        sign_shift_extend(v, 11)
    }

    /// The CB displacement: `inst[12], inst[6:5], inst[2], inst[11:10], inst[4:3], 0`.
    const fn cb_offset(self) -> i32 {
        let v = (self.bit(12) << 8)
            | (((self.0 as Word >> 10) & 0b11) << 3)
            | (((self.0 as Word >> 5) & 0b11) << 6)
            | (((self.0 as Word >> 3) & 0b11) << 1)
            | (self.bit(2) << 5);
        sign_shift_extend(v, 8)
    }

    /// The stack-relative LWSP offset: `inst[3:2], inst[12], inst[6:4], 00`.
    const fn lwsp_offset(self) -> i32 {
        (((((self.0 as Word >> 2) & 0b11) << 4) | (self.bit(12) << 3)
            | ((self.0 as Word >> 4) & 0b111))
            << 2) as i32
    }

    /// The stack-relative SWSP offset: `inst[8:7], inst[12:9], 00`.
    const fn swsp_offset(self) -> i32 {
        let word = (self.bit(8) << 5)
            | (self.bit(7) << 4)
            | ((self.0 as Word >> 9) & 0b1111);
        (word << 2) as i32
    }
}

// endregion: rvc-fields

/// Sign-extend a value whose sign bit is at `top`, as a displacement.
const fn sign_shift_extend(value: Word, top: Word) -> i32 {
    let sign = (value >> top) & 1;
    if sign == 1 {
        (value as i32) - (1 << (top + 1))
    } else {
        value as i32
    }
}

/// A halfword as the instruction it means, or `None` for the encodings this core does not have —
/// the floating-point ones, and the reserved holes.
///
/// Every arm builds a node; `Instr::encode` turns it back into thirty-two bits. A compressed
/// instruction therefore *is* a 32-bit instruction by the time anything executes it, and the
/// simulator has one path through the semantics rather than two.
pub const fn expand(half: u16) -> Option<Instr> {
    let h = Half(half);
    let f3 = h.funct3();
    match h.quadrant() {
        // Quadrant 0: loads and stores off a prime register.
        0b00 => match f3 {
            // C.ADDI4SPN
            0b000 => {
                let imm = h.addi4spn();
                if imm == 0 {
                    None
                } else {
                    Some(Instr::AluImm {
                        k: AluImm::Add,
                        rd: Xreg::new(h.prime()),
                        rs1: Xreg::new(2),
                        imm: Simm(imm as i32),
                    })
                }
            }
            // C.LW
            0b010 => Some(Instr::Load {
                k: Load::W,
                rd: Xreg::new(h.prime()),
                base: Xreg::new(h.prime_high()),
                offset: Simm(h.lw_offset()),
            }),
            // C.SW; `rd'` is the source here, which is why it is read from the other field.
            0b110 => Some(Instr::Store {
                k: Store::W,
                base: Xreg::new(h.prime_high()),
                src: Xreg::new(h.prime()),
                offset: Simm(h.lw_offset()),
            }),
            _ => None,
        },
        // Quadrant 1: immediates, jumps and branches.
        0b01 => match f3 {
            // C.ADDI, and C.NOP when `rd` is zero.
            0b000 => Some(Instr::AluImm {
                k: AluImm::Add,
                rd: Xreg::new(h.reg()),
                rs1: Xreg::new(h.reg()),
                imm: Simm(h.imm6()),
            }),
            // C.JAL: the one instruction RV32C has and RV64C does not.
            0b001 => Some(Instr::Jump {
                rd: Xreg::new(1),
                target: Offset(h.cj_offset()),
            }),
            // C.LI
            0b010 => Some(Instr::AluImm {
                k: AluImm::Add,
                rd: Xreg::new(h.reg()),
                rs1: Xreg::ZERO,
                imm: Simm(h.imm6()),
            }),
            // C.LUI, except that `rd == 2` is C.ADDI16SP sharing the encoding.
            0b011 => {
                if h.reg() == 2 {
                    // nzimm[9:4]: `inst[12], inst[4:3], inst[5], inst[2], inst[6]`. Six bits,
                    // sign-extended to thirty-two by the encoding's own definition — so the
                    // range is -512..496 and not the ±8 KiB the ten documented bits suggest.
                    let v = (h.bit(12) << 5)
                        | (((h.0 as Word >> 3) & 0b11) << 3)
                        | (h.bit(5) << 2)
                        | (h.bit(2) << 1)
                        | h.bit(6);
                    let imm = sign_shift_extend(v, 5) << 4;
                    if imm == 0 {
                        None
                    } else {
                        Some(Instr::AluImm {
                            k: AluImm::Add,
                            rd: Xreg::new(2),
                            rs1: Xreg::new(2),
                            imm: Simm(imm),
                        })
                    }
                } else {
                    let v = (h.bit(12) << 5) | ((h.0 as Word >> 2) & 0b1_1111);
                    let imm = sign_shift_extend(v, 5);
                    if imm == 0 || h.reg() == 0 {
                        None
                    } else {
                        Some(Instr::Upper {
                            k: Upper::Lui,
                            rd: Xreg::new(h.reg()),
                            imm: UImm((imm as Word) << 12),
                        })
                    }
                }
            }
            // C.SRLI, C.SRAI, C.ANDI, and the register-register group sharing bit 12.
            0b100 => match (h.0 >> 10) & 0b11 {
                0b00 => {
                    let shamt = (h.bit(12) << 5) | ((h.0 as Word >> 2) & 0b1_1111);
                    // Bit 5 of the count is a sixty-four-bit shift, which this core does not
                    // have: the same halfword is legal on RV64C and reserved on RV32C.
                    if shamt >= 32 {
                        None
                    } else {
                        Some(Instr::Shift {
                            k: Shift::Srl,
                            rd: Xreg::new(h.prime_high()),
                            rs1: Xreg::new(h.prime_high()),
                            shamt: Shamt(shamt as u8),
                        })
                    }
                }
                0b01 => {
                    let shamt = (h.bit(12) << 5) | ((h.0 as Word >> 2) & 0b1_1111);
                    // Bit 5 of the count is a sixty-four-bit shift, which this core does not
                    // have: the same halfword is legal on RV64C and reserved on RV32C.
                    if shamt >= 32 {
                        None
                    } else {
                        Some(Instr::Shift {
                            k: Shift::Sra,
                            rd: Xreg::new(h.prime_high()),
                            rs1: Xreg::new(h.prime_high()),
                            shamt: Shamt(shamt as u8),
                        })
                    }
                }
                0b10 => Some(Instr::AluImm {
                    k: AluImm::And,
                    rd: Xreg::new(h.prime_high()),
                    rs1: Xreg::new(h.prime_high()),
                    imm: Simm(h.imm6()),
                }),
                // bit 12 set selects the RV64 word forms, which this core does not have; clear,
                // bits 6:5 pick the operation.
                _ => {
                    if h.bit(12) == 1 {
                        return None;
                    }
                    let k = match (h.0 >> 5) & 0b11 {
                        0b00 => Alu::Sub,
                        0b01 => Alu::Xor,
                        0b10 => Alu::Or,
                        _ => Alu::And,
                    };
                    Some(Instr::Alu {
                        k,
                        rd: Xreg::new(h.prime_high()),
                        rs1: Xreg::new(h.prime_high()),
                        rs2: Xreg::new(h.prime()),
                    })
                }
            },
            // C.J
            0b101 => Some(Instr::Jump {
                rd: Xreg::ZERO,
                target: Offset(h.cj_offset()),
            }),
            // C.BEQZ
            0b110 => Some(Instr::Branch {
                k: Branch::Eq,
                rs1: Xreg::new(h.prime_high()),
                rs2: Xreg::ZERO,
                target: Offset(h.cb_offset()),
            }),
            // C.BNEZ
            _ => Some(Instr::Branch {
                k: Branch::Ne,
                rs1: Xreg::new(h.prime_high()),
                rs2: Xreg::ZERO,
                target: Offset(h.cb_offset()),
            }),
        },
        // Quadrant 2: shifts, loads and stores off the stack pointer, and the jump-register group.
        0b10 => match f3 {
            // C.SLLI
            0b000 => {
                let shamt = (h.bit(12) << 5) | ((h.0 as Word >> 2) & 0b1_1111);
                if shamt >= 32 {
                    None
                } else {
                    Some(Instr::Shift {
                        k: Shift::Sll,
                        rd: Xreg::new(h.reg()),
                        rs1: Xreg::new(h.reg()),
                        shamt: Shamt(shamt as u8),
                    })
                }
            }
            // C.LWSP; `rd == 0` is reserved.
            0b010 => {
                if h.reg() == 0 {
                    None
                } else {
                    Some(Instr::Load {
                        k: Load::W,
                        rd: Xreg::new(h.reg()),
                        base: Xreg::new(2),
                        offset: Simm(h.lwsp_offset()),
                    })
                }
            }
            // C.JR, C.MV, C.EBREAK and C.JALR share this encoding via bit 12 and register zero.
            0b100 => {
                if h.bit(12) == 0 {
                    if h.reg2() == 0 {
                        // C.JR: a jump to x0 is reserved.
                        if h.reg() == 0 {
                            None
                        } else {
                            Some(Instr::Jalr {
                                rd: Xreg::ZERO,
                                base: Xreg::new(h.reg()),
                                offset: Simm(0),
                            })
                        }
                    } else {
                        // C.MV
                        Some(Instr::Alu {
                            k: Alu::Add,
                            rd: Xreg::new(h.reg()),
                            rs1: Xreg::ZERO,
                            rs2: Xreg::new(h.reg2()),
                        })
                    }
                } else if h.reg() == 0 && h.reg2() == 0 {
                    Some(Instr::Ebreak)
                } else if h.reg2() == 0 {
                    // C.JALR
                    Some(Instr::Jalr {
                        rd: Xreg::new(1),
                        base: Xreg::new(h.reg()),
                        offset: Simm(0),
                    })
                } else {
                    // C.ADD
                    Some(Instr::Alu {
                        k: Alu::Add,
                        rd: Xreg::new(h.reg()),
                        rs1: Xreg::new(h.reg()),
                        rs2: Xreg::new(h.reg2()),
                    })
                }
            }
            // C.SWSP
            0b110 => Some(Instr::Store {
                k: Store::W,
                base: Xreg::new(2),
                src: Xreg::new(h.reg2()),
                offset: Simm(h.swsp_offset()),
            }),
            _ => None,
        },
        // Quadrant 3 is where the thirty-two-bit instructions live.
        _ => None,
    }
}

/// Turn a matched row into the node its family needs, with the operands that family has.
/// `None` is an encoding the table's row cannot turn into an instruction: a CSR address this
/// machine does not have.
const fn build(op: Op, word: Word, rd: Xreg, rs1: Xreg, rs2: Xreg) -> Option<Instr> {
    match op {
        Op::Upper(k) => Some(Instr::Upper {
            k,
            rd,
            imm: UImm(imm_u(word)),
        }),
        Op::Jump(Jump::Jal) => Some(Instr::Jump {
            rd,
            target: Offset(imm_j(word) as i32),
        }),
        Op::Jump(Jump::Jalr) => Some(Instr::Jalr {
            rd,
            base: rs1,
            offset: Simm(imm_i(word) as i32),
        }),
        Op::Branch(k) => Some(Instr::Branch {
            k,
            rs1,
            rs2,
            target: Offset(imm_b(word) as i32),
        }),
        Op::Load(k) => Some(Instr::Load {
            k,
            rd,
            base: rs1,
            offset: Simm(imm_i(word) as i32),
        }),
        Op::Store(k) => Some(Instr::Store {
            k,
            base: rs1,
            src: rs2,
            offset: Simm(imm_s(word) as i32),
        }),
        Op::AluImm(k) => Some(Instr::AluImm {
            k,
            rd,
            rs1,
            imm: Simm(imm_i(word) as i32),
        }),
        Op::Shift(k) => Some(Instr::Shift {
            k,
            rd,
            rs1,
            shamt: Shamt(((word >> 20) & Shamt::MASK) as u8),
        }),
        Op::Alu(k) => Some(Instr::Alu { k, rd, rs1, rs2 }),
        Op::Mul(k) => Some(Instr::Mul { k, rd, rs1, rs2 }),
        Op::Amo(k) => Some(Instr::Amo { k, rd, rs1, rs2 }),
        Op::Csr(k) => {
            // The row matched on funct3; the CSR address is the rest of the word, and this
            // machine only has the ones in `Csr`.
            let csr = match Csr::from_address(word >> 20) {
                Some(csr) => csr,
                None => return None,
            };
            if k.immediate() {
                Some(Instr::CsrImm {
                    k,
                    rd,
                    csr,
                    zimm: rs1.number(),
                })
            } else {
                Some(Instr::Csr {
                    k,
                    rd,
                    csr,
                    src: rs1,
                })
            }
        }
        Op::Misc(Misc::Fence) => Some(Instr::Fence { imm: imm_i(word) }),
        Op::Misc(Misc::Ecall) => Some(Instr::Ecall),
        Op::Misc(Misc::Ebreak) => Some(Instr::Ebreak),
        Op::Misc(Misc::Mret) => Some(Instr::Mret),
    }
}

const fn matches_opt(got: Option<Word>, want: Word) -> bool {
    match got {
        None => true,
        Some(w) => w == want,
    }
}

/// A disassembly, for traces and tests. Wrong is better than silent, so unknown words say so.
#[cfg(feature = "std")]
pub fn disassemble(word: Word) -> String {
    match decode(word) {
        Ok(instr) => instr.to_string(),
        Err(_) => format!("{word:08x} .word"),
    }
}

/// Drive a future to completion on this thread.
///
/// This is the entire runtime, and its size is the point: an interpreter whose only suspension
/// points are bus transactions needs nothing but a poll loop. In the machine model that loop *is*
/// the clock — one poll per cycle — which is why the CPU and this function are the same idea.
///
/// A bus that stalls returns `Poll::Pending` and the caller re-polls, so a memory latency is
/// modelled by not being ready rather than by a cycle counter bolted onto the interpreter.
#[cfg(feature = "std")]
pub fn block_on<F: core::future::Future>(future: F) -> F::Output {
    drive(future).0
}

/// The same loop, saying how many edges it took.
///
/// The CPU is the driver here — [`Cpu::step`] calls this — so the count belongs to the
/// instruction that spent it, not to a counter beside the interpreter.
fn drive<F: core::future::Future>(future: F) -> (F::Output, u64) {
    let mut future = core::pin::pin!(future);
    let waker = core::task::Waker::noop();
    let mut cx = core::task::Context::from_waker(waker);
    let mut edges = 0u64;
    loop {
        edges += 1;
        if let core::task::Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return (out, edges);
        }
    }
}

pub trait Bus {
    fn read8(&mut self, addr: Addr) -> impl core::future::Future<Output = Word>;
    fn read16(&mut self, addr: Addr) -> impl core::future::Future<Output = Word>;
    fn read32(&mut self, addr: Addr) -> impl core::future::Future<Output = Word>;
    fn write8(&mut self, addr: Addr, value: Word) -> impl core::future::Future<Output = ()>;
    fn write16(&mut self, addr: Addr, value: Word) -> impl core::future::Future<Output = ()>;
    fn write32(&mut self, addr: Addr, value: Word) -> impl core::future::Future<Output = ()>;
    /// Observe an instruction only after its complete fetch has succeeded.
    fn fetched(&mut self, _word: Word) {}
}

/// The architectural state: the register file and the program counter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cpu {
    pub regs: [Word; 32],
    pub pc: Addr,
    /// The address `lr.w` reserved, if any. `sc.w` succeeds only for this address.
    pub reservation: Option<Addr>,
    /// The machine-mode CSRs. Trap entry writes them; the CSR instructions are the only other
    /// way in.
    pub csrs: Csrs,
    /// Instructions retired, for traces and for the differential harness.
    pub retired: u64,
    /// Trap entered by the most recent step, including traps delivered to a handler.
    pub last_trap: Option<Trap>,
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
            pc: Addr::ZERO,
            reservation: None,
            csrs: Csrs {
                mstatus: Mstatus(0),
                mie: 0,
                mtvec: 0,
                mscratch: 0,
                mepc: 0,
                mcause: 0,
                mtval: 0,
                mip: 0,
                pmp: pmp::CsrState::new(),
            },
            retired: 0,
            last_trap: None,
        }
    }

    /// Read a register. `x0` is always zero.
    fn get(&self, reg: Xreg) -> Word {
        self.regs[reg.index()]
    }

    /// Write a register. A write to `x0` is dropped, here and only here.
    fn set(&mut self, reg: Xreg, value: Word) {
        if reg != Xreg::ZERO {
            self.regs[reg.index()] = value;
        }
    }

    fn check_access(&self, addr: Addr, size: u64, access: pmp::Access) -> Result<(), Trap> {
        let fault = match access {
            pmp::Access::Execute => Trap::InstructionAccessFault(addr),
            pmp::Access::Read => Trap::LoadAccessFault(addr),
            pmp::Access::Write => Trap::StoreAccessFault(addr),
        };
        match self.csrs.pmp.check(access, addr.get(), size) {
            Ok(pmp::Decision::Allow) => Ok(()),
            Ok(pmp::Decision::Deny(_)) | Err(pmp::Invalid::AccessRange) => Err(fault),
            other => panic!("invalid Pocket PMP state: {other:?}"),
        }
    }

    /// A device asks for an interrupt. The bit stays set until the handler deals with the device,
    /// which is why this is separate from the enable in `mie`.
    pub fn raise(&mut self, irq: Interrupt) {
        self.csrs.mip |= irq.bit();
    }

    /// A device stops asking.
    pub fn clear(&mut self, irq: Interrupt) {
        self.csrs.mip &= !irq.bit();
    }

    /// Read one instruction, and say how long it was.
    ///
    /// The two decoders are told apart by two bits, and that is the only place in the core that
    /// knows a compressed instruction is shorter: everything downstream sees an `Instr`.
    pub async fn fetch(&mut self, bus: &mut impl Bus) -> Result<(Instr, Word), Trap> {
        self.fetch_in(RV32IM, bus).await
    }

    /// Fetch against a named table, which is how a machine that is not this one decodes: the
    /// table is data, so an executor does not need a width to read it — only a table.
    #[cfg_attr(
        feature = "trace",
        tracing::instrument(
            name = "fetch",
            skip_all,
            fields(detail = %format_args!("{:#010x}", self.pc.word()))
        )
    )]
    pub async fn fetch_in(
        &mut self,
        table: &[Class],
        bus: &mut impl Bus,
    ) -> Result<(Instr, Word), Trap> {
        if self.pc.get() & 1 != 0 {
            return Err(Trap::InstructionMisaligned(self.pc));
        }
        self.check_access(self.pc, 2, pmp::Access::Execute)?;
        let half = bus.read16(self.pc).await as u16;
        if half & 0b11 != 0b11 {
            bus.fetched(half as Word);
            return match expand(half) {
                Some(instr) => Ok((instr, 2)),
                None => Err(Trap::Illegal(half as Word)),
            };
        }
        self.check_access(self.pc, 4, pmp::Access::Execute)?;
        let word = bus.read32(self.pc).await;
        bus.fetched(word);
        decode_in(table, word).map(|instr| (instr, 4))
    }

    /// Take a trap: record where we were, then jump to `mtvec`.
    ///
    /// With `mtvec` unset there is no handler, and a trap is reported to the caller instead — which
    /// is what a boot program wants, because a trap before the handler exists is a bug.
    pub fn enter(&mut self, trap: Trap) -> Result<(), Trap> {
        self.last_trap = Some(trap);
        if self.csrs.mtvec == 0 {
            return Err(trap);
        }
        self.csrs.mepc = self.pc.word();
        self.csrs.mcause = trap.cause();
        self.csrs.mtval = trap.value();
        self.csrs.mstatus = self.csrs.mstatus.enter_trap();
        self.pc = Addr::from_word(self.csrs.mtvec).align_down(4);
        Ok(())
    }

    /// Execute one instruction. `Err` is a trap with no handler installed.
    ///
    /// The CPU drives its own bus: this is the loop, not a thing that needs a loop around it. There
    /// is nothing for an outside executor to schedule — `&mut self` means two steps can never be in
    /// flight — so the clock lives where the hardware puts it.
    pub fn step(&mut self, bus: &mut impl Bus) -> Result<(), Trap> {
        self.step_cycles(bus).0
    }

    /// The same, saying how many clock edges the instruction took.
    pub fn step_cycles(&mut self, bus: &mut impl Bus) -> (Result<(), Trap>, u64) {
        drive(self.step_async(bus))
    }

    /// One instruction as a state machine: the composition, with its suspensions left to whoever
    /// drives it. [`Cpu::step`] is that driver.
    ///
    /// The whole of one instruction is a span when tracing is on: `detail` carries its `pc`, which
    /// is the one field a timeline wants.
    #[cfg_attr(
        feature = "trace",
        tracing::instrument(
            name = "step",
            skip_all,
            fields(detail = %format_args!("pc {:#010x}", self.pc.word()))
        )
    )]
    pub async fn step_async(&mut self, bus: &mut impl Bus) -> Result<(), Trap> {
        self.step_in_async(RV32IM, bus).await
    }

    /// Execute one instruction of a named table.
    ///
    /// The table is a parameter because it is data: `RV64IM` decodes here too, and the arms that
    /// this register file cannot hold say so by name rather than by quietly keeping half.
    pub fn step_in(&mut self, table: &[Class], bus: &mut impl Bus) -> Result<(), Trap> {
        self.step_in_cycles(table, bus).0
    }

    /// The same for a named table, saying how many edges it took.
    pub fn step_in_cycles(
        &mut self,
        table: &[Class],
        bus: &mut impl Bus,
    ) -> (Result<(), Trap>, u64) {
        drive(self.step_in_async(table, bus))
    }

    /// One instruction of a named table, as a state machine.
    pub async fn step_in_async(
        &mut self,
        table: &[Class],
        bus: &mut impl Bus,
    ) -> Result<(), Trap> {
        self.last_trap = None;
        // An interrupt lands between instructions, so `mepc` names the instruction that has not
        // run yet and a resume re-runs it.
        if let Some(irq) = self.csrs.taken() {
            return self.enter(Trap::Interrupt(irq));
        }
        let (instr, len) = match self.fetch_in(table, bus).await {
            Ok(fetched) => fetched,
            Err(trap) => return self.enter(trap),
        };

        let mut next = self.pc.add(len);

        // One arm per node, and the operands are already the ones the node has. No field is
        // read that the instruction does not own.
        match instr {
            Instr::Upper { k, rd, imm } => {
                let value = match k {
                    Upper::Lui => imm.0,
                    Upper::Auipc => self.pc.add(imm.0).word(),
                };
                self.set(rd, value);
            }
            Instr::Jump { rd, target } => {
                self.set(rd, next.word());
                next = self.pc.add(target.0 as Word);
            }
            Instr::Jalr { rd, base, offset } => {
                let target = Addr::from_word(self.get(base).wrapping_add(offset.0 as Word))
                    .align_down(2);
                self.set(rd, next.word());
                next = target;
            }
            Instr::Branch {
                k,
                rs1,
                rs2,
                target,
            } => {
                let (a, b) = (self.get(rs1), self.get(rs2));
                let taken = match k {
                    Branch::Eq => a == b,
                    Branch::Ne => a != b,
                    Branch::Lt => (a as i32) < (b as i32),
                    Branch::Ge => (a as i32) >= (b as i32),
                    Branch::Ltu => a < b,
                    Branch::Geu => a >= b,
                };
                if taken {
                    next = self.pc.add(target.0 as Word);
                }
            }
            Instr::Load {
                k,
                rd,
                base,
                offset,
            } => {
                let addr = self.get(base).wrapping_add(offset.0 as Word);
                if let Err(trap) = k.exec(self, bus, rd, addr, 0).await {
                    return self.enter(trap);
                }
            }
            Instr::Store {
                k,
                base,
                src,
                offset,
            } => {
                let addr = self.get(base).wrapping_add(offset.0 as Word);
                let value = self.get(src);
                if let Err(trap) = k.exec(self, bus, Xreg::ZERO, addr, value).await {
                    return self.enter(trap);
                }
            }
            // The value classes carry no semantics here: each operator's impl says what it
            // does, and this is the dispatch. `b` is the second operand in whatever form the
            // class takes it — a register, an immediate, a shift amount.
            Instr::AluImm { k, rd, rs1, imm } => {
                let (a, b) = (self.get(rs1), imm.0 as Word);
                k.exec(self, bus, rd, a, b).await?;
            }
            Instr::Shift { k, rd, rs1, shamt } => {
                let (a, b) = (self.get(rs1), shamt.0 as Word);
                k.exec(self, bus, rd, a, b).await?;
            }
            Instr::Alu { k, rd, rs1, rs2 } => {
                let (a, b) = (self.get(rs1), self.get(rs2));
                k.exec(self, bus, rd, a, b).await?;
            }
            Instr::Mul { k, rd, rs1, rs2 } => {
                let (a, b) = (self.get(rs1), self.get(rs2));
                k.exec(self, bus, rd, a, b).await?;
            }
            Instr::Amo { k, rd, rs1, rs2 } => {
                let addr = Addr::from_word(self.get(rs1));
                if matches!(k, Amo::LrD | Amo::ScD | Amo::SwapD | Amo::AddD | Amo::XorD
                    | Amo::AndD | Amo::OrD | Amo::MinD | Amo::MaxD | Amo::MinuD | Amo::MaxuD) {
                    needs_a_wider_machine();
                }
                let is_lr = k == Amo::Lr;
                if addr.get() & 3 != 0 {
                    return self.enter(if is_lr {
                        Trap::LoadMisaligned(addr)
                    } else {
                        Trap::StoreMisaligned(addr)
                    });
                }
                if is_lr {
                    if let Err(trap) = self.check_access(addr, 4, pmp::Access::Read) {
                        return self.enter(trap);
                    }
                } else {
                    if let Err(trap) = self.check_access(addr, 4, pmp::Access::Write) {
                        return self.enter(trap);
                    }
                    if k != Amo::Sc
                        && self.check_access(addr, 4, pmp::Access::Read).is_err()
                    {
                        return self.enter(Trap::StoreAccessFault(addr));
                    }
                }
                // The reservation is the whole of lr/sc's machinery, and it is one word of state.
                let reserved = self.reservation == Some(addr);
                let value = match k {
                    Amo::Lr => {
                        self.reservation = Some(addr);
                        bus.read32(addr).await
                    }
                    Amo::Sc => {
                        // Success writes and clears; failure leaves memory alone and says so in
                        // `rd`, which is the only way a program finds out.
                        let ok = reserved;
                        if ok {
                            bus.write32(addr, self.get(rs2)).await;
                            self.reservation = None;
                        }
                        ok as Word
                    }
                    Amo::LrD
                    | Amo::ScD
                    | Amo::SwapD
                    | Amo::AddD
                    | Amo::XorD
                    | Amo::AndD
                    | Amo::OrD
                    | Amo::MinD
                    | Amo::MaxD
                    | Amo::MinuD
                    | Amo::MaxuD => needs_a_wider_machine(),
                    _ => {
                        // Read, combine, write — the read-modify-write the A extension exists for.
                        let old = bus.read32(addr).await;
                        let other = self.get(rs2);
                        let new = match k {
                            Amo::Swap => other,
                            Amo::Add => old.wrapping_add(other),
                            Amo::Xor => old ^ other,
                            Amo::And => old & other,
                            Amo::Or => old | other,
                            Amo::Min => (old as i32).min(other as i32) as Word,
                            Amo::Max => (old as i32).max(other as i32) as Word,
                            Amo::Minu => old.min(other),
                            Amo::Maxu => old.max(other),
                            // `lr`/`sc` are above, and the doubleword forms never reach here.
                            _ => unreachable_is_a_table_bug(),
                        };
                        bus.write32(addr, new).await;
                        old
                    }
                };
                self.set(rd, value);
            }
            Instr::Csr { k, rd, csr, src } => {
                let old = self.csrs.read(csr);
                let value = self.get(src);
                self.csrs.write(csr, csr_write(k, old, value));
                // csrrw always writes rd; the other two write it only when rs1 is not x0, which
                // is how the ISA spells "read without modifying".
                if k != CsrOp::Rw || rd != Xreg::ZERO {
                    self.set(rd, old);
                }
            }
            Instr::CsrImm { k, rd, csr, zimm } => {
                let old = self.csrs.read(csr);
                // The immediate forms zero-extend the five-bit field, and csrrwi treats a zero
                // zimm as "do not write", exactly as rs1 = x0 does for csrrw.
                self.csrs.write(csr, csr_write(k, old, zimm as Word));
                if k != CsrOp::Rwi || rd != Xreg::ZERO {
                    self.set(rd, old);
                }
            }
            Instr::Mret => {
                // Privilege levels arrive with the privilege model; until then `mret` returns to
                // the machine mode it never left, and only the enable bits move.
                self.csrs.mstatus = self.csrs.mstatus.leave_trap();
                next = Addr::from_word(self.csrs.mepc);
            }
            Instr::Fence { .. } => {}
            Instr::Ecall => return self.enter(Trap::Ecall),
            Instr::Ebreak => return self.enter(Trap::Ebreak),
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
    /// A word for a row, built from the row's own discriminators.
    ///
    /// The exception is the CSR family: its "immediate" is a CSR address, and only the addresses
    /// the machine has will decode, so the sample uses `mscratch`.
    pub fn sample_word(class: &Class, row: &Row) -> Word {
        let funct3 = row.funct3.unwrap_or(0);
        let high = match row.op {
            Op::Csr(_) => Csr::Mscratch.address(),
            _ => row.high(),
        };
        (high << 20) | (2 << 15) | (funct3 << 12) | (1 << 7) | class.opcode
    }

    pub struct Ram {
        pub bytes: Vec<u8>,
        pub out: Vec<u8>,
    }

    impl Ram {
        pub fn new(size: usize) -> Self {
            Ram {
                bytes: vec![0; size],
                out: Vec::new(),
            }
        }

        /// Load words starting at a word index, for placing a handler away from the entry.
        pub fn load_words_at(&mut self, index: usize, words: &[Word]) {
            for (i, w) in words.iter().enumerate() {
                let at = (index + i) * 4;
                self.bytes[at..at + 4].copy_from_slice(&w.to_le_bytes());
            }
        }

        pub fn load_words(&mut self, words: &[Word]) {
            for (i, w) in words.iter().enumerate() {
                self.bytes[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
            }
        }
    }

    impl Bus for Ram {
        async fn read8(&mut self, a: Addr) -> Word {
            self.bytes[a.get() as usize] as Word
        }
        async fn read16(&mut self, a: Addr) -> Word {
            let a = a.get() as usize;
            u16::from_le_bytes([self.bytes[a], self.bytes[a + 1]]) as Word
        }
        async fn read32(&mut self, a: Addr) -> Word {
            let a = a.get() as usize;
            Word::from_le_bytes(self.bytes[a..a + 4].try_into().unwrap())
        }
        async fn write8(&mut self, a: Addr, v: Word) {
            self.bytes[a.get() as usize] = v as u8;
            if (0x1000..0x2000).contains(&a.get()) {
                self.out.push(v as u8);
            }
        }
        async fn write16(&mut self, a: Addr, v: Word) {
            let a = a.get() as usize;
            self.bytes[a..a + 2].copy_from_slice(&(v as u16).to_le_bytes());
        }
        async fn write32(&mut self, a: Addr, v: Word) {
            let a = a.get() as usize;
            self.bytes[a..a + 4].copy_from_slice(&v.to_le_bytes());
        }
    }

    const fn lui(rd: Word, imm20: Word) -> Word {
        (imm20 << 12) | (rd << 7) | 0x37
    }
    const fn addi(rd: Word, rs1: Word, imm: i32) -> Word {
        ((imm as Word & 0xfff) << 20) | (rs1 << 15) | (rd << 7) | 0x13
    }
    const fn sb(rs2: Word, rs1: Word, imm: i32) -> Word {
        let imm = imm as Word & 0xfff;
        ((imm >> 5) << 25) | (rs2 << 20) | (rs1 << 15) | ((imm & 0x1f) << 7) | 0x23
    }
    const fn beq(rs1: Word, rs2: Word, imm: i32) -> Word {
        let imm = imm as Word;
        (((imm >> 12) & 1) << 31)
            | (((imm >> 5) & 0x3f) << 25)
            | (rs2 << 20)
            | (rs1 << 15)
            | (((imm >> 1) & 0xf) << 8)
            | (((imm >> 11) & 1) << 7)
            | 0x63
    }

    /// Every row is distinguishable from every other. This is what a count protects, and unlike
    /// a count it does not need editing when an extension lands.
    #[test]
    fn every_row_has_a_unique_encoding() {
        // Everything that tells one row from another.
        type Encoding = (Word, Option<Word>, Option<Word>, Option<Word>);
        let mut seen: Vec<Encoding> = Vec::new();
        for class in RV32IM {
            for row in class.rows {
                let key = (class.opcode, row.funct3, Some(row.high()), None);
                assert!(
                    !seen.contains(&key),
                    "{} duplicates another row's encoding",
                    row.op.name()
                );
                seen.push(key);
            }
        }
        assert_eq!(seen.len(), count(), "count() walks the same rows");
    }

    /// Every row decodes to itself, from a word built out of that row's own discriminators.
    ///
    /// This is the test that keeps the table honest: a wrong funct3, a missing funct7 or a
    /// forgotten immediate shows up as a row that cannot find itself.
    #[test]
    fn every_row_decodes_to_itself() {
        for class in RV32IM {
            for row in class.rows {
                let word = sample_word(class, row);
                let d = decode(word)
                    .unwrap_or_else(|e| panic!("{} did not decode: {e:?}", row.op.name()));
                assert_eq!(d.op(), row.op, "{} decoded as {d:?}", row.op.name());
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

        assert_eq!(decode(w_beq).unwrap().op().name(), "beq");
        assert_eq!(decode(w_bne).unwrap().op().name(), "bne");
        assert_eq!(decode_in(ONE_BRANCH, w_beq).unwrap().op().name(), "beq");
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
        assert!(matches!(d, Instr::AluImm { imm: Simm(-1), .. }), "{d:?}");
        // lui x1, 0x80000
        let d = decode(0x8000_00b7).unwrap();
        assert!(
            matches!(
                d,
                Instr::Upper {
                    imm: UImm(0x8000_0000),
                    ..
                }
            ),
            "{d:?}"
        );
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
        ram.load_words(&program);
        let mut cpu = Cpu::new();
        for _ in 0..100 {
            let _ = cpu.step(&mut ram);
        }
        assert_eq!(ram.out, b"Hi\n");
        assert_eq!(cpu.pc.word(), 36, "spinning on the last instruction");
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
        ram.load_words(&program);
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
        ram.load_words(&program);
        let mut cpu = Cpu::new();
        cpu.step(&mut ram).unwrap();
        assert_eq!(cpu.step(&mut ram), Err(Trap::LoadMisaligned(Addr(2))));
    }

    struct Observed {
        ram: Ram,
        calls: Vec<(char, Addr, u8)>,
    }

    impl Bus for Observed {
        async fn read8(&mut self, a: Addr) -> Word {
            self.calls.push(('r', a, 1));
            self.ram.read8(a).await
        }
        async fn read16(&mut self, a: Addr) -> Word {
            self.calls.push(('r', a, 2));
            self.ram.read16(a).await
        }
        async fn read32(&mut self, a: Addr) -> Word {
            self.calls.push(('r', a, 4));
            self.ram.read32(a).await
        }
        async fn write8(&mut self, a: Addr, v: Word) {
            self.calls.push(('w', a, 1));
            self.ram.write8(a, v).await;
        }
        async fn write16(&mut self, a: Addr, v: Word) {
            self.calls.push(('w', a, 2));
            self.ram.write16(a, v).await;
        }
        async fn write32(&mut self, a: Addr, v: Word) {
            self.calls.push(('w', a, 4));
            self.ram.write32(a, v).await;
        }
    }

    fn observed(words: &[Word]) -> Observed {
        let mut ram = Ram::new(0x1000);
        ram.load_words(words);
        Observed { ram, calls: Vec::new() }
    }

    fn set_pmp(cpu: &mut Cpu, addr: Word, cfg: Word) {
        cpu.csrs.write(Csr::from_address(pmp::ADDRESS_BASE).unwrap(), addr);
        cpu.csrs.write(Csr::from_address(pmp::CONFIG_BASE).unwrap(), cfg);
    }

    #[test]
    fn executing_csr_setup_denies_loads_and_stores_without_bus_effects() {
        let csr = |address| Instr::Csr {
            k: CsrOp::Rw,
            rd: Xreg::ZERO,
            csr: Csr::from_address(address).unwrap(),
            src: Xreg::new(1),
        }.encode();
        let load = Instr::Load {
            k: Load::W, rd: Xreg::new(3), base: Xreg::new(2), offset: Simm(0),
        }.encode();
        let store = Instr::Store {
            k: Store::W, base: Xreg::new(2), src: Xreg::new(3), offset: Simm(0),
        }.encode();
        for (instruction, cause) in [(load, 5), (store, 7)] {
            let mut bus = observed(&[
                addi(1, 0, 0x40), csr(pmp::ADDRESS_BASE),
                addi(1, 0, 0x90), csr(pmp::CONFIG_BASE),
                addi(2, 0, 0x100), instruction,
            ]);
            let mut cpu = Cpu::new();
            cpu.csrs.mtvec = 0x200;
            cpu.regs[3] = 0x1234;
            for _ in 0..5 { cpu.step(&mut bus).unwrap(); }
            bus.calls.clear();
            cpu.step(&mut bus).unwrap();
            assert_eq!((cpu.csrs.mcause, cpu.csrs.mtval, cpu.csrs.mepc), (cause, 0x100, 20));
            assert_eq!((cpu.pc.word(), cpu.retired, cpu.regs[3]), (0x200, 5, 0x1234));
            assert_eq!(bus.calls, [('r', Addr(20), 2), ('r', Addr(20), 4)]);
            assert_eq!(&bus.ram.bytes[0x100..0x104], &[0; 4]);
            cpu.csrs.write(Csr::from_address(pmp::CONFIG_BASE).unwrap(), 0);
            assert_eq!(cpu.csrs.read(Csr::from_address(pmp::CONFIG_BASE).unwrap()), 0x90);
        }
    }

    #[test]
    fn fetch_checks_each_actual_physical_operation() {
        let mut cpu = Cpu::new();
        let mut bus = observed(&[addi(1, 0, 1)]);
        set_pmp(&mut cpu, 0, 0x90);
        assert_eq!(cpu.step(&mut bus), Err(Trap::InstructionAccessFault(Addr(0))));
        assert!(bus.calls.is_empty());

        let mut cpu = Cpu::new();
        let mut bus = observed(&[]);
        bus.ram.bytes[0x102..0x106].copy_from_slice(&addi(1, 0, 1).to_le_bytes());
        cpu.pc = Addr(0x102);
        cpu.csrs.mtvec = 0x200;
        set_pmp(&mut cpu, 0x40, 0x94);
        cpu.step(&mut bus).unwrap();
        assert_eq!(bus.calls, [('r', Addr(0x102), 2)]);
        assert_eq!((cpu.csrs.mcause, cpu.csrs.mtval, cpu.csrs.mepc), (1, 0x102, 0x102));
        assert_eq!(cpu.retired, 0);

        let mut cpu = Cpu::new();
        let mut bus = observed(&[]);
        bus.ram.bytes[0x102..0x104].copy_from_slice(&0x0001u16.to_le_bytes());
        cpu.pc = Addr(0x102);
        set_pmp(&mut cpu, 0x40, 0x94);
        cpu.step(&mut bus).unwrap();
        assert_eq!(cpu.pc, Addr(0x104));
        assert_eq!(bus.calls, [('r', Addr(0x102), 2)]);
    }

    #[test]
    fn atomic_checks_precede_reservations_and_bus_transactions() {
        for (op, cfg, expected) in [
            (Amo::Lr, 0x90, Trap::LoadAccessFault(Addr(0x100))),
            (Amo::Sc, 0x91, Trap::StoreAccessFault(Addr(0x100))),
            (Amo::Swap, 0x94, Trap::StoreAccessFault(Addr(0x100))),
        ] {
            let instruction = Instr::Amo {
                k: op, rd: Xreg::new(3), rs1: Xreg::new(2), rs2: Xreg::new(4),
            }.encode();
            let mut bus = observed(&[instruction]);
            let mut cpu = Cpu::new();
            cpu.regs[2] = 0x100;
            cpu.regs[3] = 42;
            cpu.reservation = Some(Addr(0x100));
            set_pmp(&mut cpu, 0x40, cfg);
            assert_eq!(cpu.step(&mut bus), Err(expected));
            assert_eq!(bus.calls, [('r', Addr(0), 2), ('r', Addr(0), 4)]);
            assert_eq!(cpu.regs[3], 42);
            assert_eq!(cpu.reservation, Some(Addr(0x100)));
            assert_eq!(cpu.retired, 0);
        }
    }

    #[test]
    fn executable_load_store_widths_obey_locked_and_unlocked_permissions() {
        let loads = [(Load::B, 1), (Load::Bu, 1), (Load::H, 2), (Load::Hu, 2), (Load::W, 4)];
        for (op, size) in loads {
            for (cfg, allowed) in [(0x90, false), (0x91, true), (0x10, true)] {
                let word = Instr::Load {
                    k: op, rd: Xreg::new(3), base: Xreg::new(2), offset: Simm(0),
                }.encode();
                let mut bus = observed(&[word]);
                bus.ram.bytes[0x100..0x104].copy_from_slice(&0x0102_0304u32.to_le_bytes());
                let mut cpu = Cpu::new();
                cpu.regs[2] = 0x100;
                cpu.regs[3] = 99;
                set_pmp(&mut cpu, 0x40, cfg);
                let result = cpu.step(&mut bus);
                if allowed {
                    assert_eq!(result, Ok(()));
                    assert_eq!(bus.calls.last(), Some(&('r', Addr(0x100), size)));
                    assert_eq!(cpu.regs[3] & 0xff, 4);
                } else {
                    assert_eq!(result, Err(Trap::LoadAccessFault(Addr(0x100))));
                    assert_eq!(bus.calls.len(), 2);
                    assert_eq!(cpu.regs[3], 99);
                }
            }
        }
        for (op, size) in [(Store::B, 1), (Store::H, 2), (Store::W, 4)] {
            for (cfg, allowed) in [(0x91, false), (0x93, true), (0x10, true)] {
                let word = Instr::Store {
                    k: op, base: Xreg::new(2), src: Xreg::new(3), offset: Simm(0),
                }.encode();
                let mut bus = observed(&[word]);
                let mut cpu = Cpu::new();
                cpu.regs[2] = 0x100;
                cpu.regs[3] = 0x0102_0304;
                set_pmp(&mut cpu, 0x40, cfg);
                let result = cpu.step(&mut bus);
                if allowed {
                    assert_eq!(result, Ok(()));
                    assert_eq!(bus.calls.last(), Some(&('w', Addr(0x100), size)));
                    assert_eq!(bus.ram.bytes[0x100], 4);
                } else {
                    assert_eq!(result, Err(Trap::StoreAccessFault(Addr(0x100))));
                    assert_eq!(bus.calls.len(), 2);
                    assert_eq!(&bus.ram.bytes[0x100..0x104], &[0; 4]);
                }
            }
        }
    }

    #[test]
    fn atomic_misalignment_takes_priority_without_touching_data_bus() {
        for (op, expected) in [
            (Amo::Lr, Trap::LoadMisaligned(Addr(0x101))),
            (Amo::Sc, Trap::StoreMisaligned(Addr(0x101))),
            (Amo::Add, Trap::StoreMisaligned(Addr(0x101))),
        ] {
            let word = Instr::Amo {
                k: op, rd: Xreg::new(3), rs1: Xreg::new(2), rs2: Xreg::new(4),
            }.encode();
            let mut bus = observed(&[word]);
            let mut cpu = Cpu::new();
            cpu.regs[2] = 0x101;
            set_pmp(&mut cpu, 0x40, 0x90);
            assert_eq!(cpu.step(&mut bus), Err(expected));
            assert_eq!(bus.calls.len(), 2);
        }
    }
}

#[cfg(test)]
mod compile_time {
    use super::*;

    /// The decoder runs at compile time, so a table can be checked where it is written and a
    /// generated file can name its instructions without waiting for a run.
    const BEQ_WORD: Word = 0b1100011;
    const DECODED: Instr = match decode(BEQ_WORD) {
        Ok(d) => d,
        Err(_) => panic!("beq does not decode"),
    };
    const BEQ_NAME: &str = DECODED.op().name();

    /// A bus that is not ready straight away.
    ///
    /// This is the whole reason the CPU drives: a latency is visible as *edges*, and the count
    /// comes back from the instruction that spent it rather than from a counter beside it.
    struct Slow {
        bytes: [u8; 16],
        latency: u32,
        outstanding: u32,
    }

    impl Slow {
        fn new(word: Word, latency: u32) -> Self {
            let mut bytes = [0u8; 16];
            bytes[..4].copy_from_slice(&word.to_le_bytes());
            Slow {
                bytes,
                latency,
                outstanding: 0,
            }
        }

        /// One edge of the transaction, which is one `Pending`.
        async fn stall(&mut self) {
            core::future::poll_fn(|cx| {
                if self.outstanding == 0 {
                    core::task::Poll::Ready(())
                } else {
                    self.outstanding -= 1;
                    cx.waker().wake_by_ref();
                    core::task::Poll::Pending
                }
            })
            .await
        }

        fn read(&self, a: usize, n: usize) -> Word {
            let mut v = 0;
            for i in 0..n {
                v |= (self.bytes[a + i] as Word) << (8 * i);
            }
            v
        }
    }

    impl Bus for Slow {
        async fn read8(&mut self, a: Addr) -> Word {
            self.outstanding = self.latency;
            self.stall().await;
            self.read(a.get() as usize, 1)
        }
        async fn read16(&mut self, a: Addr) -> Word {
            self.outstanding = self.latency;
            self.stall().await;
            self.read(a.get() as usize, 2)
        }
        async fn read32(&mut self, a: Addr) -> Word {
            self.outstanding = self.latency;
            self.stall().await;
            self.read(a.get() as usize, 4)
        }
        async fn write8(&mut self, _a: Addr, _v: Word) {}
        async fn write16(&mut self, _a: Addr, _v: Word) {}
        async fn write32(&mut self, _a: Addr, _v: Word) {}
    }

    /// The CPU is the driver, so an instruction's stalls are the instruction's cycles.
    #[test]
    fn a_stalling_bus_costs_the_instruction_edges() {
        // `addi x1, x0, 1` — one fetch, no operands, so every edge is the fetch's.
        let word = (1 << 20) | (0 << 15) | (0 << 12) | (1 << 7) | 0b0010011;
        let edges = |latency| {
            let mut bus = Slow::new(word, latency);
            let mut cpu = Cpu::new();
            let (result, cycles) = cpu.step_cycles(&mut bus);
            result.expect("the instruction runs");
            cycles
        };
        let (quick, slow) = (edges(0), edges(4));
        assert!(slow > quick, "a slower bus must cost more edges: {slow} vs {quick}");
        // The fetch reads a halfword and then the word, so a latency of four is eight edges.
        assert_eq!(slow - quick, 8, "two fetches at four edges each");
    }

    #[test]
    fn the_decoder_is_const() {
        assert_eq!(BEQ_NAME, "beq");
        assert!(matches!(
            DECODED,
            Instr::Branch {
                target: Offset(0),
                ..
            }
        ));

        // And a bad word is a compile-time answer too, not a runtime surprise.
        const BAD: Result<Instr, Trap> = decode(0);
        assert!(BAD.is_err());
    }
}

#[cfg(test)]
mod second_table {
    use super::*;

    /// The rows of a table, flattened: what an "is this the same instruction" question needs.
    fn rows(table: &[Class]) -> Vec<(Word, &'static str, Option<Word>, Option<Word>)> {
        let mut out = Vec::new();
        for class in table {
            for row in class.rows {
                out.push((class.opcode, row.op.name(), row.funct3, row.funct7));
            }
        }
        out
    }

    /// The second table is the first one plus rows, not a second description of one machine:
    /// every instruction the thirty-two-bit table decodes is decodable here too, and the extra
    /// twenty-eight are the ones a wide word has.
    #[test]
    fn the_second_table_contains_the_first() {
        let small = rows(RV32IM);
        let wide = rows(RV64IM);
        for row in &small {
            assert!(wide.contains(row), "RV64IM lost {row:?}");
        }
        assert_eq!(wide.len(), small.len() + 28);
        assert_eq!(count_of(RV64IM), count_of(RV32IM) + 28);
    }

    /// Encodings taken from the manual, not from the encoder: the decoder agrees with the
    /// document, and the encoder agrees with the decoder.
    #[test]
    fn the_wide_rows_decode() {
        let cases: &[(Word, &str)] = &[
            (0x0081_3503, "ld x10, 8(x2)"),
            (0x0081_6503, "lwu x10, 8(x2)"),
            (0x00a1_3423, "sd x10, 8(x2)"),
            (0x0015_051b, "addiw x10, x10, 1"),
            (0x4036_561b, "sraiw x12, x12, 3"),
            (0x00c5_853b, "addw x10, x11, x12"),
            (0x02c5_853b, "mulw x10, x11, x12"),
            (0x1005_b52f, "lr.d x10, (x11)"),
        ];
        for &(word, want) in cases {
            let instr = match decode_in(RV64IM, word) {
                Ok(instr) => instr,
                Err(trap) => panic!("{word:08x} does not decode: {trap:?}"),
            };
            assert_eq!(instr.to_string(), want, "{word:08x}");
            assert_eq!(instr.encode(), word, "{want}");
        }
    }

    /// The word forms are the word's to define, and at sixty-four bits they sign-extend: the
    /// same source that is the identity at thirty-two is a widening at sixty-four.
    #[test]
    fn the_word_forms_only_widen_at_sixty_four() {
        // `addiw` of -1 at both widths.
        assert_eq!(rv32::alu_imm(AluImm::Addw, 0, -1), 0xffff_ffff);
        assert_eq!(rv64::alu_imm(AluImm::Addw, 0, -1), 0xffff_ffff_ffff_ffff);
        // `addw` of two negatives: the thirty-two-bit sum, sign-extended.
        assert_eq!(rv32::alu(Alu::Addw, 1, 1), 2);
        assert_eq!(rv64::alu(Alu::Addw, 0xffff_ffff, 1), 0);
        assert_eq!(rv64::alu(Alu::Subw, 0, 1), 0xffff_ffff_ffff_ffff);
        // `mulw` keeps thirty-two bits of answer even when the operands do not.
        assert_eq!(rv64::mul(Mul::Mulw, 0x1_0000_0001, 2), 2);
        // And the sra word form fills from bit thirty-one, not bit sixty-three.
        assert_eq!(rv64::alu(Alu::Sraw, 0x8000_0000, 4), 0xffff_ffff_f800_0000);
    }

    /// The wide forms are in the table and in the decoder, and the machine this crate ships is
    /// one width: executing one is a named failure, not a silently truncated half.
    #[test]
    #[should_panic(expected = "wider than the one this Cpu has")]
    fn a_thirty_two_bit_machine_cannot_load_a_doubleword() {
        let mut ram = crate::tests::Ram::new(0x1000);
        ram.load_words(&[0x0081_3503]);
        let mut cpu = Cpu::new();
        let _ = cpu.step_in(RV64IM, &mut ram);
    }

    /// Every `.d` atomic knows it is one, which is what the executor keys on.
    #[test]
    fn the_doubleword_atomics_are_wide() {
        for class in RV64IM {
            for row in class.rows {
                if let Op::Amo(k) = row.op {
                    assert_eq!(k.wide(), k.name().ends_with(".d"), "{}", k.name());
                }
            }
        }
    }
}

#[cfg(test)]
mod width {
    use super::*;

    /// One source, two instantiations: the tables have the same shape and the same operators in
    /// the same order, and the answers differ only where the width says they must.
    #[test]
    fn the_two_widths_are_one_table() {
        assert_eq!(rv32::ALU_SPEC.len(), rv64::ALU_SPEC.len());
        assert_eq!(rv32::ALU_IMM_SPEC.len(), rv64::ALU_IMM_SPEC.len());
        for (a, b) in rv32::ALU_SPEC.iter().zip(rv64::ALU_SPEC) {
            assert_eq!(a.0, b.0, "the same operators, in the same order");
        }
        for (a, b) in rv32::ALU_IMM_SPEC.iter().zip(rv64::ALU_IMM_SPEC) {
            assert_eq!(a.0, b.0, "the same operators, in the same order");
        }

        // The width is real: a shift by thirty-two is a shift by two words' worth of nothing at
        // thirty-two bits and a shift by thirty-two at sixty-four.
        assert_eq!(rv32::alu(Alu::Sll, 1, 32), 1);
        assert_eq!(rv64::alu(Alu::Sll, 1, 32), 0x1_0000_0000);
        assert_eq!(rv32::SHIFT_MASK, 0x1f);
        assert_eq!(rv64::SHIFT_MASK, 0x3f);
        assert_eq!(rv32::SIGN, 0x8000_0000);
        assert_eq!(rv64::SIGN, 0x8000_0000_0000_0000);
        assert_eq!(rv64::alu(Alu::Sra, rv64::SIGN, 4), 0xf800_0000_0000_0000);
    }

    /// The crate is instantiated at one width, and every number that follows from it says so.
    #[test]
    fn the_width_is_written_once() {
        assert_eq!(Word::BITS, 32);
        assert_eq!(Shamt::MASK, 0x1f);
        assert_eq!(Shamt::MASK, (1 << Word::BITS.trailing_zeros()) - 1);
    }

    /// The specification's answers are numbers a reader can check, whatever the operands are
    /// called: every stated case, and not one of them moved when the type did.
    #[test]
    fn the_answers_are_the_stated_ones() {
        assert!(!ALU_SPEC.is_empty() && !ALU_IMM_SPEC.is_empty());
        for (k, a, b, want) in ALU_SPEC {
            assert_eq!(alu32(*k, *a, *b), *want, "{k:?} {a:#x} {b:#x}");
        }
        for (k, a, imm, want) in ALU_IMM_SPEC {
            assert_eq!(alu_imm32(*k, *a, *imm), *want, "{k:?} {a:#x} {imm}");
        }
    }
}

#[cfg(test)]
mod ast {
    use super::*;

    /// The property that makes `encode` trustworthy: a word decodes, encodes back, and decodes
    /// again to the same instruction. Built from the table's own discriminators, so a row that
    /// cannot round-trip fails where it is written.
    #[test]
    fn every_row_round_trips() {
        for table in [RV32IM, RV64IM] {
            every_row_of(table);
        }
    }

    fn every_row_of(table: &[Class]) {
        for class in table {
            for row in class.rows {
                let word = crate::tests::sample_word(class, row);
                let instr = decode_in(table, word)
                    .unwrap_or_else(|e| panic!("{}: {e:?}", row.op.name()));
                // The instruction must survive storage. The *word* need not: fields the ISA
                // reserves (fence's rd and rs1) are dropped by the model and re-encoded as
                // zero, which is why the comparison is on the instruction, not the bits.
                let back = decode_in(table, instr.encode()).unwrap_or_else(|e| {
                    panic!("{} re-encoded to an illegal word: {e:?}", row.op.name())
                });
                assert_eq!(
                    back,
                    instr,
                    "{} did not survive encode/decode ({instr} -> {:#010x} -> {back})",
                    row.op.name(),
                    instr.encode()
                );
            }
        }
    }

    /// A program is data: written as instructions, encoded at compile time, and it runs.
    #[test]
    fn a_program_is_instructions() {
        let console = Xreg::new(1);
        let scratch = Xreg::new(2);
        let program = [
            Instr::Upper {
                k: Upper::Lui,
                rd: console,
                imm: UImm(0x0000_1000),
            },
            Instr::AluImm {
                k: AluImm::Add,
                rd: scratch,
                rs1: Xreg::ZERO,
                imm: Simm(b'H' as i32),
            },
            Instr::Store {
                k: Store::B,
                base: console,
                src: scratch,
                offset: Simm(0),
            },
            Instr::AluImm {
                k: AluImm::Add,
                rd: scratch,
                rs1: Xreg::ZERO,
                imm: Simm(b'i' as i32),
            },
            Instr::Store {
                k: Store::B,
                base: console,
                src: scratch,
                offset: Simm(0),
            },
            Instr::AluImm {
                k: AluImm::Add,
                rd: scratch,
                rs1: Xreg::ZERO,
                imm: Simm(b'\n' as i32),
            },
            Instr::Store {
                k: Store::B,
                base: console,
                src: scratch,
                offset: Simm(0),
            },
            Instr::Upper {
                k: Upper::Lui,
                rd: console,
                imm: UImm(0x0000_2000),
            },
            Instr::Store {
                k: Store::B,
                base: console,
                src: Xreg::ZERO,
                offset: Simm(0),
            },
            Instr::Branch {
                k: Branch::Eq,
                rs1: Xreg::ZERO,
                rs2: Xreg::ZERO,
                target: Offset(0),
            },
        ];

        let mut ram = crate::tests::Ram::new(0x4000);
        ram.load_words(&program.iter().map(|i| i.encode()).collect::<Vec<_>>());
        let mut cpu = Cpu::new();
        for _ in 0..40 {
            if cpu.step(&mut ram).is_err() {
                break;
            }
        }
        assert_eq!(ram.out, b"Hi\n");
    }

    /// The same program as text, so a trace reads like assembly.
    #[test]
    fn instructions_print_as_assembly() {
        let i = Instr::AluImm {
            k: AluImm::Add,
            rd: Xreg::new(1),
            rs1: Xreg::ZERO,
            imm: Simm(42),
        };
        assert_eq!(i.to_string(), "addi x1, x0, 42");
        let i = Instr::Load {
            k: Load::W,
            rd: Xreg::new(3),
            base: Xreg::new(2),
            offset: Simm(-4),
        };
        assert_eq!(i.to_string(), "lw x3, -4(x2)");
        assert_eq!(disassemble(0xfff0_0093), "addi x1, x0, -1");
    }
}

#[cfg(test)]
mod extension_m {
    use super::*;

    /// Run one M instruction and return what it wrote to `rd`.
    fn run(instr: Instr, a: Word, b: Word) -> Word {
        let mut ram = crate::tests::Ram::new(0x100);
        // Put the encoded instruction at the reset vector.
        ram.load_words(&[instr.encode()]);
        let mut cpu = Cpu::new();
        cpu.regs[1] = a;
        cpu.regs[2] = b;
        cpu.step(&mut ram).expect("no trap");
        cpu.regs[3]
    }

    fn mul(k: Mul) -> Instr {
        Instr::Mul {
            k,
            rd: Xreg::new(3),
            rs1: Xreg::new(1),
            rs2: Xreg::new(2),
        }
    }

    #[test]
    fn the_eight_members_are_in_the_table() {
        let rows = RV32IM
            .iter()
            .flat_map(|class| class.rows.iter())
            .filter(|row| matches!(row.op, Op::Mul(_)))
            .count();
        assert_eq!(rows, 8, "mul, mulh, mulhsu, mulhu, div, divu, rem, remu");
    }

    #[test]
    fn multiply_is_the_low_and_high_halves() {
        assert_eq!(run(mul(Mul::Mul), 6, 7), 42);
        // -6 * 7 = -42, and the high word is the sign extension.
        assert_eq!(run(mul(Mul::Mul), (-6i32) as Word, 7), (-42i32) as Word);
        assert_eq!(
            run(mul(Mul::Mulh), (-6i32) as Word, 7),
            Word::MAX,
            "high word of -42 is -1"
        );
        assert_eq!(run(mul(Mul::Mulhu), Word::MAX, Word::MAX), Word::MAX - 1);
        assert_eq!(
            run(mul(Mul::Mulhsu), (-1i32) as Word, 2),
            Word::MAX,
            "-1 * 2 as unsigned"
        );
    }

    /// The two rules a hand-written simulator gets wrong: division by zero, and `MIN / -1`.
    #[test]
    fn division_is_total() {
        assert_eq!(run(mul(Mul::Div), 7, 0), Word::MAX, "x / 0 is -1");
        assert_eq!(run(mul(Mul::Divu), 7, 0), Word::MAX, "x / 0 is all ones");
        assert_eq!(run(mul(Mul::Rem), 7, 0), 7, "x % 0 is x");
        assert_eq!(run(mul(Mul::Remu), 7, 0), 7, "x % 0 is x");
        assert_eq!(
            run(mul(Mul::Div), i32::MIN as Word, (-1i32) as Word),
            i32::MIN as Word,
            "MIN / -1 wraps to MIN rather than trapping"
        );
        assert_eq!(run(mul(Mul::Rem), i32::MIN as Word, (-1i32) as Word), 0);
        assert_eq!(
            run(mul(Mul::Div), (-7i32) as Word, 2),
            (-3i32) as Word,
            "truncates to zero"
        );
        assert_eq!(
            run(mul(Mul::Rem), (-7i32) as Word, 2),
            (-1i32) as Word,
            "sign follows the dividend"
        );
    }

    /// Division is total: the two rules are checkable without a machine, at both widths.
    #[test]
    fn division_is_total_at_both_widths() {
        // MIN / -1 wraps to MIN; x / 0 is -1; x % 0 is x.
        assert_eq!(rv32::mul(Mul::Div, rv32::SIGN, rv32::MAX), rv32::SIGN);
        assert_eq!(rv32::mul(Mul::Rem, rv32::SIGN, rv32::MAX), 0);
        assert_eq!(rv32::mul(Mul::Divu, 1, 0), rv32::MAX);
        assert_eq!(rv32::mul(Mul::Remu, 1, 0), 1);

        assert_eq!(rv64::mul(Mul::Div, rv64::SIGN, rv64::MAX), rv64::SIGN);
        assert_eq!(rv64::mul(Mul::Rem, rv64::SIGN, rv64::MAX), 0);
        assert_eq!(rv64::mul(Mul::Divu, 1, 0), rv64::MAX);
        assert_eq!(rv64::mul(Mul::Remu, 1, 0), 1);
        // And the wide answers are wide: -1 / -1 is one at either width, but the quotient of
        // the sign bit by one is the sign bit, not a thirty-two-bit answer in a wide hat.
        assert_eq!(rv64::mul(Mul::Div, rv64::MAX, rv64::MAX), 1);
        assert_eq!(rv64::mul(Mul::Div, rv64::SIGN, 1), rv64::SIGN);
    }
}

#[cfg(test)]
mod system {
    use super::*;

    fn csrrw(rd: u8, csr: Csr, rs1: u8) -> Instr {
        Instr::Csr {
            k: CsrOp::Rw,
            rd: Xreg::new(rd),
            csr,
            src: Xreg::new(rs1),
        }
    }

    fn csrrs(rd: u8, csr: Csr, rs1: u8) -> Instr {
        Instr::Csr {
            k: CsrOp::Rs,
            rd: Xreg::new(rd),
            csr,
            src: Xreg::new(rs1),
        }
    }

    fn csrrc(rd: u8, csr: Csr, rs1: u8) -> Instr {
        Instr::Csr {
            k: CsrOp::Rc,
            rd: Xreg::new(rd),
            csr,
            src: Xreg::new(rs1),
        }
    }

    #[test]
    fn the_csr_instructions_are_in_the_table() {
        let rows = RV32IM
            .iter()
            .flat_map(|class| class.rows.iter())
            .filter(|row| matches!(row.op, Op::Csr(_)))
            .count();
        assert_eq!(rows, 6, "csrrw, csrrs, csrrc, csrrwi, csrrsi, csrrci");
    }

    /// csrrw replaces, csrrs sets, csrrc clears — and all three hand back the old value.
    #[test]
    fn the_three_rules() {
        assert_eq!(csr_write(CsrOp::Rw, 0b1010, 0b0100), 0b0100);
        assert_eq!(csr_write(CsrOp::Rs, 0b1010, 0b0100), 0b1110);
        assert_eq!(csr_write(CsrOp::Rc, 0b1010, 0b0010), 0b1000);
    }

    /// A trap with no handler is fatal; with one, it lands in `mtvec` and records why.
    #[test]
    fn a_trap_with_a_handler_enters_it() {
        let mut ram = crate::tests::Ram::new(0x1000);
        // At 0x40: the handler, which is a jump to itself.
        ram.load_words_at(
            0x40 / 4,
            &[Instr::Branch {
                k: Branch::Eq,
                rs1: Xreg::ZERO,
                rs2: Xreg::ZERO,
                target: Offset(0),
            }
            .encode()],
        );
        let mut cpu = Cpu::new();
        cpu.csrs.mtvec = 0x40;
        cpu.pc = Addr(0x100);

        // An illegal word at 0x100.
        block_on(ram.write32(Addr(0x100), 0x0000_0000));
        cpu.step(&mut ram).expect("handled, not fatal");

        assert_eq!(cpu.pc.word(), 0x40, "jumped to mtvec");
        assert_eq!(cpu.csrs.mepc, 0x100, "recorded where we were");
        assert_eq!(cpu.csrs.mcause, 2, "illegal instruction");
        assert_eq!(cpu.csrs.mtval, 0, "the offending word");
    }

    /// Every halfword the decompressor accepts has to come back as itself after a trip through
    /// the thirty-two-bit encoder and decoder. The shuffles are the only new code and this is
    /// what proves each one lands.
    #[test]
    fn every_compressed_halfword_round_trips_through_the_thirty_two_bit_encoder() {
        let mut half = 0u32;
        let mut accepted = 0u32;
        while half <= 0xffff {
            if let Some(instr) = expand(half as u16) {
                accepted += 1;
                match decode(instr.encode()) {
                    Ok(back) => assert_eq!(
                        back, instr,
                        "halfword {:04x} expanded to {instr} and came back as {back}",
                        half
                    ),
                    Err(trap) => panic!(
                        "halfword {:04x} expanded to {instr}, whose encoding does not decode: {trap:?}",
                        half
                    ),
                }
            }
            half += 1;
        }
        assert!(accepted > 0, "nothing expanded at all");
    }

    /// The set of thirty-two-bit instructions RV32C can produce, straight from the spec's table of
    /// expansions. A missing family means an encoding never fires; an extra one means a hole is
    /// being filled with something it should not be.
    #[test]
    fn the_compressed_encodings_cover_the_expansions_the_spec_names() {
        const WANT: [&str; 18] = [
            "add", "addi", "and", "andi", "beq", "bne", "ebreak", "jal", "jalr", "lui", "lw",
            "or", "slli", "srai", "srli", "sub", "sw", "xor",
        ];
        let mut seen = std::collections::BTreeSet::new();
        let mut half = 0u32;
        while half <= 0xffff {
            if let Some(instr) = expand(half as u16) {
                let text = instr.to_string();
                if let Some(first) = text.split(' ').next() {
                    seen.insert(first.to_string());
                }
            }
            half += 1;
        }
        let got: Vec<&str> = seen.iter().map(String::as_str).collect();
        assert_eq!(got, WANT);
    }

    /// Two halfwords and a word, executed in order: the core steps by two and then by four
    /// without being told which.
    #[test]
    fn compressed_and_full_instructions_interleave() {
        let mut ram = crate::tests::Ram::new(0x100);
        // c.li a0, 5
        ram.bytes[0..2].copy_from_slice(&0x4515u16.to_le_bytes());
        // c.addi a0, 3
        ram.bytes[2..4].copy_from_slice(&0x050du16.to_le_bytes());
        block_on(ram.write32(
            Addr(4),
            Instr::Upper {
                k: Upper::Lui,
                rd: Xreg::new(11),
                imm: UImm(0x1_0000),
            }
            .encode(),
        ));

        let mut cpu = Cpu::new();
        cpu.step(&mut ram).expect("c.li");
        assert_eq!(cpu.regs[10], 5);
        assert_eq!(cpu.pc.word(), 2, "stepped two bytes");

        cpu.step(&mut ram).expect("c.addi");
        assert_eq!(cpu.regs[10], 8);
        assert_eq!(cpu.pc.word(), 4);

        cpu.step(&mut ram).expect("lui");
        assert_eq!(cpu.regs[11], 0x1_0000);
        assert_eq!(cpu.pc.word(), 8, "stepped four");
    }

    /// Halfwords that mean nothing here are illegal instructions, not silence.
    #[test]
    fn the_reserved_halfwords_are_illegal() {
        // Quadrant zero with a zero stack immediate: reserved.
        assert_eq!(expand(0x0000), None);
        // funct3 = 100, bits 11:10 = 11 and bit 12 set: C.SUBW / C.ADDW, which are RV64 only.
        assert_eq!(expand(0x9c01), None);
        // C.SLLI by thirty-two, which is a 64-bit shift.
        assert_eq!(expand(0x1002), None);
        // C.ADDI16SP with a zero displacement.
        assert_eq!(expand(0x6101), None);
    }

    /// A jump to an odd address is an instruction-address fault, which only becomes reachable
    /// once instructions are two bytes long.
    #[test]
    fn an_odd_pc_is_an_aligned_fault() {
        let mut ram = crate::tests::Ram::new(0x100);
        let mut cpu = Cpu::new();
        cpu.pc = Addr(3);
        assert_eq!(cpu.step(&mut ram), Err(Trap::InstructionMisaligned(Addr(3))));
    }

    /// The operands the AST reports and the operands the word carries are the same operands.
    /// The hardware vectors are built from the first and checked against the second, so this is
    /// the test that makes them interchangeable.
    #[test]
    fn operands_agree_with_the_word_they_were_decoded_from() {
        for class in RV32IM {
            let f = class.format;
            // A register only exists where the format has a field for it; anywhere else those
            // bits are part of the immediate and stay zero.
            let rd = matches!(f, Format::R | Format::I | Format::U | Format::J);
            let rs1 = matches!(f, Format::R | Format::I | Format::S | Format::B);
            let rs2 = matches!(f, Format::R | Format::S | Format::B);
            for row in class.rows {
                let word = canonical_word(class, row, rd, rs1, rs2);
                let instr = decode(word).expect("canonical word decodes");
                let o = instr.operands();
                let name = row.op.name();

                // `fence`, `ecall`, `ebreak` and `mret` consume no operand field: those bits are
                // the encoding itself, so there is nothing here to compare them with.
                if matches!(instr, Instr::Fence { .. } | Instr::Ecall | Instr::Ebreak | Instr::Mret)
                {
                    assert_eq!((o.rd, o.rs1, o.rs2), (0, 0, 0), "{name} takes no register");
                    continue;
                }

                if rd {
                    assert_eq!(o.rd as Word, (word >> 7) & 0x1f, "{name} rd");
                }
                if rs1 {
                    assert_eq!(o.rs1 as Word, (word >> 15) & 0x1f, "{name} rs1");
                }
                if rs2 {
                    assert_eq!(o.rs2 as Word, (word >> 20) & 0x1f, "{name} rs2");
                }
                match instr {
                    // The I field carries funct7 above the amount, so only its low five bits are
                    // the operand.
                    Instr::Shift { .. } => {
                        assert_eq!(o.imm, immediate(word, f) & Shamt::MASK as i32, "{name} shamt")
                    }
                    _ => assert_eq!(o.imm, immediate(word, f), "{name} immediate"),
                }
            }
        }
    }

    /// A word for a row: its discriminators, the registers its format has, and no immediate.
    /// Spelled here rather than imported, so the hardware vectors are a check on this and not a
    /// copy of it.
    fn canonical_word(
        class: &crate::Class,
        row: &crate::Row,
        rd: bool,
        rs1: bool,
        rs2: bool,
    ) -> Word {
        let f3 = row.funct3.unwrap_or(0);
        let high = match row.op {
            Op::Csr(_) => 0x340,
            _ => row.high(),
        };
        let rd = if rd { 1 } else { 0 };
        let rs1 = if rs1 { 2 } else { 0 };
        let rs2 = if rs2 { 3 } else { 0 };
        (high << 20) | (rs1 << 15) | (f3 << 12) | (rd << 7) | (rs2 << 20) | class.opcode
    }

    /// A core with a handler at 0x40, the timer enabled, and an instruction waiting at 0.
    fn interruptible() -> (Cpu, crate::tests::Ram) {
        let mut ram = crate::tests::Ram::new(0x1000);
        ram.load_words_at(0x40 / 4, &[Instr::Mret.encode()]);
        ram.load_words(&[Instr::Upper {
            k: Upper::Lui,
            rd: Xreg::new(1),
            imm: UImm(0x1_0000),
        }
        .encode()]);
        let mut cpu = Cpu::new();
        cpu.csrs.mtvec = 0x40;
        cpu.csrs.mie = Interrupt::MachineTimer.bit();
        cpu.csrs.mstatus = Mstatus::enabled();
        (cpu, ram)
    }

    /// An interrupt lands between instructions, so the instruction it interrupted has not run and
    /// `mepc` names it.
    #[test]
    fn an_interrupt_is_taken_before_the_next_instruction() {
        let (mut cpu, mut ram) = interruptible();
        cpu.raise(Interrupt::MachineTimer);

        cpu.step(&mut ram).expect("handled");
        assert_eq!(cpu.pc.word(), 0x40, "jumped to the handler");
        assert_eq!(cpu.csrs.mepc, 0, "at the instruction that did not run");
        assert_eq!(cpu.csrs.mcause, 0x8000_0007, "timer, flagged as an interrupt");
        assert_eq!(cpu.regs[1], 0, "and that instruction did not run");

        cpu.step(&mut ram).expect("mret");
        assert_eq!(cpu.pc.word(), 0, "back to the instruction that was interrupted");
    }

    /// `mret` has to put the enable back, or the core handles exactly one interrupt and then
    /// ignores every later one — a failure that looks like a dead device.
    #[test]
    fn a_second_interrupt_behaves_like_the_first() {
        let (mut cpu, mut ram) = interruptible();
        for (index, register) in cpu.regs.iter_mut().enumerate().skip(1) {
            *register = 0x1000_0000 | index as Word;
        }
        let saved = cpu.regs;

        cpu.raise(Interrupt::MachineTimer);
        cpu.step(&mut ram).expect("handled");
        assert_eq!(cpu.regs, saved, "trap entry leaves integer registers intact");
        cpu.step(&mut ram).expect("mret");
        assert_eq!(cpu.pc.word(), 0, "mret resumes the interrupted instruction");

        assert!(
            cpu.csrs.mstatus.interrupts_enabled(),
            "mret restored the global enable"
        );

        // The handler would have dealt with the device; then it asks again.
        cpu.clear(Interrupt::MachineTimer);
        cpu.raise(Interrupt::MachineTimer);
        cpu.step(&mut ram).expect("handled");
        assert_eq!(cpu.pc.word(), 0x40, "the second interrupt is taken too");
        assert_eq!(cpu.regs, saved, "the second trap preserves integer registers too");
        cpu.step(&mut ram).expect("second mret");
        assert_eq!(cpu.pc.word(), 0, "the second return resumes the same instruction");
        assert!(
            cpu.csrs.mstatus.interrupts_enabled(),
            "the second mret restores the global enable"
        );
    }

    /// Pending is not enough: the enable and the global enable are both gates.
    #[test]
    fn an_interrupt_nobody_enabled_is_not_taken() {
        let (mut cpu, mut ram) = interruptible();
        cpu.csrs.mie = 0;
        cpu.raise(Interrupt::MachineTimer);
        cpu.step(&mut ram).expect("no trap");
        assert_eq!(cpu.pc.word(), 4, "the instruction ran");
        assert_eq!(cpu.regs[1], 0x1_0000, "and did its work");

        let (mut cpu, mut ram) = interruptible();
        cpu.csrs.mstatus = Mstatus(0);
        cpu.raise(Interrupt::MachineTimer);
        cpu.step(&mut ram).expect("no trap");
        assert_eq!(cpu.pc.word(), 4, "the global enable gates it on its own");
    }

    /// With several ready, the spec's ranking decides, and the table says what that ranking is.
    #[test]
    fn the_external_interrupt_wins() {
        let (mut cpu, mut ram) = interruptible();
        cpu.csrs.mie = Interrupt::MachineTimer.bit() | Interrupt::MachineExternal.bit();
        cpu.raise(Interrupt::MachineTimer);
        cpu.raise(Interrupt::MachineExternal);
        cpu.step(&mut ram).expect("handled");
        assert_eq!(cpu.csrs.mcause, 0x8000_000b, "external outranks timer");
    }

    /// Trap entry closes the door and remembers it was open; `mret` opens it again. Only
    /// implemented bits survive a write.
    #[test]
    fn mstatus_round_trips_through_a_trap() {
        let entered = Mstatus::enabled().enter_trap();
        assert!(!entered.interrupts_enabled(), "nesting is closed");
        assert!(
            entered.leave_trap().interrupts_enabled(),
            "and the return reopens it"
        );

        // One privilege level means one MPP and one MPIE, so a trap taken *inside* a handler
        // clobbers the outer handler's saved enable. Software saves `mstatus`; the hardware does
        // not, here or on any core with a single mode.
        assert!(
            !entered.enter_trap().leave_trap().interrupts_enabled(),
            "a second trap in M-mode loses the first one's save"
        );

        let mut csrs = Csrs::default();
        csrs.write(Csr::Mstatus, 0xffff_ffff);
        assert_eq!(csrs.read(Csr::Mstatus), Mstatus::IMPLEMENTED);
    }

    #[test]
    fn a_trap_without_a_handler_is_reported() {
        let mut ram = crate::tests::Ram::new(0x1000);
        block_on(ram.write32(Addr(0x0), 0x0000_0000));
        let mut cpu = Cpu::new();
        assert_eq!(cpu.step(&mut ram), Err(Trap::Illegal(0)));
    }

    /// CSR instructions read the old value and write the new one, in one instruction.
    #[test]
    fn csr_instructions_round_trip() {
        let mut ram = crate::tests::Ram::new(0x100);
        let program = [
            csrrw(1, Csr::Mscratch, 2).encode(),
            csrrs(3, Csr::Mscratch, 4).encode(),
            csrrc(5, Csr::Mscratch, 4).encode(),
        ];
        ram.load_words(&program);
        let mut cpu = Cpu::new();
        cpu.regs[2] = 0b1010;

        cpu.step(&mut ram).unwrap();
        assert_eq!(cpu.csrs.mscratch, 0b1010, "csrrw replaced");
        assert_eq!(cpu.regs[1], 0, "and handed back the old value");

        cpu.regs[4] = 0b0100;
        cpu.step(&mut ram).unwrap();
        assert_eq!(cpu.csrs.mscratch, 0b1110, "csrrs set");
        assert_eq!(cpu.regs[3], 0b1010, "and handed back what was there");

        cpu.step(&mut ram).unwrap();
        assert_eq!(cpu.csrs.mscratch, 0b1010, "csrrc cleared");
        assert_eq!(cpu.regs[5], 0b1110);
    }

    /// `csrrs rd, csr, x0` reads without writing, and `csrrw x0, csr, rs` writes without reading.
    #[test]
    fn zero_is_the_escape_hatch() {
        let mut ram = crate::tests::Ram::new(0x100);
        let program = [
            csrrw(0, Csr::Mscratch, 1).encode(), // write only
            csrrs(2, Csr::Mscratch, 0).encode(), // read only
        ];
        ram.load_words(&program);
        let mut cpu = Cpu::new();
        cpu.regs[1] = 42;
        cpu.step(&mut ram).unwrap();
        cpu.step(&mut ram).unwrap();
        assert_eq!(cpu.csrs.mscratch, 42);
        assert_eq!(cpu.regs[2], 42, "a read that did not modify");
    }

    #[test]
    fn mret_returns_to_mepc() {
        let mut ram = crate::tests::Ram::new(0x100);
        ram.load_words(&[Instr::Mret.encode()]);
        let mut cpu = Cpu::new();
        cpu.csrs.mepc = 0x88;
        cpu.step(&mut ram).unwrap();
        assert_eq!(cpu.pc.word(), 0x88);
    }

    #[test]
    fn an_unknown_csr_address_is_illegal() {
        // csrrw x1, 0x999, x2 — a CSR this machine does not have.
        let word = (0x999 << 20) | (2 << 15) | (1 << 12) | (1 << 7) | 0b1110011;
        let mut ram = crate::tests::Ram::new(0x100);
        ram.load_words(&[word]);
        let mut cpu = Cpu::new();
        assert_eq!(cpu.step(&mut ram), Err(Trap::Illegal(word)));
    }
}

#[cfg(test)]
mod extension_a {
    use super::*;

    fn amo(k: Amo, rd: u8, rs1: u8, rs2: u8) -> Instr {
        Instr::Amo {
            k,
            rd: Xreg::new(rd),
            rs1: Xreg::new(rs1),
            rs2: Xreg::new(rs2),
        }
    }

    fn machine(words: &[Instr]) -> (crate::tests::Ram, Cpu) {
        let mut ram = crate::tests::Ram::new(0x1000);
        ram.load_words(&words.iter().map(|i| i.encode()).collect::<Vec<_>>());
        (ram, Cpu::new())
    }

    #[test]
    fn the_eleven_members_are_in_the_table() {
        let rows = RV32IM
            .iter()
            .flat_map(|class| class.rows.iter())
            .filter(|row| matches!(row.op, Op::Amo(_)))
            .count();
        assert_eq!(
            rows, 11,
            "lr, sc, swap, add, xor, and, or, min, max, minu, maxu"
        );
    }

    /// The pair that makes atomics a pair: `sc` only succeeds on the address `lr` reserved.
    #[test]
    fn lr_and_sc_are_a_reservation() {
        let (mut ram, mut cpu) = machine(&[amo(Amo::Lr, 1, 2, 0), amo(Amo::Sc, 3, 2, 4)]);
        block_on(ram.write32(Addr(0x200), 0xabcd_ef01));
        cpu.regs[2] = 0x200;
        cpu.regs[4] = 0x1234;

        cpu.step(&mut ram).unwrap();
        assert_eq!(cpu.regs[1], 0xabcd_ef01, "lr read the word");
        assert_eq!(cpu.reservation, Some(Addr(0x200)));

        cpu.step(&mut ram).unwrap();
        assert_eq!(cpu.regs[3], 1, "sc succeeded");
        assert_eq!(block_on(ram.read32(Addr(0x200))), 0x1234, "and wrote");
        assert_eq!(cpu.reservation, None, "and cleared the reservation");
    }

    #[test]
    fn sc_fails_when_the_reservation_is_gone() {
        let (mut ram, mut cpu) = machine(&[amo(Amo::Sc, 3, 2, 4)]);
        block_on(ram.write32(Addr(0x200), 0xabcd_ef01));
        cpu.regs[2] = 0x200;
        cpu.regs[4] = 0x1234;

        cpu.step(&mut ram).unwrap();
        assert_eq!(cpu.regs[3], 0, "no reservation, no store");
        assert_eq!(block_on(ram.read32(Addr(0x200))), 0xabcd_ef01, "memory untouched");
    }

    /// The atomics are read-modify-write: the old value comes back in `rd`.
    #[test]
    fn the_atomics_return_the_old_value() {
        for (k, start, operand, want) in [
            (Amo::Swap, 0x10u32, 0x20u32, 0x20u32),
            (Amo::Add, 0x10, 0x05, 0x15),
            (Amo::Xor, 0b1100, 0b1010, 0b0110),
            (Amo::And, 0b1100, 0b1010, 0b1000),
            (Amo::Or, 0b1100, 0b1010, 0b1110),
            (Amo::Min, 7, 3, 3),
            (Amo::Max, 7, 3, 7),
            (Amo::Minu, 7, 3, 3),
            (Amo::Maxu, 7, 3, 7),
        ] {
            let (mut ram, mut cpu) = machine(&[amo(k, 1, 2, 4)]);
            block_on(ram.write32(Addr(0x200), start));
            cpu.regs[2] = 0x200;
            cpu.regs[4] = operand;
            cpu.step(&mut ram).unwrap();
            assert_eq!(cpu.regs[1], start, "{} returns the old value", k.name());
            assert_eq!(block_on(ram.read32(Addr(0x200))), want, "{} wrote the new one", k.name());
        }
    }

    /// Signed and unsigned min/max disagree, which is why both exist.
    #[test]
    fn min_and_max_are_signed_or_not() {
        let (mut ram, mut cpu) = machine(&[amo(Amo::Min, 1, 2, 4)]);
        block_on(ram.write32(Addr(0x200), (-1i32) as Word));
        cpu.regs[2] = 0x200;
        cpu.regs[4] = 1;
        cpu.step(&mut ram).unwrap();
        assert_eq!(block_on(ram.read32(Addr(0x200))), (-1i32) as Word, "signed min: -1 < 1");

        let (mut ram, mut cpu) = machine(&[amo(Amo::Minu, 1, 2, 4)]);
        block_on(ram.write32(Addr(0x200), (-1i32) as Word));
        cpu.regs[2] = 0x200;
        cpu.regs[4] = 1;
        cpu.step(&mut ram).unwrap();
        assert_eq!(block_on(ram.read32(Addr(0x200))), 1, "unsigned min: 1 < 0xffff_ffff");
    }

    /// Aq/rl are set by the program, not by us: the row must not care.
    #[test]
    fn the_ordering_bits_are_ignored() {
        let mut ram = crate::tests::Ram::new(0x1000);
        // amoadd.w aqrl, encoded by hand with both bits set (bits 26 and 25).
        let word = (0b11 << 25)
            | (4 << 20)
            | (2 << 15)
            | (2 << 12)
            | (1 << 7)
            | 0b0101111;
        ram.load_words(&[word]);
        let mut cpu = Cpu::new();
        cpu.regs[2] = 0x200;
        block_on(ram.write32(Addr(0x200), 5));
        cpu.regs[4] = 6;
        cpu.step(&mut ram).unwrap();
        assert_eq!(block_on(ram.read32(Addr(0x200))), 11, "amoadd with aq/rl set still adds");
    }
}

#[cfg(test)]
mod alu_spec {
    //! The specification, from the other side: the build already refuses an ALU that disagrees
    //! with the table, but `panic!` cannot say *which* case, and it cannot say whether the table
    //! covers the operators at all. Both of those are tests.

    use super::*;

    #[test]
    fn the_alu_matches_its_specification() {
        for &(k, a, b, want) in ALU_SPEC {
            assert_eq!(
                alu32(k, a, b),
                want,
                "{} ({a:08x}, {b:08x})",
                k.name()
            );
        }
        for &(k, a, imm, want) in ALU_IMM_SPEC {
            assert_eq!(
                alu_imm32(k, a, imm),
                want,
                "{} ({a:08x}, {imm})",
                k.name()
            );
        }
    }

    /// Every operator the table can encode has a stated answer. Without this, the specification
    /// could quietly cover nine of ten and the build would be happy.
    #[test]
    fn every_operator_has_a_stated_answer() {
        let mut seen: Vec<Alu> = Vec::new();
        for class in RV32IM {
            for row in class.rows {
                if let Op::Alu(k) = row.op {
                    if seen.contains(&k) {
                        continue;
                    }
                    seen.push(k);
                    assert!(
                        ALU_SPEC.iter().any(|(spec, ..)| *spec == k),
                        "{} has no case in ALU_SPEC",
                        k.name()
                    );
                }
            }
        }
        assert_eq!(seen.len(), 10, "ten register-register operators in RV32IM");
    }

    /// The graph `riscv/soc` prints as Spade is the same function, not merely the same text.
    ///
    /// Every operator is built symbolically, then evaluated with `word::eval` over the manual's
    /// cases and the corner pairs and compared with [`alu32`]. Without this, "one source" would
    /// mean "one source of text": a printer that dropped a bit, or a leaf op that disagreed with
    /// `Val`, would still produce a file that looked plausible.
    #[test]
    fn the_rendered_alu_is_the_same_function() {
        let mut tried = 0;
        for class in RV32IM {
            for row in class.rows {
                let Op::Alu(k) = row.op else { continue };
                let arena = word::Arena::default();
                let a = word::Sym::<Riscv<32>>::new(&arena, arena.var("a"));
                let b = word::Sym::<Riscv<32>>::new(&arena, arena.var("b"));
                let tree = alu(k, a, b);

                let stated = ALU_SPEC
                    .iter()
                    .filter(|(spec, ..)| *spec == k)
                    .map(|&(_, a, b, _)| (a, b));
                for (x, y) in stated.chain(ALU_PAIRS) {
                    let got = word::eval(&arena, tree.id(), 32, &|name| {
                        if name == "a" {
                            x as u64
                        } else {
                            y as u64
                        }
                    });
                    assert_eq!(got as u32, alu32(k, x, y), "{} ({x:08x}, {y:08x})", k.name());
                    tried += 1;
                }
            }
        }
        assert!(tried > 0, "no operator was rendered");
    }

    /// The same claim at the other width — and the limit of what it can claim.
    ///
    /// This compares the graph against `Val` at sixty-four bits, over the same corner pairs
    /// widened into both halves so the upper bits are not all zero. It catches the two readings
    /// *disagreeing* there, which is how a symbolic word that forgot its own width fails: `sll`
    /// masks the amount with five bits while `Val` uses six, and the two answers part company.
    ///
    /// What it cannot do is pin the semantics at this width, because both sides are built from
    /// the same `widen` — a broken word form breaks both identically. That is
    /// `second_table::the_word_forms_only_widen_at_sixty_four`'s job, whose answers are written
    /// by hand. At thirty-two bits `ALU_SPEC` is the manual's, so the same test there is anchored
    /// to something other than itself.
    #[test]
    fn the_rendered_alu_is_the_same_function_at_sixty_four() {
        let mut tried = 0;
        for class in RV32IM {
            for row in class.rows {
                let Op::Alu(k) = row.op else { continue };
                let arena = word::Arena::default();
                let a = word::Sym::<Riscv<64>>::new(&arena, arena.var("a"));
                let b = word::Sym::<Riscv<64>>::new(&arena, arena.var("b"));
                let tree = alu(k, a, b);

                for (x, y) in ALU_PAIRS {
                    let both = |v: u32| (v as u64) | ((v as u64) << 32);
                    let (x, y) = (both(x), both(y));
                    let got = word::eval(&arena, tree.id(), 64, &|name| {
                        if name == "a" {
                            x
                        } else {
                            y
                        }
                    });
                    assert_eq!(got, alu64(k, x, y), "{} ({x:016x}, {y:016x})", k.name());
                    tried += 1;
                }
            }
        }
        assert!(tried > 0, "no operator was rendered at sixty-four bits");
    }

    /// And the same for the immediate forms, whose two `slt`s are one letter apart.
    #[test]
    fn every_immediate_operator_has_a_stated_answer() {
        for k in [
            AluImm::Add,
            AluImm::Slt,
            AluImm::Sltu,
            AluImm::Xor,
            AluImm::Or,
            AluImm::And,
        ] {
            assert!(
                ALU_IMM_SPEC.iter().any(|(spec, ..)| *spec == k),
                "{} has no case in ALU_IMM_SPEC",
                k.name()
            );
        }
    }
}
