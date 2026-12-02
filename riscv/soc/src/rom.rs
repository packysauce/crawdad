//! The program the machine runs first.
//!
//! It is assembly — a [`Body`] of instructions, not a table of hand-assembled words — and the ISA
//! crate is the one encoder, so this program cannot disagree with the decoder the hardware is
//! built from. The addresses are the table's, spelled once in code.
//!
//! The words are host-side. The generator bakes them into the block RAM's initial values, which
//! the kernel links as a size rather than as code — and that keeps the kernel from pulling in the
//! ISA's text machinery it has no allocator for.

/// Words of one bram window.
///
/// A window is one bram instance, so this follows the table's program memory rather than restating
/// it: the number was written by hand as the size of a 16 KiB block RAM, and the same block RAM is
/// two windows now.
pub const WORDS: usize = (crate::MEMORY0_SIZE / 4) as usize;

#[cfg(feature = "std")]
pub use program::PROGRAM;

#[cfg(feature = "std")]
mod program {
    use isa::asm::Body;
    use isa::{Instr, Simm, Store, Xreg};

    /// Console at 0x8000_0000, exit at 0x8000_1000 — the table's addresses, spelled once in code.
    const CONSOLE: u32 = 0x8000_0000;
    const EXIT: u32 = 0x8000_1000;

    /// `a0` carries the byte for the console; `t0` holds the device base.
    const A0: Xreg = Xreg::new(2);
    const T0: Xreg = Xreg::new(1);

    /// One store of a register's low byte to the device `t0` points at.
    const fn put(src: Xreg) -> Instr {
        Instr::Store {
            k: Store::B,
            base: T0,
            src,
            offset: Simm(0),
        }
    }

    /// Ten words, and every one of them named: the room is the program.
    const BODY: Body<10> = Body::at(0)
        .lui(T0, CONSOLE)
        .li(A0, b'H' as u32)
        .push(put(A0))
        .li(A0, b'i' as u32)
        .push(put(A0))
        .li(A0, b'\n' as u32)
        .push(put(A0))
        .lui(T0, EXIT)
        // A store of zero to the exit device: the halt the bench looks for.
        .push(put(Xreg::ZERO))
        // Branch to self: the program's last resort when nothing halted it.
        .spin();

    pub const PROGRAM: &[u32] = &BODY.finish();
}
