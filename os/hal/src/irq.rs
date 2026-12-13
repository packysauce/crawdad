//! The two numbers an interrupt has, and why they are two.
//!
//! RISC-V has one trap entry per privilege mode, so `mcause` tells you the *class* of trap and
//! nothing more. An interrupt controller - the PLIC - tells you the *source*. Different
//! namespaces, same-looking small integers, and writing one where the other belongs is the bug
//! this file exists to make impossible:
//!
//! > the FU540's UART0 is **source 4** in the PLIC and arrives as **mcause 11** (machine
//! > external). A table once wrote 10 in the cause field, and nothing could see it.
//!
//! (The table then went on to write 10 as the *source* as well, which is `virt`'s 16550 and the
//! FU540's GPIO3 — and the kernel copied it, so the two agreed. Both now read the number from the
//! board's row, and the row is checked against the board's device tree.)
//!
//! The vocabulary lives in `hal` rather than in the machine table because the controller driver
//! is here, and because a cause is the ISA's idea rather than one board's.

/// A `mcause` code: the class of trap the ISA names.
///
/// A newtype rather than a `u32`, because the bug this replaces was two different numbers in one
/// field — the PLIC's source was written where a cause goes, and a cause there is 11 (machine
/// external). A cause and a source are as different as a postal code and a street number, and the
/// compiler can keep them apart at no cost.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cause(u32);

impl Cause {
    /// Machine software interrupt.
    pub const MACHINE_SOFTWARE: Cause = Cause(3);
    /// Machine timer interrupt; the one every machine here has.
    pub const MACHINE_TIMER: Cause = Cause(7);
    /// Machine external interrupt: what a controller's sources all arrive as.
    pub const MACHINE_EXTERNAL: Cause = Cause(11);

    pub const fn new(code: u32) -> Cause {
        Cause(code)
    }

    pub const fn get(self) -> u32 {
        self.0
    }

    /// The class, in words. Three of these are the machine-mode trio; everything else is an
    /// exception, which is a different question.
    pub const fn name(self) -> &'static str {
        match self.0 {
            3 => "software",
            7 => "timer",
            11 => "external",
            _ => "exception or custom",
        }
    }
}

/// An interrupt controller's own number for a source — the PLIC's, not the ISA's.
///
/// `IrqSource` rather than `Source`, which this file already uses for *clock* sources: a clock's
/// source and an interrupt's source are two more things that share a word and mean different
/// things, which is the whole point of writing them down.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct IrqSource(u32);

impl IrqSource {
    pub const fn new(number: u32) -> IrqSource {
        IrqSource(number)
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

