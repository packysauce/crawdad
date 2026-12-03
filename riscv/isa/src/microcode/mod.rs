//! The instructions, one `impl` each: the only hand-written instruction knowledge in the crate.
//!
//! Every instruction is a generated struct carrying its own operands, and implements
//! [`Instruction`] here — so a decoded word runs itself, `Instr::Addi(i) => i.exec(core, next)`,
//! instead of the machine knowing a method per instruction.
//!
//! A body is a sentence about the machine, and the verbs are
//! [`Core`]'s: `effective`, `word`, `half`, `byte`, `store`, `put`, `jump`, `link`,
//! `csr_update`, `recycle`. Each carries a rule — an address is base plus offset, a word access is
//! aligned, a store writes the low bytes — so the rule is written once and the body says what the
//! instruction does.

#[allow(unused_variables)]
mod a;
#[allow(unused_variables)]
mod i;
#[allow(unused_variables)]
mod system;
mod value;
#[allow(unused_variables)]
mod zicsr;

// The bodies are here, so this is where the names they use must be in scope: the generated
// instruction structs, the two word types, and the machine they are given.
use crate::*;
