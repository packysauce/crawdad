//! The machine as the microcode sees it: a `Core` of capabilities, and what an instruction answers.
//!
//! An instruction body gets one argument and nothing else. It can read and write the register
//! file, read and write CSRs, ask the pc, and transact with the bus — the whole machine, and no
//! way to reach the decoder that called it. That is the seam the tracer hangs a span on and the
//! test double implements.

use crate::{pmp, Addr, Alu, Amo, Bus, Csr, Cpu, MulDiv, Trap, Word, Xreg};

/// Where the next instruction is. `Fall` is the word after this one, wherever the fetch put it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flow {
    Fall,
    To(Addr),
}

/// What running one instruction did: it fell through, it leapt, or it trapped.
pub type Outcome = Result<Flow, Trap>;

/// The three ways a CSR instruction combines its source with the register.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CsrHow {
    /// `csrrw`: the source replaces the register.
    Replace,
    /// `csrrs`: the source's bits are set.
    Set,
    /// `csrrc`: the source's bits are cleared.
    Clear,
}

impl CsrHow {
    const fn apply(self, old: Word, source: Word) -> Word {
        match self {
            CsrHow::Replace => source,
            CsrHow::Set => old | source,
            CsrHow::Clear => old & !source,
        }
    }
}

/// What a store writes, and where it reads it from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stored {
    Byte(Xreg),
    Half(Xreg),
    Word(Xreg),
}

impl Stored {
    /// The bytes this store writes, which is what its span says.
    const fn width(self) -> u32 {
        match self {
            Stored::Byte(_) => 8,
            Stored::Half(_) => 16,
            Stored::Word(_) => 32,
        }
    }

    fn source(self) -> Xreg {
        match self {
            Stored::Byte(r) | Stored::Half(r) | Stored::Word(r) => r,
        }
    }
}

/// A value operation: `add`/`addi`, `sll`/`slli`, `and`/`andi`, and each of their wide forms.
///
/// The operands are type parameters, so the register form and the immediate form are the same
/// instruction with a different second operand. `add` is `AluOp<Xreg, Xreg>` and `addi` is
/// `AluOp<Xreg, Simm>`; the body below never learns which it got.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AluOp<A, B> {
    pub k: Alu,
    pub rd: Xreg,
    pub a: A,
    pub b: B,
}

/// A multiply or divide: the same shape as [`AluOp`] over a different algebra.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MulOp<A, B> {
    pub k: MulDiv,
    pub rd: Xreg,
    pub a: A,
    pub b: B,
}

/// An instruction that knows how to run itself.
///
/// One impl per generated instruction struct, in `microcode/`: the operands are the struct's own
/// fields, so a body reads `self.rs1` and never mistakes an argument for another. `next` is the
/// fetch's answer — the address of the following word — because the length of an instruction is a
/// property of the fetch, not of the instruction.
///
pub trait Instruction {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome;
}

/// The capability surface a microcode body is given.
pub struct Core<'a, B: Bus> {
    pub(crate) cpu: &'a mut Cpu,
    pub(crate) bus: &'a mut B,
    /// Clock edges spent since this core was handed out: every transaction's own cost, added up.
    edges: u64,
}

impl<'a, B: Bus> Core<'a, B> {
    pub(crate) fn new(cpu: &'a mut Cpu, bus: &'a mut B) -> Core<'a, B> {
        Core {
            cpu,
            bus,
            edges: 0,
        }
    }

    /// The edges this instruction has spent so far.
    pub(crate) fn edges(&self) -> u64 {
        self.edges
    }

    pub(crate) fn taken(&mut self) -> Option<crate::Interrupt> {
        self.cpu.csrs.taken()
    }

    pub(crate) fn enter(&mut self, trap: Trap) -> Result<(), Trap> {
        let entered = self.cpu.enter(trap);
        entered
    }

    pub(crate) fn set_pc(&mut self, at: Addr) {
        self.cpu.pc = at;
    }

    pub(crate) fn retire(&mut self) {
        self.cpu.retired += 1;
    }

    /// The raw transactions the fetch uses, before the verbs' alignment and sign rules: a fetch
    /// has its own policy (a halfword first, then the word) and must not inherit a load's.
    pub(crate) fn raw_read16(&mut self, at: Addr) -> Word {
        let reply = self.bus.read16(at);
        self.edges += reply.edges;
        reply.value
    }

    pub(crate) fn raw_read32(&mut self, at: Addr) -> Word {
        let reply = self.bus.read32(at);
        self.edges += reply.edges;
        reply.value
    }

    /// The fetch succeeded as a whole; tell whoever is watching the bus.
    pub(crate) fn fetched(&mut self, word: Word) {
        self.bus.fetched(word);
    }

    /// Where this instruction was fetched from.
    pub fn pc(&self) -> Addr {
        self.cpu.pc
    }

    pub fn reg(&self, r: Xreg) -> Word {
        self.cpu.get(r)
    }

    /// Write a register. `x0` keeps its zero here, once, for every instruction.
    pub fn set_reg(&mut self, r: Xreg, value: Word) {
        self.cpu.set(r, value);
    }

    pub fn csr(&self, c: Csr) -> Word {
        self.cpu.csrs.read(c)
    }

    pub fn set_csr(&mut self, c: Csr, value: Word) {
        self.cpu.csrs.write(c, value);
    }

    /// The address `lr` reserved, and the only address `sc` can succeed on.
    pub fn reservation(&self) -> Option<Addr> {
        self.cpu.reservation
    }

    pub fn set_reservation(&mut self, at: Option<Addr>) {
        self.cpu.reservation = at;
    }

    pub fn read8(&mut self, a: Addr) -> Word {
        let reply = self.bus.read8(a);
        self.edges += reply.edges;
        reply.value
    }

    pub fn read16(&mut self, a: Addr) -> Word {
        let reply = self.bus.read16(a);
        self.edges += reply.edges;
        reply.value
    }

    pub fn read32(&mut self, a: Addr) -> Word {
        let reply = self.bus.read32(a);
        self.edges += reply.edges;
        reply.value
    }

    pub fn write8(&mut self, a: Addr, v: Word) {
        self.edges += self.bus.write8(a, v);
    }

    pub fn write16(&mut self, a: Addr, v: Word) {
        self.edges += self.bus.write16(a, v);
    }

    pub fn write32(&mut self, a: Addr, v: Word) {
        self.edges += self.bus.write32(a, v);
    }
}

// ---------------------------------------------------------------------------------------------
// The machine's operations.
//
// A microcode body is a sentence about the machine, and the sentence is these verbs. Each one
// carries a rule that would otherwise be repeated at every call site — an address is base plus
// offset, a word access must be aligned, a byte read is sign-extended or not — so the rule is
// written once and the body says what the instruction *does* rather than how the trap is spelled.

use crate::{Offset, Simm};

impl<B: Bus> Core<'_, B> {
    /// The address a load or store forms: the base register plus the offset.
    pub fn effective(&self, base: Xreg, offset: Simm) -> Addr {
        Addr::from_word(self.reg(base).wrapping_add(offset.0 as Word))
    }

    /// Read a word.
    pub fn word(&mut self, at: Addr) -> Result<Word, Trap> {
        verb!("read", format_args!("{:#010x} 32", at.get()), {
            self.allowed_to_load(at, 4)?;
            Ok(self.read32(at))
        })
    }

    /// Read a halfword, zero-extended.
    pub fn half(&mut self, at: Addr) -> Result<Word, Trap> {
        verb!("read", format_args!("{:#010x} 16", at.get()), {
            self.allowed_to_load(at, 2)?;
            Ok(self.read16(at))
        })
    }

    /// Read a byte, zero-extended.
    pub fn byte(&mut self, at: Addr) -> Result<Word, Trap> {
        verb!("read", format_args!("{:#010x} 8", at.get()), {
            self.allowed_to_load(at, 1)?;
            Ok(self.read8(at))
        })
    }

    /// Write a word.
    pub fn put_word(&mut self, at: Addr, value: Word) -> Result<(), Trap> {
        self.allowed_to_store(at, 4)?;
        self.write32(at, value);
        Ok(())
    }

    /// Write the low half of a value.
    pub fn put_half(&mut self, at: Addr, value: Word) -> Result<(), Trap> {
        self.allowed_to_store(at, 2)?;
        self.write16(at, value & 0xffff);
        Ok(())
    }

    /// Write the low byte of a value.
    pub fn put_byte(&mut self, at: Addr, value: Word) -> Result<(), Trap> {
        self.allowed_to_store(at, 1)?;
        self.write8(at, value & 0xff);
        Ok(())
    }

    /// A fetch asks the same question a load does, but reports the other trap: an instruction
    /// access fault is not a load fault, and a handler that cannot tell them apart cannot page
    /// one without paging the other.
    pub(crate) fn check_fetch(&self, at: Addr, size: u64) -> Result<(), Trap> {
        self.cpu.check_access(at, size, pmp::Access::Execute)
    }

    /// Alignment first, then the protection file. Both are "no" for different reasons, and only
    /// one of them is the program's fault, so they stay two traps.
    fn allowed_to_load(&self, at: Addr, size: u64) -> Result<(), Trap> {
        if at.get() & (size - 1) != 0 {
            return Err(Trap::LoadMisaligned(at));
        }
        self.cpu.check_access(at, size, pmp::Access::Read)
    }

    fn allowed_to_store(&self, at: Addr, size: u64) -> Result<(), Trap> {
        if at.get() & (size - 1) != 0 {
            return Err(Trap::StoreMisaligned(at));
        }
        self.cpu.check_access(at, size, pmp::Access::Write)
    }

    /// Write a register's low bytes to memory: the width is part of the instruction, so it is part
    /// of the verb rather than a choice the body makes at the call site.
    pub fn store(&mut self, at: Addr, what: Stored) -> Outcome {
        verb!("write", format_args!("{:#010x} {}", at.get(), what.width()), {
            let value = self.reg(what.source());
            match what {
                Stored::Byte(_) => self.put_byte(at, value)?,
                Stored::Half(_) => self.put_half(at, value)?,
                Stored::Word(_) => self.put_word(at, value)?,
            }
            Ok(Flow::Fall)
        })
    }

    /// Put a value in a register and fall through — what every value instruction does.
    pub fn put(&mut self, rd: Xreg, value: Word) -> Outcome {
        verb!("write_rd", format_args!("{rd}"), {
            self.set_reg(rd, value);
            Ok(Flow::Fall)
        })
    }

    /// Link and go: the fall-through address into `rd`, then to `target`. `jal` and `jalr` differ
    /// only in how the target is formed.
    pub fn link(&mut self, rd: Xreg, next: Addr, target: Addr) -> Outcome {
        self.set_reg(rd, next.word());
        Ok(Flow::To(target))
    }

    /// Read, combine, write. `rd` receives the old value; the CSR receives what `how` makes of it.
    /// The three register forms and the three immediate forms are one operation over two sources.
    pub fn csr_update(&mut self, rd: Xreg, csr: Csr, source: Word, how: CsrHow) -> Outcome {
        verb!("csr", format_args!("{csr:?} {how:?}"), {
            let old = self.csr(csr);
            self.set_csr(csr, how.apply(old, source));
            self.put(rd, old)
        })
    }

    /// Read, combine, write: the read-modify-write the A extension exists for. `rd` receives the
    /// value that was there, which is why a swap is a load and a store in one instruction.
    pub fn recycle(&mut self, at: Addr, other: Word, k: Amo) -> Result<Word, Trap> {
        // An atomic is a store that happens to read first: the alignment and the permission are
        // the store's, which is why a swap into a read-only window is a store access fault.
        self.allowed_to_store(at, 4)?;
        let old = self.read32(at);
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
            // `lr`/`sc` are their own instructions and the doubleword forms never reach here.
            _ => crate::unreachable_is_a_table_bug(),
        };
        self.write32(at, new);
        Ok(old)
    }

    /// `sc.w`: write only if the reservation is still held, and say whether it was. A successful
    /// store clears the reservation; a failed one leaves it, which is the conservative reading of
    /// "may succeed only if no store from another hart" — the hart's own store is the only one this
    /// machine models.
    pub fn store_if_reserved(&mut self, at: Addr, value: Word) -> Result<bool, Trap> {
        // A misaligned store is a fault whether or not the reservation would have held it, so
        // the check comes before the question of whether there is anything to store.
        self.allowed_to_store(at, 4)?;
        if self.reservation() != Some(at) {
            return Ok(false);
        }
        self.write32(at, value);
        self.set_reservation(None);
        Ok(true)
    }

    /// Take a branch, or fall through.
    pub fn jump(&mut self, taken: bool, target: Offset) -> Outcome {
        Ok(if taken {
            Flow::To(self.pc().add(target.0 as Word))
        } else {
            Flow::Fall
        })
    }

    /// The bits of an operand as a word, for the operations that take a value.
    pub fn value(&self, operand: impl crate::Operand) -> Word {
        operand.read(self)
    }
}

/// One instruction, as a span when tracing is on and as a plain call when it is not.
///
/// `detail` is the instruction, formatted the way the disassembler prints it, so a timeline reads
/// `addi x5, x6, 7` rather than a tuple of numbers.
#[cfg(feature = "trace")]
macro_rules! traced {
    ($name:literal, $detail:expr, $call:expr) => {{
        let span = tracing::info_span!($name, detail = %$detail);
        let _entered = span.enter();
        $call
    }};
}

#[cfg(not(feature = "trace"))]
macro_rules! traced {
    ($name:literal, $detail:expr, $call:expr) => {{
        let _ = &$detail;
        $call
    }};
}

/// One verb, as a span when tracing is on and as the body alone when it is not.
///
/// The microcode reaches the machine only through these, so the spans are the *whole* of what an
/// instruction does — and each verb lands in a known phase, which is what lets a trace answer
/// "which stage does this cost" instead of a table claiming it.
#[cfg(feature = "trace")]
macro_rules! verb {
    ($name:literal, $detail:expr, $body:block) => {{
        let span = tracing::info_span!($name, detail = %$detail);
        let _entered = span.enter();
        $body
    }};
}

#[cfg(not(feature = "trace"))]
macro_rules! verb {
    ($name:literal, $detail:expr, $body:block) => {{
        let _ = &$detail;
        $body
    }};
}

pub(crate) use traced;
pub(crate) use verb;
