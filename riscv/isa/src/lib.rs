//! RV32IMAC as data: a generated instruction layer, and the microcode that runs it.
//!
//! `make spec` downloads the RISC-V unified database; `build.rs` turns it into the
//! `Riscv` trait (one method per instruction), the `Instr` enum, the decoder, the encoder, the
//! disassembler and the dispatch. None of that is checked in.
//!
//! What lives here is what no specification file says: the machine's state (CSRs, causes, traps),
//! the `Core` a microcode body is given, the runtime that drives an instruction's future, and the
//! assembler's conveniences. The instruction bodies are in [`microcode`].
//!
//! Zicsr and A are instructions like any other. C is not: a compressed halfword is a shuffle of
//! the arguments of an instruction the trait already has, so `expand` turns it into an `Instr` and the rest of the
//! crate never learns that sixteen-bit instructions exist.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

// `disassemble` returns a `String`, which needs an allocator. It is the crate's only text path
// and it is behind `std`, so a kernel that links this crate for its types does not link `alloc`
// with it. Everything else here — the tables, the decoder, the ALU, the simulator — is `core`.
#[cfg(feature = "std")]
extern crate alloc;

pub mod asm;
pub mod execution;
pub mod microcode;
pub mod operand;
pub mod pmp;

// The variant list is strum's; the trait has to be in scope to name `VARIANTS`. It is re-exported
// because a view that walks a family in declaration order needs the same trait in scope.
pub use strum::VariantArray;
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

// The instruction families are generated: `riscv/isa/build.rs` writes the enums from `FAMILIES`
// and the mnemonic each member has, and `strum` derives the spelling, the parse and the
// iteration from that. What remains here is the *meaning* — the CSR file, the causes, the term
// language — because that is the part no specification file states.

/// A control and status register, by the address the encoding carries.
///
/// The set is the one this machine has. An address outside it is an illegal instruction, which is
/// how the missing CSRs stay missing instead of silently reading zero.
///
/// The eight named registers are payload-free, and could have been a `#[repr(u32)]` enum with
/// `FromRepr` for a const reverse lookup. The PMP file is the exception that costs that trick: it
/// is sixteen address registers and four config registers, and twenty named variants would be both
/// unreadable and a second place for `pmp::ENTRIES` to disagree with itself. So an index rides in
/// the variant and the address is computed — the lookup is still a `const fn`, just written out.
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

/// Every CSR with a name, in address order: what a view counts and a test walks. The PMP file is
/// a range, so it is counted from `pmp` rather than listed here.
pub const CSRS: &[Csr] = &[
    Csr::Mstatus,
    Csr::Mie,
    Csr::Mtvec,
    Csr::Mscratch,
    Csr::Mepc,
    Csr::Mcause,
    Csr::Mtval,
    Csr::Mip,
];

impl Csr {
    /// The address the encoding carries.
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

    /// The mnemonic the manual and the disassembler use.
    pub fn name(self) -> &'static str {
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
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    Debug,
    strum::IntoStaticStr,
    strum::EnumString,
    strum::VariantArray,
)]
pub enum Interrupt {
    MachineExternal,
    MachineSoftware,
    MachineTimer,
}

impl Interrupt {
    /// Highest priority first, the order the spec ranks them. The first enabled one is taken, so
    /// the list order *is* the arbitration rule.
    /// The bit of `mie` and `mip`.
    pub const fn bit(self) -> Word {
        // `mie`/`mip` are numbered like `mcause`, on purpose: the bit *is* the code.
        1 << self.code().num()
    }

    /// The specification's name for this interrupt, from the generated table.
    pub const fn code(self) -> InterruptCode {
        match self {
            Interrupt::MachineExternal => InterruptCode::MachineExternal,
            Interrupt::MachineSoftware => InterruptCode::MachineSoftware,
            Interrupt::MachineTimer => InterruptCode::MachineTimer,
        }
    }

    /// `mcause` with the interrupt bit set — the only place bit 31 is written.
    pub const fn cause(self) -> Word {
        interrupt_cause(self.code(), 32) as Word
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
    pub const MIE: Word = 1 << 3;
    /// The enable `mret` restores.
    pub const MPIE: Word = 1 << 7;
    /// The mode `mret` returns to. Machine, because there is no other mode yet.
    pub const MPP: Word = 0b11 << 11;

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
    /// The protection file: four config registers and sixteen addresses, checked on every access.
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
        while i < Interrupt::VARIANTS.len() {
            let irq = Interrupt::VARIANTS[i];
            if ready & irq.bit() != 0 {
                return Some(irq);
            }
            i += 1;
        }
        None
    }
}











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
            use super::{Alu, AluImm, MulDiv, Shift};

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
            pub fn mul(k: MulDiv, a: Word, b: Word) -> Word {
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
/// Written over [`word::Word`], so it is every width at once and two things at once: `Val`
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
pub use execution::{AluOp, Core, CsrHow, Flow, Instruction, MulOp, Outcome, Stored};
pub use operand::Operand;

// The generated instruction layer needs the span macro where it expands.
use crate::execution::traced;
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






/// The wildcard arm in an `Amo` match that the table says cannot happen. A panic is the honest
/// answer: a row reached here that the table does not describe.
const fn unreachable_is_a_table_bug() -> Word {
    panic!("lr/sc handled above")
}

/// The sixty-four-bit forms of a table this machine decodes but cannot hold. `Cpu` is one width —
/// thirty-two bits — so `ld`, `sd` and the `.d` atomics are decoded, encoded and rendered, and
/// executing one is a named failure rather than a silently truncated answer.
const fn needs_a_wider_machine() -> ! {
    panic!("this instruction needs a register file wider than the one this Cpu has")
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

impl core::fmt::Display for Simm {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl core::fmt::Display for Shamt {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl core::fmt::Display for UImm {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "0x{:x}", self.0)
    }
}

impl core::fmt::Display for Xreg {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "x{}", self.0)
    }
}


/// A trap the core can raise, and the cause code that records it.
///
/// The numbers are the ISA's (`mcause` values), written once here rather than at each raise site.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trap {
    Illegal(Word),
    /// A word the database defines and this crate does not implement, named. The cause code is
    /// the illegal-instruction one — the hardware is right to trap — but a handler, a trace or a
    /// test reads *which* instruction was met, which is the whole roadmap in one value.
    NotImplemented(Word, &'static str),
    /// The PMP refused a fetch, a load or a store. Separate from *misaligned* because the
    /// handler's answer differs: one is a bad pointer, the other is a policy.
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

// The two code tables, generated from the database the manual's `mcause` table is rendered from —
// see `riscv/isa/build/codes.rs`. `spec/udb/exception_code` and `spec/udb/interrupt_code` are the
// YAML `csr/mcause.yaml` loops over, so these numbers are the specification's own and no literal
// below has to be trusted.
/// A field of a register: an offset, a width, and the arithmetic between them.
pub mod field;
pub use field::Field;

include!(concat!(env!("OUT_DIR"), "/codes.rs"));

/// The interrupt controller's memory map, from the PLIC specification. `hal::plic` reads these, so
/// the driver has no offsets of its own.
pub mod plic {
    include!(concat!(env!("OUT_DIR"), "/plic_map.rs"));
}

/// `pmpcfg`'s fields, from the manual's bytefield drawing — the one register the database does not
/// declare. See `riscv/isa/build/bytefield.rs`.
pub mod pmp_field {
    include!(concat!(env!("OUT_DIR"), "/pmp_field.rs"));
}

// The control registers this machine touches, generated from the same database — `csr/*.yaml`,
// where a field is a `location: 3` or a `location_rv32`/`location_rv64` pair.
pub mod csr {
    include!(concat!(env!("OUT_DIR"), "/csr.rs"));
}

/// `mcause` with the interrupt bit set, at a given XLEN — the bit is the top one, so 31 on RV32 and
/// 63 on RV64. The one place a width has to be known, and it is stated rather than assumed: the
/// kernel got this wrong once by writing the RV64 constant into an RV32 build, which reads as
/// "unrecognised interrupt" forever.
pub const fn interrupt_cause(code: InterruptCode, xlen: u32) -> u64 {
    (1u64 << (xlen - 1)) | code.num() as u64
}

/// The `mcause` values this machine can raise, as a list a view can render.
///
/// [`Trap::cause`] computes the same numbers one variant at a time. This is the set as data, for
/// the RTL — the Spade wrote ten `let CAUSE_*: uint<32> = N;` by hand while this arithmetic
/// already existed — and `tests::every_cause_is_the_one_the_trap_computes` joins the two, so a
/// code cannot be changed in one place and left in the other.
///
/// The interrupt bit is the top one, as the ISA says; `timer` is `0x8000_0007`. Every number here is
/// an enum's, from the generated tables above.
pub const CAUSES: &[(&str, Word)] = &[
    (
        "misaligned_fetch",
        ExceptionCode::InstructionAddressMisaligned.num(),
    ),
    ("fetch_access", ExceptionCode::InstructionAccessFault.num()),
    ("illegal", ExceptionCode::IllegalInstruction.num()),
    ("breakpoint", ExceptionCode::Breakpoint.num()),
    ("load_misaligned", ExceptionCode::LoadAddressMisaligned.num()),
    ("load_access", ExceptionCode::LoadAccessFault.num()),
    ("store_misaligned", ExceptionCode::StoreAmoAddressMisaligned.num()),
    ("store_access", ExceptionCode::StoreAmoAccessFault.num()),
    ("ecall", ExceptionCode::Mcall.num()),
    // The same order as the `mip` priority below: the timer first because it is the one a machine
    // of ours could raise before it had any way to be interrupted from outside.
    ("timer", interrupt_cause(InterruptCode::MachineTimer, 32) as Word),
    (
        "external",
        interrupt_cause(InterruptCode::MachineExternal, 32) as Word,
    ),
];

/// The interrupts this core implements, **highest priority first**.
///
/// The order is the specification's, and here it is also the arbitration rule: more than one can be
/// pending at once, and the core takes the first of these whose bit is set in `mip & mie`. Written
/// as a list rather than as a chain of `if`s in the RTL for the usual reason — the RTL is generated
/// from this, so adding an interrupt to the core is adding a row.
///
/// `mip`'s bit for each is [`Interrupt::bit`], which is the enum's `mcause` code; that is why the
/// bus can hand the core a mask and the core needs no map from a bit to its own name.
pub const INTERRUPTS: &[(&str, Interrupt)] = &[
    ("external", Interrupt::MachineExternal),
    ("timer", Interrupt::MachineTimer),
];

impl Trap {
    /// What `mcause` says.
    pub const fn cause(self) -> Word {
        match self {
            Trap::InstructionMisaligned(_) => ExceptionCode::InstructionAddressMisaligned.num(),
            Trap::InstructionAccessFault(_) => ExceptionCode::InstructionAccessFault.num(),
            Trap::Illegal(_) | Trap::NotImplemented(..) => {
                ExceptionCode::IllegalInstruction.num()
            }
            Trap::Ebreak => ExceptionCode::Breakpoint.num(),
            Trap::LoadMisaligned(_) => ExceptionCode::LoadAddressMisaligned.num(),
            Trap::LoadAccessFault(_) => ExceptionCode::LoadAccessFault.num(),
            Trap::StoreMisaligned(_) => ExceptionCode::StoreAmoAddressMisaligned.num(),
            Trap::StoreAccessFault(_) => ExceptionCode::StoreAmoAccessFault.num(),
            // From machine mode, which is the only mode this machine has.
            Trap::Ecall => ExceptionCode::Mcall.num(),
            Trap::Interrupt(irq) => irq.cause(),
        }
    }

    /// What `mtval` says: the offending word or address where there is one.
    pub const fn value(self) -> Word {
        match self {
            Trap::Illegal(word) | Trap::NotImplemented(word, _) => word,
            Trap::InstructionAccessFault(addr)
            | Trap::LoadMisaligned(addr)
            | Trap::LoadAccessFault(addr)
            | Trap::StoreMisaligned(addr)
            | Trap::StoreAccessFault(addr)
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

/// The A extension's operation code and its width: the two questions the encoder and the executor
/// ask the family itself. The *spelling* is generated with the enum; these are meaning.
impl Amo {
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

impl CsrOp {
    /// The `i` forms take a `zimm` where the others take a register.
    pub const fn immediate(self) -> bool {
        matches!(self, CsrOp::Rwi | CsrOp::Rsi | CsrOp::Rci)
    }
}

// The decoder's table, generated from the RISC-V unified database — downloaded by `make spec` —
// so an opcode is never transcribed here. `build.rs` owns the bits and the grouping; `Op` above
// owns what each instruction means. Adding an extension is a `Group` and its mnemonics in
// `build.rs`, not a row here.
include!(concat!(env!("OUT_DIR"), "/decoder.rs"));
// endregion: table

/// The word a mnemonic encodes with every operand zero, or `None` for a name the specification
/// does not use.
///
/// This is the compile-time half of the validation story: an assembly line from the database, from
/// a vendor manual or from a test suite names something this crate can turn into a word. Whether
/// the machine *executes* it is the other half, and `decode` answers that — a mnemonic with no body
/// decodes to [`Trap::NotImplemented`].
pub fn assemble(mnemonic: &str) -> Option<Word> {
    ASSEMBLABLE
        .binary_search_by(|(name, _)| (*name).cmp(mnemonic))
        .ok()
        .map(|index| ASSEMBLABLE[index].1)
}

/// A word no table decodes, named if the database knows it at all.
///
/// This is where the roadmap earns its keep at runtime. `decode_in` is a table scan and knows only
/// the rows it was given, so a word it cannot place is not necessarily nonsense: the database can
/// say which instruction it is, and a handler, a trace and a test can all read *that*.
pub const fn unexplained(word: Word) -> Trap {
    match unimplemented(word) {
        Some(mnemonic) => Trap::NotImplemented(word, mnemonic),
        None => Trap::Illegal(word),
    }
}

/// How many instructions a table holds, without walking it by hand.
pub fn count_of(table: &[Class]) -> usize {
    table.iter().map(|class| class.rows.len()).sum()
}

/// How many instructions this machine decodes.
pub fn count() -> usize {
    count_of(RV32IM)
}

/// Sign-extend the low `bits` of `value`.
pub const fn sext(value: Word, bits: Word) -> Word {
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
                    Some(Instr::Addi(AluOp { k: Alu::Add, rd: Xreg::new(h.prime()), a: Xreg::new(2), b: Simm(imm as i32) }))
                }
            }
            // C.LW
            0b010 => Some(Instr::Lw(Lw { rd: Xreg::new(h.prime()), rs1: Xreg::new(h.prime_high()), imm: Simm(h.lw_offset()) })),
            // C.SW; `rd'` is the source here, which is why it is read from the other field.
            0b110 => Some(Instr::Sw(Sw { rs1: Xreg::new(h.prime_high()), rs2: Xreg::new(h.prime()), imm: Simm(h.lw_offset()) })),
            _ => None,
        },
        // Quadrant 1: immediates, jumps and branches.
        0b01 => match f3 {
            // C.ADDI, and C.NOP when `rd` is zero.
            0b000 => Some(Instr::Addi(AluOp { k: Alu::Add, rd: Xreg::new(h.reg()), a: Xreg::new(h.reg()), b: Simm(h.imm6()) })),
            // C.JAL: the one instruction RV32C has and RV64C does not.
            0b001 => Some(Instr::Jal(Jal { rd: Xreg::new(1), target: Offset(h.cj_offset()) })),
            // C.LI
            0b010 => Some(Instr::Addi(AluOp { k: Alu::Add, rd: Xreg::new(h.reg()), a: Xreg::ZERO, b: Simm(h.imm6()) })),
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
                        Some(Instr::Addi(AluOp { k: Alu::Add, rd: Xreg::new(2), a: Xreg::new(2), b: Simm(imm) }))
                    }
                } else {
                    let v = (h.bit(12) << 5) | ((h.0 as Word >> 2) & 0b1_1111);
                    let imm = sign_shift_extend(v, 5);
                    if imm == 0 || h.reg() == 0 {
                        None
                    } else {
                        Some(Instr::Lui(Lui { rd: Xreg::new(h.reg()), imm: UImm((imm as Word) << 12), }))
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
                        Some(Instr::Srli(AluOp { k: Alu::Srl, rd: Xreg::new(h.prime_high()), a: Xreg::new(h.prime_high()), b: Shamt(shamt as u8) }))
                    }
                }
                0b01 => {
                    let shamt = (h.bit(12) << 5) | ((h.0 as Word >> 2) & 0b1_1111);
                    // Bit 5 of the count is a sixty-four-bit shift, which this core does not
                    // have: the same halfword is legal on RV64C and reserved on RV32C.
                    if shamt >= 32 {
                        None
                    } else {
                        Some(Instr::Srai(AluOp { k: Alu::Sra, rd: Xreg::new(h.prime_high()), a: Xreg::new(h.prime_high()), b: Shamt(shamt as u8) }))
                    }
                }
                0b10 => Some(Instr::Andi(AluOp { k: Alu::And, rd: Xreg::new(h.prime_high()), a: Xreg::new(h.prime_high()), b: Simm(h.imm6()) })),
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
                    let (rd, rs1, rs2) = (
                        Xreg::new(h.prime_high()),
                        Xreg::new(h.prime_high()),
                        Xreg::new(h.prime()),
                    );
                    Some(match k {
                        Alu::Sub => Instr::Sub(AluOp { k: Alu::Sub, rd, a: rs1, b: rs2 }),
                        Alu::Xor => Instr::Xor(AluOp { k: Alu::Xor, rd, a: rs1, b: rs2 }),
                        Alu::Or => Instr::Or(AluOp { k: Alu::Or, rd, a: rs1, b: rs2 }),
                        _ => Instr::And(AluOp { k: Alu::And, rd, a: rs1, b: rs2 }),
                    })
                }
            },
            // C.J
            0b101 => Some(Instr::Jal(Jal { rd: Xreg::ZERO, target: Offset(h.cj_offset()) })),
            // C.BEQZ
            0b110 => Some(Instr::Beq(Beq { rs1: Xreg::new(h.prime_high()), rs2: Xreg::ZERO, target: Offset(h.cb_offset()) })),
            // C.BNEZ
            _ => Some(Instr::Bne(Bne { rs1: Xreg::new(h.prime_high()), rs2: Xreg::ZERO, target: Offset(h.cb_offset()) })),
        },
        // Quadrant 2: shifts, loads and stores off the stack pointer, and the jump-register group.
        0b10 => match f3 {
            // C.SLLI
            0b000 => {
                let shamt = (h.bit(12) << 5) | ((h.0 as Word >> 2) & 0b1_1111);
                if shamt >= 32 {
                    None
                } else {
                    Some(Instr::Slli(AluOp { k: Alu::Sll, rd: Xreg::new(h.reg()), a: Xreg::new(h.reg()), b: Shamt(shamt as u8) }))
                }
            }
            // C.LWSP; `rd == 0` is reserved.
            0b010 => {
                if h.reg() == 0 {
                    None
                } else {
                    Some(Instr::Lw(Lw { rd: Xreg::new(h.reg()), rs1: Xreg::new(2), imm: Simm(h.lwsp_offset()) }))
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
                            Some(Instr::Jalr(Jalr {
                                rd: Xreg::ZERO,
                                rs1: Xreg::new(h.reg()),
                                imm: Simm(0),
                            }))
                        }
                    } else {
                        // C.MV
                        Some(Instr::Add(AluOp { k: Alu::Add, rd: Xreg::new(h.reg()), a: Xreg::ZERO, b: Xreg::new(h.reg2()) }))
                    }
                } else if h.reg() == 0 && h.reg2() == 0 {
                    Some(Instr::Ebreak(Ebreak))
                } else if h.reg2() == 0 {
                    // C.JALR
                    Some(Instr::Jalr(Jalr {
                        rd: Xreg::new(1),
                        rs1: Xreg::new(h.reg()),
                        imm: Simm(0),
                    }))
                } else {
                    // C.ADD
                    Some(Instr::Add(AluOp { k: Alu::Add, rd: Xreg::new(h.reg()), a: Xreg::new(h.reg()), b: Xreg::new(h.reg2()) }))
                }
            }
            // C.SWSP
            0b110 => Some(Instr::Sw(Sw { rs1: Xreg::new(2), rs2: Xreg::new(h.reg2()), imm: Simm(h.swsp_offset()) })),
            _ => None,
        },
        // Quadrant 3 is where the thirty-two-bit instructions live.
        _ => None,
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

/// One transaction's answer: the value, and the edges the device took to produce it.
///
/// The simulator does not *wait* — waiting is what the hardware does, between a `valid` and a
/// `ready` that the Spade core holds across cycles. What the simulator needs is the cost, so the
/// transport reports edges and the core adds them up. A device that answers in the same cycle
/// reports one edge; one that answers a cycle later reports two.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reply {
    pub value: Word,
    pub edges: u64,
}

impl Reply {
    /// An answer that arrived on the edge the request was made on.
    pub const fn now(value: Word) -> Reply {
        Reply { value, edges: 1 }
    }

    /// The same value, costing `edges` cycles.
    pub const fn after(value: Word, edges: u64) -> Reply {
        Reply { value, edges }
    }
}

/// The bus, as the machine sees it: six synchronous transactions, each saying what it cost.
///
/// Sync because there is nothing to await: a transaction is a thing the device does over a known
/// number of cycles, and the only thing that ever *suspends* on this machine is a task in the
/// kernel's executor — which is a different layer, above this one.
pub trait Bus {
    fn read8(&mut self, addr: Addr) -> Reply;
    fn read16(&mut self, addr: Addr) -> Reply;
    fn read32(&mut self, addr: Addr) -> Reply;
    /// How many edges the write took.
    fn write8(&mut self, addr: Addr, value: Word) -> u64;
    fn write16(&mut self, addr: Addr, value: Word) -> u64;
    fn write32(&mut self, addr: Addr, value: Word) -> u64;

    /// Observe a word only after its fetch has succeeded as a whole, so a debugger never sees
    /// half an instruction: a compressed one is a halfword and a full one is a word, and only
    /// the fetch knows which it got.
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
    /// The trap this instruction took, if any: a debugger asks "why did it stop here" and the
    /// answer is not always in `mcause`, because a trap with no handler never got that far.
    pub last_trap: Option<Trap>,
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
            last_trap: None,
            retired: 0,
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

    /// Ask the protection file whether this access is allowed, and turn a refusal into the trap
    /// the privilege spec names for that kind of access.
    #[cfg_attr(feature = "trace", tracing::instrument(name = "pmp", skip_all, fields(
        detail = %format_args!("{:#010x} {:?} {}B {}g", addr.get(), access, size.bytes(), size.granules(addr.get()))
    )))]
    pub(crate) fn check_access(
        &self,
        addr: Addr,
        size: pmp::Size,
        access: pmp::Access,
    ) -> Result<(), Trap> {
        let fault = match access {
            pmp::Access::Execute => Trap::InstructionAccessFault(addr),
            pmp::Access::Read => Trap::LoadAccessFault(addr),
            pmp::Access::Write => Trap::StoreAccessFault(addr),
        };
        match self.csrs.pmp.check(access, addr.get(), size.bytes()) {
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

    /// Take a trap: record where from, why, with what, and go to the handler. A trap with no
    /// handler installed is the error the caller sees.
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

    /// Read one instruction, and say how long it was.
    ///
    /// The two decoders are told apart by two bits, and that is the only place in the core that
    /// knows a compressed instruction is shorter: everything downstream sees an `Instr`.
    pub fn fetch(&mut self, bus: &mut impl Bus) -> Result<(Instr, Word), Trap> {
        let mut core = execution::Core::new(self, bus);
        Cpu::fetch_in(&mut core, RV32IM)
    }

    /// Fetch against a named table, which is how a machine that is not this one decodes: the
    /// table is data, so an executor does not need a width to read it — only a table.
    fn fetch_in(
        core: &mut execution::Core<'_, impl Bus>,
        table: &[Class],
    ) -> Result<(Instr, Word), Trap> {
        let pc = core.pc();
        if pc.get() & 1 != 0 {
            return Err(Trap::InstructionMisaligned(pc));
        }
        // Almost every instruction is four bytes, so the fetch asks for the word. A window that
        // permits four bytes then costs one transaction rather than two, and the compressed case
        // is no worse off: the halfword it wants is the low half of the word it already has.
        //
        // Asking for the big one is only safe *because* the protection file is consulted first.
        // A refused word is not a read that happened and was thrown away — the read never
        // happens, and the fetch drops to the halfword the way a smaller window intends.
        let word: Word = if let Ok(()) = core.check_fetch(pc, pmp::Size::Word) {
            core.raw_read32(pc)
        } else {
            let half = {
                core.check_fetch(pc, pmp::Size::Half)?;
                core.raw_read16(pc)
            };
            if half & 0b11 == 0b11 {
                // A four-byte instruction in a window that refuses four bytes: there is nowhere
                // left to read it from.
                return Err(Trap::InstructionAccessFault(pc));
            }
            half
        };
        // A halfword instruction is the low half of whatever arrived, so the two paths meet here.
        if word & 0b11 != 0b11 {
            let half = (word & 0xffff) as u16;
            core.fetched(half as Word);
            return match expand(half) {
                Some(instr) => Ok((instr, 2)),
                None => Err(Trap::Illegal(half as Word)),
            };
        }
        core.fetched(word);
        decode_in(table, word).map_err(|_| unexplained(word)).map(|instr| (instr, 4))
    }

    /// One instruction.
    pub fn step(&mut self, bus: &mut impl Bus) -> Result<(), Trap> {
        self.step_cycles(bus).0
    }

    /// The same, saying how many clock edges the instruction took.
    pub fn step_cycles(&mut self, bus: &mut impl Bus) -> (Result<(), Trap>, u64) {
        self.step_in_cycles(RV32IM, bus)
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
        self.last_trap = None;
        let mut core = execution::Core::new(self, bus);

        // An interrupt lands between instructions, so `mepc` names the instruction that has not
        // run yet and a resume re-runs it.
        if let Some(irq) = core.taken() {
            let edges = core.edges();
            return (core.enter(Trap::Interrupt(irq)), edges);
        }

        let (instr, len) = match Cpu::fetch_in(&mut core, table) {
            Ok(fetched) => fetched,
            Err(trap) => {
                let edges = core.edges();
                let taken = core.enter(trap);
                return (taken, edges);
            }
        };

        let next = core.pc().add(len);

        // One instruction, one call. The body cannot reach the decoder, the table, or the pc —
        // only the capabilities a microcode body has.
        let flow = match instr.exec(&mut core, next) {
            Ok(flow) => flow,
            // The trap path is one place: `enter` writes the CSRs and the pc, or reports the trap
            // when there is no handler to take it.
            Err(trap) => {
                let edges = core.edges();
                let taken = core.enter(trap);
                return (taken, edges);
            }
        };

        core.set_pc(match flow {
            Flow::Fall => next,
            Flow::To(addr) => addr,
        });
        core.retire();
        let edges = core.edges();
        (Ok(()), edges)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cause table is the same set `Trap::cause` computes, one row each, in order.
    ///
    /// The RTL reads the table; the simulator and the kernel read `Trap::cause`. Two readers of
    /// one number is the shape this repository keeps paying for, so here is the join.
    /// The generated tables are the database's, in both directions.
    ///
    /// `spec/udb/{exception,interrupt}_code/*.yaml` is what `csr/mcause.yaml` builds the manual's
    /// table from, so a disagreement here is a disagreement with the specification's own source
    /// rather than with a rendered page. Both directions matter: a number that maps back to itself
    /// (`from_num(num().num())`), and a name that the database spells the way the enum variant does.
    #[test]
    fn the_generated_codes_round_trip() {
        for code in ExceptionCode::ALL {
            assert_eq!(ExceptionCode::from_num(code.num()), Some(*code), "{code:?}");
            assert!(!code.display_name().is_empty(), "{code:?} has no display name");
        }
        for code in InterruptCode::ALL {
            assert_eq!(InterruptCode::from_num(code.num()), Some(*code), "{code:?}");
            assert!(!code.name().is_empty());
        }

        // The machine's three interrupts are the specification's, and the codes are 3, 7, 11.
        assert_eq!(InterruptCode::MachineSoftware.num(), 3);
        assert_eq!(InterruptCode::MachineTimer.num(), 7);
        assert_eq!(InterruptCode::MachineExternal.num(), 11);

        // The machine's exceptions, by the same rule. `Mcall` is 11 — the same number as machine
        // external, which is exactly why the `INT` bit exists and why the two code kinds are
        // different types.
        assert_eq!(ExceptionCode::Mcall.num(), 11);
        assert_eq!(ExceptionCode::IllegalInstruction.num(), 2);
        assert_eq!(
            ExceptionCode::InstructionAddressMisaligned.num(),
            0,
            "misaligned fetch is code zero, and a zero looks like 'no cause' without an enum"
        );
    }

    /// Two documents, one answer: `mie`'s bits are the interrupt codes.
    ///
    /// The `csr` table says `mie.MTIE` is bit 7 and the `interrupt_code` table says the machine timer
    /// is code 7 — two independent files in the same database, and the specification says they agree
    /// because `mip`/`mie` are laid out like `mcause`. A hand-typed `1 << 7` would be right today and
    /// silently wrong the day one of them moved; this is the check that they are the same fact.
    #[test]
    fn the_mie_bits_are_the_interrupt_codes() {
        for (xlen, field) in [
            (32, crate::csr::mie::MTIE),
            (32, crate::csr::mie::MEIE),
            (32, crate::csr::mie::MSIE),
        ] {
            let _ = (xlen, field);
        }
        assert_eq!(
            crate::csr::mie::MTIE.offset(32),
            Some(InterruptCode::MachineTimer.num() as u8)
        );
        assert_eq!(
            crate::csr::mie::MEIE.offset(32),
            Some(InterruptCode::MachineExternal.num() as u8)
        );
        assert_eq!(
            crate::csr::mie::MSIE.offset(32),
            Some(InterruptCode::MachineSoftware.num() as u8)
        );
        // `mip` is the same layout, from a different file.
        assert_eq!(
            crate::csr::mip::MTIP.offset(32),
            Some(InterruptCode::MachineTimer.num() as u8)
        );
    }

    /// The three fields this machine used to spell by hand, now generated.
    #[test]
    fn the_csr_fields_this_machine_uses_are_the_specification_s() {
        // `mstatus.MIE`, which the kernel enables with `csrs`.
        assert_eq!(crate::csr::mstatus::MIE.offset(64), Some(3));
        assert_eq!(crate::csr::mstatus::MIE.mask(64), 1 << 3);
        // `mtvec.MODE` is the low two bits: 0 direct, 1 vectored.
        assert_eq!(crate::csr::mtvec::MODE.offset(32), Some(0));
        assert_eq!(crate::csr::mtvec::MODE.mask(32), 0b11);
        // `mtvec.BASE` is everything above them.
        assert_eq!(crate::csr::mtvec::BASE.offset(32), Some(2));
        // The field that moves: `mcause.INT` is the top bit, so 31 or 63 and never both.
        assert_eq!(crate::csr::mcause::INT.offset(32), Some(31));
        assert_eq!(crate::csr::mcause::INT.offset(64), Some(63));

        // The CSR numbers themselves.
        assert_eq!(crate::csr::mstatus::ADDRESS, 0x300);
        assert_eq!(crate::csr::mtvec::ADDRESS, 0x305);
        assert_eq!(crate::csr::mcause::ADDRESS, 0x342);
        assert_eq!(crate::csr::mepc::ADDRESS, 0x341);
    }

    /// A code this machine cannot raise still has a name, because the database defines it. The
    /// subset is the machine's business; the vocabulary is the specification's.
    #[test]
    fn the_specification_defines_codes_this_machine_cannot_raise() {
        assert_eq!(
            ExceptionCode::StoreAmoPageFault.name(),
            "StoreAmoPageFault",
            "a page fault exists in the vocabulary"
        );
        assert!(!CAUSES.iter().any(|(_, c)| *c == ExceptionCode::StoreAmoPageFault.num()));
        assert_eq!(
            InterruptCode::SupervisorTimer.name(),
            "SupervisorTimer",
            "an S-mode interrupt exists in the vocabulary"
        );
    }

    #[test]
    fn every_cause_is_the_one_the_trap_computes() {
        let traps: [Trap; 11] = [
            Trap::InstructionMisaligned(Addr::ZERO),
            Trap::InstructionAccessFault(Addr::ZERO),
            Trap::Illegal(0),
            Trap::Ebreak,
            Trap::LoadMisaligned(Addr::ZERO),
            Trap::LoadAccessFault(Addr::ZERO),
            Trap::StoreMisaligned(Addr::ZERO),
            Trap::StoreAccessFault(Addr::ZERO),
            Trap::Ecall,
            Trap::Interrupt(Interrupt::MachineTimer),
            Trap::Interrupt(Interrupt::MachineExternal),
        ];
        assert_eq!(CAUSES.len(), traps.len());
        for (at, trap) in traps.iter().enumerate() {
            assert_eq!(
                CAUSES[at].1,
                trap.cause(),
                "CAUSES[{at}] ({}) is not what {trap:?} reports",
                CAUSES[at].0
            );
        }
    }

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
        fn read8(&mut self, a: Addr) -> Reply {
            Reply::now(self.bytes[a.get() as usize] as Word)
        }
        fn read16(&mut self, a: Addr) -> Reply {
            let a = a.get() as usize;
            Reply::now(u16::from_le_bytes([self.bytes[a], self.bytes[a + 1]]) as Word)
        }
        fn read32(&mut self, a: Addr) -> Reply {
            let a = a.get() as usize;
            Reply::now(Word::from_le_bytes(self.bytes[a..a + 4].try_into().unwrap()))
        }
        fn write8(&mut self, a: Addr, v: Word) -> u64 {
            self.bytes[a.get() as usize] = v as u8;
            if (0x1000..0x2000).contains(&a.get()) {
                self.out.push(v as u8);
            }
            1
        }
        fn write16(&mut self, a: Addr, v: Word) -> u64 {
            let a = a.get() as usize;
            self.bytes[a..a + 2].copy_from_slice(&(v as u16).to_le_bytes());
            1
        }
        fn write32(&mut self, a: Addr, v: Word) -> u64 {
            let a = a.get() as usize;
            self.bytes[a..a + 4].copy_from_slice(&v.to_le_bytes());
            1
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

    /// The generated enums carry the mnemonic, so a name parses back to the instruction it
    /// names — `FromStr` and the table cannot disagree, because both come from the same list.
    #[test]
    fn every_row_parses_back_from_its_mnemonic() {
        for class in RV32IM {
            for row in class.rows {
                let name = row.op.name();
                let parsed: Op = name.parse().expect("a mnemonic parses");
                assert_eq!(parsed, row.op, "{name}");
            }
        }
        assert!("nonsense".parse::<Op>().is_err());
    }

    /// One table, three readers: every CSR has exactly one address, and the address names it
    /// back. A register in the file but not in `Csrs` (or the reverse) is a compiler error in the
    /// matches; this catches a duplicate or a transposed address.
    #[test]
    fn every_csr_has_one_row_and_one_address() {
        let mut addresses = Vec::new();
        for csr in CSRS {
            let address = csr.address();
            assert_eq!(Csr::from_address(address), Some(*csr), "{}", csr.name());
            assert!(!addresses.contains(&address), "two CSRs at {address:#x}");
            addresses.push(address);
        }
        assert_eq!(addresses.len(), 8, "the implemented file");
        assert_eq!(Csr::from_address(0x999), None);
    }

    // -----------------------------------------------------------------------------------------
    // The roadmap: what the database defines and this machine does not.
    //
    // The list is generated from the whole instruction directory, so these tests are what keep it
    // from drifting into fiction — a row that the decoder already handles would be a lie, and a
    // row that names itself wrongly would be a worse one.
    // -----------------------------------------------------------------------------------------

    /// Every row in the roadmap names the word it claims, and none of them is a word the tables
    /// already decode. The second half is the one that catches an extension being counted twice.
    #[test]
    fn every_missing_row_names_itself_and_none_is_implemented() {
        assert!(MISSING.len() > 1000, "the database is fully downloaded: {}", MISSING.len());
        for row in MISSING {
            // The name may be an alias — `pack rd, rs1, x0` and `zext.h rd, rs1` are one word —
            // so the assertion is that *some* row with this encoding is named, not this row.
            match unexplained(row.bits) {
                Trap::NotImplemented(word, _) => assert_eq!(word, row.bits, "{}", row.mnemonic),
                other => panic!("{}: {:#010x} -> {other:?}", row.mnemonic, row.bits),
            }
            assert!(
                decode_in(RV32IM, row.bits).is_err(),
                "{} is listed as missing but the table decodes it",
                row.mnemonic
            );
        }
    }

    /// The summary and the list agree: every extension's counts add up to the rows the roadmap
    /// was built from, and the implemented column is the mnemonics this crate has.
    #[test]
    fn the_extension_summary_counts_what_the_roadmap_saw() {
        let defined: u32 = EXTENSIONS.iter().map(|(_, defined, _)| *defined).sum();
        let done: u32 = EXTENSIONS.iter().map(|(_, _, done)| *done).sum();
        assert_eq!(defined, DEFINED, "the summary and the total are one number");
        assert_eq!(done, IMPLEMENTED);
        assert_eq!(defined, 1397, "the pinned database's instruction count");
        assert!(
            done as usize >= <Mnemonic as strum::VariantArray>::VARIANTS.len(),
            "everything with a mnemonic is counted"
        );
        assert!(MISSING.len() as u32 <= defined - done, "and nothing else is");
        // Sorted, so two machines that download the same commit print the same roadmap.
        let names: Vec<&str> = EXTENSIONS.iter().map(|(name, _, _)| *name).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
    }

    /// Every name the database spells assembles, and every word it assembles to is either an
    /// instruction this machine runs or one it names and refuses.
    ///
    /// This is the "all assembly compiles" gate. It is not the ISA's whole story — `arch-test` and
    /// `riscv-tests` supply the binaries that say whether the executed half does the right thing —
    /// but it is the half that can be answered without them, and it fails the moment a row in the
    /// database is a name nothing here can encode.
    #[test]
    fn every_instruction_the_database_spells_assembles() {
        assert!(ASSEMBLABLE.len() > 1000, "{}", ASSEMBLABLE.len());
        let mut executed = 0;
        let mut named = 0;
        for (mnemonic, word) in ASSEMBLABLE {
            assert_eq!(
                assemble(mnemonic),
                Some(*word),
                "{mnemonic}: the sorted table is the lookup"
            );
            // Either width: `addiw` is this crate's instruction even though the machine this
            // tree builds is the thirty-two-bit one.
            match decode_in(RV32IM, *word).or_else(|_| decode_in(RV64IM, *word)) {
                Ok(_) => executed += 1,
                Err(_) => match unexplained(*word) {
                    Trap::NotImplemented(_, name) => {
                        named += 1;
                        assert!(!name.is_empty());
                    }
                    other => panic!("{mnemonic} assembles to a word nothing can place: {other:?}"),
                },
            }
        }
        // The scoreboard, as an assertion: the halves have to add up to the whole.
        assert_eq!(executed + named, ASSEMBLABLE.len());
        assert!(executed >= <Mnemonic as strum::VariantArray>::VARIANTS.len());
        assert!(named > 1000, "the machine is honest about what it lacks: {named}");
    }

    /// A name nobody uses is not silently an instruction.
    #[test]
    fn a_mnemonic_the_specification_does_not_have_is_not_assembled() {
        assert_eq!(assemble("addi"), Some(0b00000000000000000000000000010011));
        assert_eq!(assemble("nonsense"), None);
        assert_eq!(assemble(""), None);
    }

    /// The point of the whole exercise: a program meets an instruction the machine lacks, and the
    /// trap says its name.
    #[test]
    fn an_unimplemented_instruction_traps_by_name() {
        // `cbo.zero` (Zicboz) is in the database and not in this core.
        let Some(row) = MISSING.iter().find(|row| row.mnemonic == "cbo.zero") else {
            panic!("the roadmap should know cbo.zero");
        };
        let mut ram = crate::tests::Ram::new(0x100);
        ram.load_words(&[row.bits]);
        let mut cpu = Cpu::new();
        assert_eq!(
            cpu.step(&mut ram),
            Err(Trap::NotImplemented(row.bits, "cbo.zero"))
        );
        assert_eq!(cpu.retired, 0);
        assert_eq!(cpu.csrs.mcause, 0, "no handler, so nothing was recorded");
    }

    // -----------------------------------------------------------------------------------------
    // The protection file, checked where it is enforced: at the fetch and at the verbs.
    //
    // Ported from `op.rs`'s tests when the per-instruction bodies became microcode. What they
    // pin is an ordering, not a value: a denied access must cost no bus traffic and no
    // architectural change, and a misalignment must win over a permission because only one of
    // the two is the program's fault.
    // -----------------------------------------------------------------------------------------

    /// A bus that records what it was asked for, so "no bus effects" is a thing a test can say.
    struct Observed {
        ram: Ram,
        calls: Vec<(char, Addr, u8)>,
    }

    impl Bus for Observed {
        fn read8(&mut self, a: Addr) -> Reply {
            self.calls.push(('r', a, 1));
            self.ram.read8(a)
        }
        fn read16(&mut self, a: Addr) -> Reply {
            self.calls.push(('r', a, 2));
            self.ram.read16(a)
        }
        fn read32(&mut self, a: Addr) -> Reply {
            self.calls.push(('r', a, 4));
            self.ram.read32(a)
        }
        fn write8(&mut self, a: Addr, v: Word) -> u64 {
            self.calls.push(('w', a, 1));
            self.ram.write8(a, v)
        }
        fn write16(&mut self, a: Addr, v: Word) -> u64 {
            self.calls.push(('w', a, 2));
            self.ram.write16(a, v)
        }
        fn write32(&mut self, a: Addr, v: Word) -> u64 {
            self.calls.push(('w', a, 4));
            self.ram.write32(a, v)
        }
    }

    fn observed(words: &[Word]) -> Observed {
        let mut ram = Ram::new(0x1000);
        ram.load_words(words);
        Observed {
            ram,
            calls: Vec::new(),
        }
    }

    /// One entry covering the whole window: `addr` is the encoded limit, `cfg` the byte holding
    /// the permission bits.
    fn set_pmp(cpu: &mut Cpu, addr: Word, cfg: Word) {
        cpu.csrs
            .write(Csr::from_address(pmp::ADDRESS_BASE).unwrap(), addr);
        cpu.csrs
            .write(Csr::from_address(pmp::CONFIG_BASE).unwrap(), cfg);
    }

    /// The fetch asks twice — a halfword, then the word — and each asks at its own size, so a
    /// window that allows two bytes and forbids four is a real state and must be a real trap.
    /// A fetch asks for the word first, because that is what almost every instruction is: a
    /// window that permits four bytes costs one transaction instead of two.
    #[test]
    fn a_fetch_in_an_open_window_reads_the_word_once() {
        let mut cpu = Cpu::new();
        let mut bus = observed(&[addi(1, 0, 7)]);
        cpu.step(&mut bus).unwrap();
        assert_eq!(bus.calls, [('r', Addr(0), 4)]);
        assert_eq!(cpu.regs[1], 7);
    }

    /// The compressed case pays nothing for that: the word it read contains the halfword it
    /// wanted, and the fetch takes the low 16 bits.
    #[test]
    fn a_compressed_fetch_reads_once_and_uses_the_half() {
        let mut cpu = Cpu::new();
        let mut bus = observed(&[]);
        bus.ram.bytes[0..2].copy_from_slice(&0x0001u16.to_le_bytes()); // c.nop
        cpu.step(&mut bus).unwrap();
        assert_eq!(bus.calls, [('r', Addr(0), 4)]);
        assert_eq!(cpu.pc, Addr(2), "a compressed instruction is two bytes long");
    }

    /// And a fetch that starts mid-granule still gets one transaction when the window permits
    /// the whole word it straddles.
    #[test]
    fn a_fetch_across_a_granule_reads_the_word_once_when_it_is_permitted() {
        let mut cpu = Cpu::new();
        let mut bus = observed(&[]);
        bus.ram.bytes[0x102..0x106].copy_from_slice(&addi(1, 0, 7).to_le_bytes());
        cpu.pc = Addr(0x102);
        set_pmp(&mut cpu, 0x41, 0x9c); // NAPOT, sixteen bytes at 0x100, execute-only
        cpu.step(&mut bus).unwrap();
        assert_eq!(bus.calls, [('r', Addr(0x102), 4)]);
        assert_eq!(cpu.regs[1], 7);
    }

    #[test]
    fn fetch_checks_each_actual_physical_operation() {
        let mut cpu = Cpu::new();
        let mut bus = observed(&[addi(1, 0, 1)]);
        set_pmp(&mut cpu, 0, 0x90);
        assert_eq!(
            cpu.step(&mut bus),
            Err(Trap::InstructionAccessFault(Addr(0)))
        );
        assert!(bus.calls.is_empty());

        let mut cpu = Cpu::new();
        let mut bus = observed(&[]);
        bus.ram.bytes[0x102..0x106].copy_from_slice(&addi(1, 0, 1).to_le_bytes());
        cpu.pc = Addr(0x102);
        cpu.csrs.mtvec = 0x200;
        set_pmp(&mut cpu, 0x40, 0x94);
        cpu.step(&mut bus).unwrap();
        assert_eq!(bus.calls, [('r', Addr(0x102), 2)]);
        assert_eq!(
            (cpu.csrs.mcause, cpu.csrs.mtval, cpu.csrs.mepc),
            (1, 0x102, 0x102)
        );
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

    /// A refusal lands before the reservation is looked at and before a byte moves.
    #[test]
    fn atomic_checks_precede_reservations_and_bus_transactions() {
        let cases: [(Instr, Word, Trap); 3] = [
            (
                Instr::LrW(LrW {
                    rd: Xreg::new(3),
                    rs1: Xreg::new(2),
                }),
                0x90,
                Trap::LoadAccessFault(Addr(0x100)),
            ),
            (
                Instr::ScW(ScW {
                    rd: Xreg::new(3),
                    rs1: Xreg::new(2),
                    rs2: Xreg::new(4),
                }),
                0x91,
                Trap::StoreAccessFault(Addr(0x100)),
            ),
            (
                Instr::AmoswapW(AmoswapW {
                    rd: Xreg::new(3),
                    rs1: Xreg::new(2),
                    rs2: Xreg::new(4),
                }),
                0x94,
                Trap::StoreAccessFault(Addr(0x100)),
            ),
        ];
        for (instr, cfg, expected) in cases {
            let mut bus = observed(&[instr.encode()]);
            let mut cpu = Cpu::new();
            cpu.regs[2] = 0x100;
            cpu.regs[3] = 42;
            cpu.reservation = Some(Addr(0x100));
            set_pmp(&mut cpu, 0x40, cfg);
            assert_eq!(cpu.step(&mut bus), Err(expected));
            assert_eq!(bus.calls, [('r', Addr(0), 4)]);
            assert_eq!(cpu.regs[3], 42);
            assert_eq!(cpu.reservation, Some(Addr(0x100)));
            assert_eq!(cpu.retired, 0);
        }
    }

    /// Every width, against a window that is locked, unlocked-read and fully open.
    #[test]
    fn executable_load_store_widths_obey_locked_and_unlocked_permissions() {
        let loads: [(Instr, u8); 5] = [
            (
                Instr::Lb(Lb {
                    rd: Xreg::new(3),
                    rs1: Xreg::new(2),
                    imm: Simm(0),
                }),
                1,
            ),
            (
                Instr::Lbu(Lbu {
                    rd: Xreg::new(3),
                    rs1: Xreg::new(2),
                    imm: Simm(0),
                }),
                1,
            ),
            (
                Instr::Lh(Lh {
                    rd: Xreg::new(3),
                    rs1: Xreg::new(2),
                    imm: Simm(0),
                }),
                2,
            ),
            (
                Instr::Lhu(Lhu {
                    rd: Xreg::new(3),
                    rs1: Xreg::new(2),
                    imm: Simm(0),
                }),
                2,
            ),
            (
                Instr::Lw(Lw {
                    rd: Xreg::new(3),
                    rs1: Xreg::new(2),
                    imm: Simm(0),
                }),
                4,
            ),
        ];
        for (instr, size) in loads {
            for (cfg, allowed) in [(0x90, false), (0x91, true), (0x10, true)] {
                let mut bus = observed(&[instr.encode()]);
                bus.ram.bytes[0x100..0x104].copy_from_slice(&0x0102_0304u32.to_le_bytes());
                let mut cpu = Cpu::new();
                cpu.regs[2] = 0x100;
                cpu.regs[3] = 99;
                set_pmp(&mut cpu, 0x40, cfg);
                let result = cpu.step(&mut bus);
                if allowed {
                    assert_eq!(result, Ok(()), "{instr} with cfg {cfg:#x}");
                    assert_eq!(bus.calls.last(), Some(&('r', Addr(0x100), size)));
                    assert_eq!(cpu.regs[3] & 0xff, 4);
                } else {
                    assert_eq!(
                        result,
                        Err(Trap::LoadAccessFault(Addr(0x100))),
                        "{instr} with cfg {cfg:#x}"
                    );
                    assert_eq!(bus.calls.len(), 1, "the fetch and nothing else");
                    assert_eq!(cpu.regs[3], 99);
                }
            }
        }
        let stores: [(Instr, u8); 3] = [
            (
                Instr::Sb(Sb {
                    rs1: Xreg::new(2),
                    rs2: Xreg::new(3),
                    imm: Simm(0),
                }),
                1,
            ),
            (
                Instr::Sh(Sh {
                    rs1: Xreg::new(2),
                    rs2: Xreg::new(3),
                    imm: Simm(0),
                }),
                2,
            ),
            (
                Instr::Sw(Sw {
                    rs1: Xreg::new(2),
                    rs2: Xreg::new(3),
                    imm: Simm(0),
                }),
                4,
            ),
        ];
        for (instr, size) in stores {
            for (cfg, allowed) in [(0x91, false), (0x93, true), (0x10, true)] {
                let mut bus = observed(&[instr.encode()]);
                let mut cpu = Cpu::new();
                cpu.regs[2] = 0x100;
                cpu.regs[3] = 0x0102_0304;
                set_pmp(&mut cpu, 0x40, cfg);
                let result = cpu.step(&mut bus);
                if allowed {
                    assert_eq!(result, Ok(()), "{instr} with cfg {cfg:#x}");
                    assert_eq!(bus.calls.last(), Some(&('w', Addr(0x100), size)));
                    assert_eq!(bus.ram.bytes[0x100], 4);
                } else {
                    assert_eq!(
                        result,
                        Err(Trap::StoreAccessFault(Addr(0x100))),
                        "{instr} with cfg {cfg:#x}"
                    );
                    assert_eq!(bus.calls.len(), 1, "the fetch and nothing else");
                    assert_eq!(&bus.ram.bytes[0x100..0x104], &[0; 4]);
                }
            }
        }
    }

    /// A misaligned atomic traps on the alignment and never reaches the data bus, whatever the
    /// protection file would have said.
    #[test]
    fn atomic_misalignment_takes_priority_without_touching_data_bus() {
        let cases: [(Instr, Trap); 3] = [
            (
                Instr::LrW(LrW {
                    rd: Xreg::new(3),
                    rs1: Xreg::new(2),
                }),
                Trap::LoadMisaligned(Addr(0x101)),
            ),
            (
                Instr::ScW(ScW {
                    rd: Xreg::new(3),
                    rs1: Xreg::new(2),
                    rs2: Xreg::new(4),
                }),
                Trap::StoreMisaligned(Addr(0x101)),
            ),
            (
                Instr::AmoaddW(AmoaddW {
                    rd: Xreg::new(3),
                    rs1: Xreg::new(2),
                    rs2: Xreg::new(4),
                }),
                Trap::StoreMisaligned(Addr(0x101)),
            ),
        ];
        for (instr, expected) in cases {
            let mut bus = observed(&[instr.encode()]);
            let mut cpu = Cpu::new();
            cpu.regs[2] = 0x101;
            set_pmp(&mut cpu, 0x40, 0x90);
            assert_eq!(cpu.step(&mut bus), Err(expected));
            assert_eq!(bus.calls.len(), 1, "the fetch and nothing else");
        }
    }

    /// Software setting its own policy, then feeling it: the CSR writes are ordinary
    /// instructions, and the very next access is refused with no bus traffic.
    #[test]
    fn executing_csr_setup_denies_loads_and_stores_without_bus_effects() {
        let csr = |address| {
            Instr::Csrrw(Csrrw {
                rd: Xreg::ZERO,
                rs1: Xreg::new(1),
                csr: Csr::from_address(address).unwrap(),
            })
            .encode()
        };
        let load = Instr::Lw(Lw {
            rd: Xreg::new(3),
            rs1: Xreg::new(2),
            imm: Simm(0),
        })
        .encode();
        let store = Instr::Sw(Sw {
            rs1: Xreg::new(2),
            rs2: Xreg::new(3),
            imm: Simm(0),
        })
        .encode();
        for (instruction, cause) in [(load, 5), (store, 7)] {
            let mut bus = observed(&[
                addi(1, 0, 0x40),
                csr(pmp::ADDRESS_BASE),
                addi(1, 0, 0x90),
                csr(pmp::CONFIG_BASE),
                addi(2, 0, 0x100),
                instruction,
            ]);
            let mut cpu = Cpu::new();
            cpu.csrs.mtvec = 0x200;
            cpu.regs[3] = 0x1234;
            for _ in 0..5 {
                cpu.step(&mut bus).unwrap();
            }
            bus.calls.clear();
            cpu.step(&mut bus).unwrap();
            assert_eq!(
                (cpu.csrs.mcause, cpu.csrs.mtval, cpu.csrs.mepc),
                (cause, 0x100, 20)
            );
            assert_eq!((cpu.pc.word(), cpu.retired, cpu.regs[3]), (0x200, 5, 0x1234));
            // The fetch of the refused instruction and nothing after it: no data transaction
            // was even attempted.
            assert_eq!(bus.calls, [('r', Addr(20), 4)]);
            assert_eq!(&bus.ram.bytes[0x100..0x104], &[0; 4]);
            cpu.csrs
                .write(Csr::from_address(pmp::CONFIG_BASE).unwrap(), 0);
            assert_eq!(
                cpu.csrs.read(Csr::from_address(pmp::CONFIG_BASE).unwrap()),
                0x90
            );
        }
    }

    /// The database's `assembly` line for a mnemonic, read from the downloaded instruction files.
    ///
    /// `None` when the database is not present, so the test skips rather than fails on a checkout
    /// that has not run `make spec` — the gate always has.
    fn assembly_of(mnemonic: &str) -> Option<String> {
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/spec/udb");
        for extension in ["I", "M", "Zicsr", "Zalrsc", "Zaamo"] {
            let path = format!("{base}/{extension}/{mnemonic}.yaml");
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            for line in text.lines() {
                if let Some(rest) = line.trim_start().strip_prefix("assembly: ") {
                    return Some(rest.trim().trim_matches('"').to_string());
                }
            }
        }
        None
    }

    /// The term language compresses: one variant per *shape*, with the family as a tag, so `step`
    /// has seventeen arms rather than one per encoding. The specification lists operands per
    /// *instruction*, so this is the seam where they could drift — every operand a line names has
    /// to have a home in the variant that line builds, and the three places the variant is wider
    /// than its members are named here rather than left to be discovered.
    #[test]
    fn every_encoded_operand_has_a_home_in_the_term_language() {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        enum Slot {
            Rd,
            Rs1,
            Rs2,
            Imm,
            Target,
            Shamt,
            Csr,
            Zimm,
        }
        use Slot as Operand;

        /// The fields the variant for this instruction can carry. Wider than the instruction only
        /// where the shape is shared: `lr` has no `rs2`, both CSR forms share a family, and
        /// `fence` reserves `rd`/`rs1`/`imm12` rather than reading them.
        fn fields(op: Op) -> &'static [Operand] {
            use Operand::*;
            match op {
                Op::Upper(_) => &[Rd, Imm],
                Op::Jump(Jump::Jal) => &[Rd, Target],
                Op::Jump(Jump::Jalr) => &[Rd, Rs1, Imm],
                Op::Branch(_) => &[Rs1, Rs2, Target],
                Op::Load(_) => &[Rd, Rs1, Imm],
                Op::Store(_) => &[Rs1, Rs2, Imm],
                Op::AluImm(_) => &[Rd, Rs1, Imm],
                Op::Shift(_) => &[Rd, Rs1, Shamt],
                Op::Alu(_) | Op::MulDiv(_) | Op::Amo(_) => &[Rd, Rs1, Rs2],
                Op::Csr(k) if k.immediate() => &[Rd, Csr, Zimm],
                Op::Csr(_) => &[Rd, Csr, Rs1],
                Op::Misc(Misc::Fence) => &[Rd, Rs1, Imm],
                Op::Misc(_) => &[],
            }
        }

        fn operand(token: &str) -> Option<Operand> {
            use Operand::*;
            Some(match token {
                "rd" => Rd,
                "rs1" => Rs1,
                "rs2" => Rs2,
                "csr" => Csr,
                // `pred`/`succ` land inside the immediate field, which `fence` carries whole.
                "pred" | "succ" => return None,
                "xd" => Rd,
                "xs1" => Rs1,
                "xs2" => Rs2,
                "shamt" => Shamt,
                "imm" => Imm,
                _ => return None,
            })
        }

        // The database's `assembly` line, which is the spelling a reader sees. The build script
        // reads the same lines to generate the trait, so this is the generated layer checked
        // against its own source rather than against a second table.
        let mut checked = 0;
        for row in RV32IM.iter().flat_map(|class| class.rows.iter()) {
            let op = row.op;
            let allowed = fields(op);
            let Some(assembly) = assembly_of(op.name()) else {
                continue; // a wide-word instruction the database files differently
            };
            for token in assembly.split([',', '(', ')', ' ']) {
                let Some(mut kind) = operand(token.trim()) else {
                    continue;
                };
                // The database spells a jump or branch displacement `imm`; the term language calls
                // it a target, because that is what it is.
                if kind == Operand::Imm && matches!(op, Op::Jump(Jump::Jal) | Op::Branch(_)) {
                    kind = Operand::Target;
                }
                // The `i` forms of the CSR instructions call their five-bit source `imm` too.
                if kind == Operand::Imm && matches!(op, Op::Csr(k) if k.immediate()) {
                    kind = Operand::Zimm;
                }
                assert!(
                    allowed.contains(&kind),
                    "{}: `{token}` has no field in the variant for {op:?} ({allowed:?})",
                    op.name()
                );
            }
            checked += 1;
        }
        assert!(checked > 60, "the database was read: {checked}");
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
        assert!(matches!(d, Instr::Addi(AluOp { b: Simm(-1), .. })), "{d:?}");
        // lui x1, 0x80000
        let d = decode(0x8000_00b7).unwrap();
        assert!(
            matches!(
                d,
                Instr::Lui(Lui {
                    imm: UImm(0x8000_0000),
                    ..
                })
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

    /// A bus with a latency, so the cost of a transaction is visible as edges.
    struct Slow {
        bytes: [u8; 16],
        latency: u64,
    }

    impl Slow {
        fn new(word: Word, latency: u64) -> Self {
            let mut bytes = [0u8; 16];
            bytes[..4].copy_from_slice(&word.to_le_bytes());
            Slow { bytes, latency }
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
        fn read8(&mut self, a: Addr) -> Reply {
            Reply::after(self.read(a.get() as usize, 1), self.latency)
        }
        fn read16(&mut self, a: Addr) -> Reply {
            Reply::after(self.read(a.get() as usize, 2), self.latency)
        }
        fn read32(&mut self, a: Addr) -> Reply {
            Reply::after(self.read(a.get() as usize, 4), self.latency)
        }
        fn write8(&mut self, _a: Addr, _v: Word) -> u64 {
            self.latency
        }
        fn write16(&mut self, _a: Addr, _v: Word) -> u64 {
            self.latency
        }
        fn write32(&mut self, _a: Addr, _v: Word) -> u64 {
            self.latency
        }
    }

    /// The CPU is the driver, so what the bus charges is what the instruction costs.
    #[test]
    fn a_stalling_bus_costs_the_instruction_edges() {
        // `addi x1, x0, 1` — one fetch, no operands, so every edge is the fetch's.
        let word = (1 << 20) | (1 << 7) | 0b0010011;
        let edges = |latency| {
            let mut bus = Slow::new(word, latency);
            let mut cpu = Cpu::new();
            let (result, cycles) = cpu.step_cycles(&mut bus);
            result.expect("the instruction runs");
            cycles
        };
        let (quick, slow) = (edges(1), edges(4));
        assert!(slow > quick, "a slower bus must cost more edges: {slow} vs {quick}");
        // The fetch reads the word once, so a latency of four over a latency of one is three.
        assert_eq!(slow - quick, 3, "one fetch, three extra edges");
    }

    #[test]
    fn the_decoder_is_const() {
        assert_eq!(DECODED.op().name(), "beq");
        assert!(matches!(
            DECODED,
            Instr::Beq(Beq {
                target: Offset(0),
                ..
            })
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
        assert_eq!(rv64::mul(MulDiv::Mulw, 0x1_0000_0001, 2), 2);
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
            Instr::Lui(Lui { rd: console, imm: UImm(0x0000_1000) }),
            Instr::Addi(AluOp { k: Alu::Add, rd: scratch, a: Xreg::ZERO, b: Simm(b'H' as i32) }),
            Instr::Sb(Sb { rs1: console, rs2: scratch, imm: Simm(0) }),
            Instr::Addi(AluOp { k: Alu::Add, rd: scratch, a: Xreg::ZERO, b: Simm(b'i' as i32) }),
            Instr::Sb(Sb { rs1: console, rs2: scratch, imm: Simm(0) }),
            Instr::Addi(AluOp { k: Alu::Add, rd: scratch, a: Xreg::ZERO, b: Simm(b'\n' as i32) }),
            Instr::Sb(Sb { rs1: console, rs2: scratch, imm: Simm(0) }),
            Instr::Lui(Lui { rd: console, imm: UImm(0x0000_2000) }),
            Instr::Sb(Sb { rs1: console, rs2: Xreg::ZERO, imm: Simm(0) }),
            Instr::Beq(Beq { rs1: Xreg::ZERO, rs2: Xreg::ZERO, target: Offset(0) }),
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
        let i = Instr::Addi(AluOp { k: Alu::Add, rd: Xreg::new(1), a: Xreg::ZERO, b: Simm(42) });
        assert_eq!(i.to_string(), "addi x1, x0, 42");
        let i = Instr::Lw(Lw { rd: Xreg::new(3), rs1: Xreg::new(2), imm: Simm(-4) });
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

    fn mul(k: MulDiv) -> Instr {
        Instr::of(Op::MulDiv(k), Xreg::new(3), Xreg::new(1), Xreg::new(2), 0)
    }

    #[test]
    fn the_eight_members_are_in_the_table() {
        let rows = RV32IM
            .iter()
            .flat_map(|class| class.rows.iter())
            .filter(|row| matches!(row.op, Op::MulDiv(_)))
            .count();
        assert_eq!(rows, 8, "mul, mulh, mulhsu, mulhu, div, divu, rem, remu");
    }

    #[test]
    fn multiply_is_the_low_and_high_halves() {
        assert_eq!(run(mul(MulDiv::Mul), 6, 7), 42);
        // -6 * 7 = -42, and the high word is the sign extension.
        assert_eq!(run(mul(MulDiv::Mul), (-6i32) as Word, 7), (-42i32) as Word);
        assert_eq!(
            run(mul(MulDiv::Mulh), (-6i32) as Word, 7),
            Word::MAX,
            "high word of -42 is -1"
        );
        assert_eq!(run(mul(MulDiv::Mulhu), Word::MAX, Word::MAX), Word::MAX - 1);
        assert_eq!(
            run(mul(MulDiv::Mulhsu), (-1i32) as Word, 2),
            Word::MAX,
            "-1 * 2 as unsigned"
        );
    }

    /// The two rules a hand-written simulator gets wrong: division by zero, and `MIN / -1`.
    #[test]
    fn division_is_total() {
        assert_eq!(run(mul(MulDiv::Div), 7, 0), Word::MAX, "x / 0 is -1");
        assert_eq!(run(mul(MulDiv::Divu), 7, 0), Word::MAX, "x / 0 is all ones");
        assert_eq!(run(mul(MulDiv::Rem), 7, 0), 7, "x % 0 is x");
        assert_eq!(run(mul(MulDiv::Remu), 7, 0), 7, "x % 0 is x");
        assert_eq!(
            run(mul(MulDiv::Div), i32::MIN as Word, (-1i32) as Word),
            i32::MIN as Word,
            "MIN / -1 wraps to MIN rather than trapping"
        );
        assert_eq!(run(mul(MulDiv::Rem), i32::MIN as Word, (-1i32) as Word), 0);
        assert_eq!(
            run(mul(MulDiv::Div), (-7i32) as Word, 2),
            (-3i32) as Word,
            "truncates to zero"
        );
        assert_eq!(
            run(mul(MulDiv::Rem), (-7i32) as Word, 2),
            (-1i32) as Word,
            "sign follows the dividend"
        );
    }

    /// Division is total: the two rules are checkable without a machine, at both widths.
    #[test]
    fn division_is_total_at_both_widths() {
        // MIN / -1 wraps to MIN; x / 0 is -1; x % 0 is x.
        assert_eq!(rv32::mul(MulDiv::Div, rv32::SIGN, rv32::MAX), rv32::SIGN);
        assert_eq!(rv32::mul(MulDiv::Rem, rv32::SIGN, rv32::MAX), 0);
        assert_eq!(rv32::mul(MulDiv::Divu, 1, 0), rv32::MAX);
        assert_eq!(rv32::mul(MulDiv::Remu, 1, 0), 1);

        assert_eq!(rv64::mul(MulDiv::Div, rv64::SIGN, rv64::MAX), rv64::SIGN);
        assert_eq!(rv64::mul(MulDiv::Rem, rv64::SIGN, rv64::MAX), 0);
        assert_eq!(rv64::mul(MulDiv::Divu, 1, 0), rv64::MAX);
        assert_eq!(rv64::mul(MulDiv::Remu, 1, 0), 1);
        // And the wide answers are wide: -1 / -1 is one at either width, but the quotient of
        // the sign bit by one is the sign bit, not a thirty-two-bit answer in a wide hat.
        assert_eq!(rv64::mul(MulDiv::Div, rv64::MAX, rv64::MAX), 1);
        assert_eq!(rv64::mul(MulDiv::Div, rv64::SIGN, 1), rv64::SIGN);
    }
}

#[cfg(test)]
mod system {
    use super::*;

    fn csrrw(rd: u8, csr: Csr, rs1: u8) -> Instr {
        Instr::Csrrw(Csrrw { rd: Xreg::new(rd), rs1: Xreg::new(rs1), csr })
    }

    fn csrrs(rd: u8, csr: Csr, rs1: u8) -> Instr {
        Instr::Csrrs(Csrrs { rd: Xreg::new(rd), rs1: Xreg::new(rs1), csr })
    }

    fn csrrc(rd: u8, csr: Csr, rs1: u8) -> Instr {
        Instr::Csrrc(Csrrc { rd: Xreg::new(rd), rs1: Xreg::new(rs1), csr })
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

    /// A trap with no handler is fatal; with one, it lands in `mtvec` and records why.
    #[test]
    fn a_trap_with_a_handler_enters_it() {
        let mut ram = crate::tests::Ram::new(0x1000);
        // At 0x40: the handler, which is a jump to itself.
        ram.load_words_at(
            0x40 / 4,
            &[Instr::Beq(Beq { rs1: Xreg::ZERO, rs2: Xreg::ZERO, target: Offset(0) })
            .encode()],
        );
        let mut cpu = Cpu::new();
        cpu.csrs.mtvec = 0x40;
        cpu.pc = Addr(0x100);

        // An illegal word at 0x100.
        ram.write32(Addr(0x100), 0x0000_0000);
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
        ram.write32(
            Addr(4),
            Instr::Lui(Lui { rd: Xreg::new(11), imm: UImm(0x1_0000) })
            .encode(),
        );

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
                if matches!(instr, Instr::Fence(Fence { .. }) | Instr::Ecall(Ecall) | Instr::Ebreak(Ebreak) | Instr::Mret(Mret))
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
                // `lr` pins bits 24..20 to zero — the field is not an operand of the instruction —
                // so the word's bits there are the encoding, not a register.
                if rs2 && !matches!(instr, Instr::LrW(LrW { .. }) | Instr::LrD(LrD { .. })) {
                    assert_eq!(o.rs2 as Word, (word >> 20) & 0x1f, "{name} rs2");
                }
                match instr {
                    // The I field carries funct7 above the amount, so only its low five bits are
                    // the operand.
                    Instr::Slli(AluOp { k: Alu::Sll, .. }) | Instr::Srli(AluOp { k: Alu::Srl, .. }) | Instr::Srai(AluOp { k: Alu::Sra, .. }) | Instr::Slliw(AluOp { k: Alu::Sllw, .. })
                    | Instr::Srliw(AluOp { k: Alu::Srlw, .. }) | Instr::Sraiw(AluOp { k: Alu::Sraw, .. }) => {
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
        ram.load_words_at(0x40 / 4, &[Instr::Mret(Mret).encode()]);
        ram.load_words(&[Instr::Lui(Lui { rd: Xreg::new(1), imm: UImm(0x1_0000) })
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
        cpu.raise(Interrupt::MachineTimer);
        cpu.step(&mut ram).expect("handled");
        cpu.step(&mut ram).expect("mret");

        assert!(
            cpu.csrs.mstatus.interrupts_enabled(),
            "mret restored the global enable"
        );

        // The handler would have dealt with the device; then it asks again.
        cpu.clear(Interrupt::MachineTimer);
        cpu.raise(Interrupt::MachineTimer);
        cpu.step(&mut ram).expect("handled");
        assert_eq!(cpu.pc.word(), 0x40, "the second interrupt is taken too");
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
        ram.write32(Addr(0x0), 0x0000_0000);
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
        ram.load_words(&[Instr::Mret(Mret).encode()]);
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
        Instr::of(
            Op::Amo(k),
            Xreg::new(rd),
            Xreg::new(rs1),
            Xreg::new(rs2),
            0,
        )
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
        ram.write32(Addr(0x200), 0xabcd_ef01);
        cpu.regs[2] = 0x200;
        cpu.regs[4] = 0x1234;

        cpu.step(&mut ram).unwrap();
        assert_eq!(cpu.regs[1], 0xabcd_ef01, "lr read the word");
        assert_eq!(cpu.reservation, Some(Addr(0x200)));

        cpu.step(&mut ram).unwrap();
        assert_eq!(cpu.regs[3], 1, "sc succeeded");
        assert_eq!(ram.read32(Addr(0x200)).value, 0x1234, "and wrote");
        assert_eq!(cpu.reservation, None, "and cleared the reservation");
    }

    #[test]
    fn sc_fails_when_the_reservation_is_gone() {
        let (mut ram, mut cpu) = machine(&[amo(Amo::Sc, 3, 2, 4)]);
        ram.write32(Addr(0x200), 0xabcd_ef01);
        cpu.regs[2] = 0x200;
        cpu.regs[4] = 0x1234;

        cpu.step(&mut ram).unwrap();
        assert_eq!(cpu.regs[3], 0, "no reservation, no store");
        assert_eq!(ram.read32(Addr(0x200)).value, 0xabcd_ef01, "memory untouched");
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
            ram.write32(Addr(0x200), start);
            cpu.regs[2] = 0x200;
            cpu.regs[4] = operand;
            cpu.step(&mut ram).unwrap();
            assert_eq!(cpu.regs[1], start, "{} returns the old value", k.name());
            assert_eq!(ram.read32(Addr(0x200)).value, want, "{} wrote the new one", k.name());
        }
    }

    /// Signed and unsigned min/max disagree, which is why both exist.
    #[test]
    fn min_and_max_are_signed_or_not() {
        let (mut ram, mut cpu) = machine(&[amo(Amo::Min, 1, 2, 4)]);
        ram.write32(Addr(0x200), (-1i32) as Word);
        cpu.regs[2] = 0x200;
        cpu.regs[4] = 1;
        cpu.step(&mut ram).unwrap();
        assert_eq!(ram.read32(Addr(0x200)).value, (-1i32) as Word, "signed min: -1 < 1");

        let (mut ram, mut cpu) = machine(&[amo(Amo::Minu, 1, 2, 4)]);
        ram.write32(Addr(0x200), (-1i32) as Word);
        cpu.regs[2] = 0x200;
        cpu.regs[4] = 1;
        cpu.step(&mut ram).unwrap();
        assert_eq!(ram.read32(Addr(0x200)).value, 1, "unsigned min: 1 < 0xffff_ffff");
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
        ram.write32(Addr(0x200), 5);
        cpu.regs[4] = 6;
        cpu.step(&mut ram).unwrap();
        assert_eq!(ram.read32(Addr(0x200)).value, 11, "amoadd with aq/rl set still adds");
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
