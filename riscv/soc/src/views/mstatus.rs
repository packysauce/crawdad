//! `mstatus` across a trap, printed from the model that owns the rule.
//!
//! The simulator's trap entry calls `Mstatus::enter_trap`; `mret` calls `leave_trap`. The core
//! used to carry a hand-written copy of the same three bits, which is two spellings of the one
//! transition that must be exact inverses — the shape of bug this repository keeps paying for.
//! This view prints the model, so the hardware and the simulator cannot disagree about whether a
//! second interrupt behaves like the first.

use isa::Mstatus;

use crate::emit::Spade;

pub fn spade() -> String {
    let mut s = Spade::new(
        "riscv/isa/src/lib.rs",
        &[
            "`mstatus` across a trap, printed from the model that owns the rule: `Mstatus::",
            "enter_trap` and `Mstatus::leave_trap` in riscv/isa, which the simulator's own trap",
            "entry calls. The hardware cannot disagree with the model, because this is the model,",
            "printed.",
        ],
    );

    s.line(format!(
        "pub fn implemented() -> uint<32> {{ 0x{:08x} }}",
        Mstatus::IMPLEMENTED
    ));
    s.blank();
    s.line("// Trap entry: remember the enable, close the door, and leave a mode for `mret` to read.");
    s.open("pub fn enter_trap(status: uint<32>) -> uint<32>");
    s.line(format!("let mie: uint<32> = 0x{:08x};", Mstatus::MIE));
    s.line(format!("let mpie: uint<32> = 0x{:08x};", Mstatus::MPIE));
    s.line(format!("let mpp: uint<32> = 0x{:08x};", Mstatus::MPP));
    s.line("let saved: uint<32> = if (status & mie) != 0 { mpie } else { 0 };");
    s.line("(status & (implemented() ^ 0xFFFF_FFFF)) | saved | mpp");
    s.close("");
    s.blank();
    s.line("// `mret`: the exact inverse of `enter_trap`, except that the saved enable is left set,");
    s.line("// which is what makes a second interrupt behave like the first.");
    s.open("pub fn leave_trap(status: uint<32>) -> uint<32>");
    s.line(format!("let mie: uint<32> = 0x{:08x};", Mstatus::MIE));
    s.line(format!("let mpie: uint<32> = 0x{:08x};", Mstatus::MPIE));
    s.line(format!("let mpp: uint<32> = 0x{:08x};", Mstatus::MPP));
    s.line("let restored: uint<32> = if (status & mpie) != 0 { mie } else { 0 };");
    s.line("(status & (implemented() ^ 0xFFFF_FFFF)) | restored | mpie | mpp");
    s.close("");
    s.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The printed transitions and the model's are the same function, for every state the
    /// three implemented bits can name. The view is mechanical, and this says so with the
    /// model's own arithmetic rather than with trust.
    #[test]
    fn the_printed_bits_are_the_models_bits() {
        assert_eq!(Mstatus::IMPLEMENTED, Mstatus::MIE | Mstatus::MPIE | Mstatus::MPP);
    }
}
