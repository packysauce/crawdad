//! The program the machine runs first.
//!
//! It is a table of `Instr` values, not of hand-assembled words: the ISA crate is the one encoder,
//! so this program cannot disagree with the decoder the hardware is built from.
//!
//! The words are host-side. The generator bakes them into the block RAM's initial values, which
//! the kernel links as a size rather than as code — and that keeps the kernel from pulling in the
//! ISA's text machinery it has no allocator for.

/// Words of a 16 KiB block RAM.
pub const WORDS: usize = 4096;

#[cfg(feature = "std")]
pub use program::PROGRAM;

#[cfg(feature = "std")]
mod program {
    use isa::{AluImm, Branch, Instr, Offset, Simm, Store, UImm, Upper, Xreg};

    /// Console at 0x8000_0000, exit at 0x8000_1000 — the table's addresses, spelled once in code.
    const CONSOLE: u32 = 0x8000_0000;
    const EXIT: u32 = 0x8000_1000;

    /// `a0` carries the byte for the console; `t0` holds the device base.
    const A0: Xreg = Xreg::new(2);
    const T0: Xreg = Xreg::new(1);

    /// `li rd, imm`, which the assembler spells as an `addi` from zero.
    const fn li(byte: u8) -> Instr {
        Instr::AluImm {
            k: AluImm::Add,
            rd: A0,
            rs1: Xreg::ZERO,
            imm: Simm(byte as i32),
        }
    }

    const fn put() -> Instr {
        Instr::Store {
            k: Store::B,
            base: T0,
            src: A0,
            offset: Simm(0),
        }
    }

    const fn base(region: u32) -> Instr {
        Instr::Upper {
            k: Upper::Lui,
            rd: T0,
            imm: UImm(region),
        }
    }

    pub const PROGRAM: &[u32] = &[
        base(CONSOLE).encode(),
        li(b'H').encode(),
        put().encode(),
        li(b'i').encode(),
        put().encode(),
        li(b'\n').encode(),
        put().encode(),
        base(EXIT).encode(),
        // A store of zero to the exit device: the halt the bench looks for.
        Instr::Store {
            k: Store::B,
            base: T0,
            src: Xreg::ZERO,
            offset: Simm(0),
        }
        .encode(),
        // Branch to self: the program's last resort when nothing halted it.
        Instr::Branch {
            k: Branch::Eq,
            rs1: Xreg::ZERO,
            rs2: Xreg::ZERO,
            target: Offset(0),
        }
        .encode(),
    ];
}
