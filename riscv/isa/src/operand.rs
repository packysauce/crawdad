//! What an instruction operand can be, and what it takes to be one.
//!
//! The ISA is built the same way twice: `add` and `addi`, `sll` and `slli`, `add` and `addw` are
//! one operation over operands that happen to come from different places — a register, a
//! sign-extended immediate, a shift amount. So the *operand* is the type parameter, and the body
//! is written once for the register form and the immediate form both.
//!
//! That is the whole trick: `AluOp<Xreg, Xreg>` is `add`, `AluOp<Xreg, Simm>` is `addi`, and
//! `AluOp<Xreg, Shamt>` is `slli`. One `impl`, three instructions, and the difference between them
//! is a type rather than a copy of a body.

use core::fmt::Display;

use crate::{Bus, Core, Shamt, Simm, UImm, Word, Xreg};

/// A value an instruction reads, or the bits it encodes to.
pub trait Operand: Copy + Display {
    /// Read it: a register's contents, or the value the encoding carries.
    fn read<M: Bus>(&self, core: &Core<'_, M>) -> Word;
}

impl Operand for Xreg {
    fn read<M: Bus>(&self, core: &Core<'_, M>) -> Word {
        core.reg(*self)
    }
}

impl Operand for Simm {
    fn read<M: Bus>(&self, _: &Core<'_, M>) -> Word {
        self.0 as Word
    }
}

impl Operand for Shamt {
    fn read<M: Bus>(&self, _: &Core<'_, M>) -> Word {
        self.0 as Word
    }
}

impl Operand for UImm {
    fn read<M: Bus>(&self, _: &Core<'_, M>) -> Word {
        self.0
    }
}
