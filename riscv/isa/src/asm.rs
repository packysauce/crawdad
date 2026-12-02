//! Assembly: a program as instructions, and the pseudo-instructions an assembly has.
//!
//! The table says what an instruction *is*. `Instr` is the term language and `encode` packs it, so
//! a decoder, a renderer and the hardware's own decode all read the same rows. What a *program*
//! wants on top of that is the two things every assembler provides:
//!
//! - pseudo-instructions, because `li rd, 0x4000` is how a person writes a constant and
//!   `lui`+`addi` is how the machine holds one, and
//! - a body that knows the address it will run at, so "here" and a region's base are operands
//!   rather than arguments.
//!
//! Everything here is `const`, so a program stays a `const` and reaches the hardware already
//! encoded — which is what the hand-assembled ROM used to be.
//!
//! What is deliberately missing is *symbol* resolution. A label the linker places has no value
//! until the image is laid out, so a boot stub writes that one branch as assembly and says why;
//! everything whose address the table knows is built here.
//!
//! Capacity is named rather than allocated: a kernel has no allocator, and the number a body is
//! built with is the size of the image it becomes.

use crate::{AluImm, Instr, Offset, Simm, UImm, Upper, Word, Xreg};

/// A stretch of code, and the address its first word runs at.
///
/// The origin is what makes a body able to talk about itself: [`here`](Body::here) is the address
/// the next word lands on, so a body built for a region starts at that region's base and one built
/// for a reset vector starts at zero. Words past [`len`](Body::len) are not part of the body;
/// [`finish`](Body::finish) refuses to hand back a body that is not exactly its capacity, so
/// adding an instruction without adding room is a build error rather than a stray zero.
#[derive(Clone, Copy, Debug)]
pub struct Body<const N: usize> {
    origin: u32,
    words: [Word; N],
    len: usize,
}

impl<const N: usize> Body<N> {
    /// An empty body whose first word will run at `origin`.
    pub const fn at(origin: u32) -> Body<N> {
        Body {
            origin,
            words: [0; N],
            len: 0,
        }
    }

    pub const fn origin(&self) -> u32 {
        self.origin
    }

    /// The address the next word written lands on.
    pub const fn here(&self) -> u32 {
        self.origin.wrapping_add(self.len as u32 * 4)
    }

    pub const fn len(&self) -> usize {
        self.len
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// One word, by index — how a stub spelled in `asm!` names its own instructions.
    pub const fn word(&self, index: usize) -> Word {
        self.words[index]
    }

    /// The body as a program, which must be exactly its capacity.
    pub const fn finish(self) -> [Word; N] {
        assert!(
            self.len == self.words.len(),
            "the body is not its capacity: the program and the room made for it disagree"
        );
        self.words
    }

    pub const fn push(mut self, instr: Instr) -> Body<N> {
        assert!(self.len < N, "the body is full: give it the room the program needs");
        self.words[self.len] = instr.encode();
        self.len += 1;
        self
    }

    /// `addi rd, rs, imm`.
    pub const fn addi(self, rd: Xreg, rs: Xreg, imm: i32) -> Body<N> {
        self.push(Instr::AluImm {
            k: AluImm::Add,
            rd,
            rs1: rs,
            imm: Simm(imm),
        })
    }

    /// `mv rd, rs`, which is an `addi` of zero: the canonical spelling of a move.
    pub const fn mv(self, rd: Xreg, rs: Xreg) -> Body<N> {
        self.addi(rd, rs, 0)
    }

    /// `lui rd, value`: the top twenty bits of an address.
    ///
    /// `value` must be page-aligned, because `lui` has no low bits to give — which is why a region
    /// base can be one word and `li` of anything else is two.
    pub const fn lui(self, rd: Xreg, value: u32) -> Body<N> {
        assert!(
            value & 0xfff == 0,
            "`lui` writes the high twenty bits: use `li` for an address that is not a page"
        );
        self.push(Instr::Upper {
            k: Upper::Lui,
            rd,
            imm: UImm(value),
        })
    }

    /// `li rd, value` in as few words as fit: one `addi` when twelve bits hold it, else
    /// `lui`+`addi`.
    pub const fn li(self, rd: Xreg, value: u32) -> Body<N> {
        let signed = value as i32;
        if signed >= -2048 && signed <= 2047 {
            self.addi(rd, Xreg::ZERO, signed)
        } else {
            self.li32(rd, value)
        }
    }

    /// The same, always two words — for a stub spliced into an image, whose shape must not depend
    /// on the value it happens to carry.
    pub const fn li32(self, rd: Xreg, value: u32) -> Body<N> {
        let (high, low) = split(value);
        self.lui(rd, high).addi(rd, rd, low)
    }

    /// `j offset`: a `jal` that keeps no way back.
    pub const fn j(self, offset: i32) -> Body<N> {
        self.push(Instr::Jump {
            rd: Xreg::ZERO,
            target: Offset(offset),
        })
    }

    /// A jump to itself: where a program waits when there is nothing left to do.
    pub const fn spin(self) -> Body<N> {
        self.j(0)
    }

    /// `ret`: back through `ra`, which is a function's last instruction.
    pub const fn ret(self) -> Body<N> {
        self.push(Instr::Jalr {
            rd: Xreg::ZERO,
            base: Xreg::RA,
            offset: Simm(0),
        })
    }

    /// `ecall`: the program asking the kernel for something.
    pub const fn ecall(self) -> Body<N> {
        self.push(Instr::Ecall)
    }

    /// Pad until the next word is `align`-aligned, which is how a table of entries or a vector
    /// lands on the addresses the machine looks for.
    ///
    /// The padding is zero, and a zero word is an illegal instruction: padding is a place a program
    /// is never meant to reach, and trapping is a better way to find that out than falling through.
    pub const fn align(mut self, align: u32) -> Body<N> {
        assert!(align.is_power_of_two(), "an alignment is a power of two");
        while self.here() % align != 0 {
            assert!(self.len < N, "the body is full: give it the room the program needs");
            self.words[self.len] = 0;
            self.len += 1;
        }
        self
    }
}

/// `li`'s split: the top twenty bits for `lui`, and the signed low twelve the `addi` corrects by.
///
/// The correction is the trap. A low half of `0x800` is −2048, not +2048, so the high half is the
/// value *rounded up* a page before it is masked, and the add puts the page back. Get it wrong and
/// `li rd, 0x800` loads `0x1000 + 0x800`.
pub const fn split(value: u32) -> (u32, i32) {
    let high = value.wrapping_add(0x800) & 0xffff_f000;
    (high, value.wrapping_sub(high) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode;

    /// Every split adds back up, including the two edges sign extension hides: `0x800`, whose low
    /// half is −2048, and the values that round into the next page.
    #[test]
    fn a_constant_is_two_halves_that_add_back_up() {
        for value in [
            0,
            1,
            0x7ff,
            0x800,
            0xfff,
            0x1000,
            0x4000,
            0x7fff_f800,
            0x8000_0000,
            0xffff_f800,
            0xffff_ffff,
        ] {
            let (high, low) = split(value);
            assert_eq!(high.wrapping_add(low as u32), value, "{value:#x}");
            assert!(
                (-2048..=2047).contains(&low),
                "{value:#x} has a low half {low} that does not fit twelve bits"
            );
            assert_eq!(high & 0xfff, 0, "{value:#x} high half is not a page");
        }
    }

    /// … and the pair decodes back to the two instructions the split says it is.
    #[test]
    fn a_li32_pair_decodes_to_a_lui_and_its_correction() {
        let body = Body::<2>::at(0).li32(Xreg::SP, 0xffff_f800);
        assert_eq!(
            decode(body.word(0)),
            Ok(Instr::Upper {
                k: Upper::Lui,
                rd: Xreg::SP,
                imm: UImm(0),
            })
        );
        assert_eq!(
            decode(body.word(1)),
            Ok(Instr::AluImm {
                k: AluImm::Add,
                rd: Xreg::SP,
                rs1: Xreg::SP,
                imm: Simm(-2048),
            })
        );
    }

    /// `li` takes the short form exactly when twelve bits hold the value, sign included.
    #[test]
    fn li_is_one_word_when_it_fits() {
        assert_eq!(Body::<2>::at(0).li(Xreg::RA, 0).len(), 1);
        assert_eq!(Body::<2>::at(0).li(Xreg::RA, 0x7ff).len(), 1);
        assert_eq!(
            Body::<2>::at(0).li(Xreg::RA, 0xffff_f800).len(),
            1,
            "−2048 is twelve bits"
        );
        assert_eq!(Body::<2>::at(0).li(Xreg::RA, 0x800).len(), 2);
        assert_eq!(Body::<2>::at(0).li(Xreg::RA, 0x4000).len(), 2);
    }

    /// A body knows where its next word lands, which is the whole reason it carries an origin.
    #[test]
    fn a_body_addresses_its_own_words() {
        let body = Body::<3>::at(0x1000).li32(Xreg::SP, 0x4000).spin();
        assert_eq!(body.origin(), 0x1000);
        assert_eq!(body.len(), 3);
        assert_eq!(body.here(), 0x100c);
    }

    /// The pseudo-instructions are the instructions the ISA already has — decode each and compare
    /// with the term its mnemonic stands for, so nothing here is a second spelling of the ISA.
    #[test]
    fn the_pseudos_are_the_instructions_they_stand_for() {
        assert_eq!(
            decode(Body::<1>::at(0).spin().word(0)),
            Ok(Instr::Jump {
                rd: Xreg::ZERO,
                target: Offset(0),
            })
        );
        assert_eq!(
            decode(Body::<1>::at(0).ret().word(0)),
            Ok(Instr::Jalr {
                rd: Xreg::ZERO,
                base: Xreg::RA,
                offset: Simm(0),
            })
        );
        assert_eq!(
            decode(Body::<1>::at(0).mv(Xreg::RA, Xreg::ZERO).word(0)),
            Ok(Instr::AluImm {
                k: AluImm::Add,
                rd: Xreg::RA,
                rs1: Xreg::ZERO,
                imm: Simm(0),
            })
        );
        assert_eq!(decode(Body::<1>::at(0).ecall().word(0)), Ok(Instr::Ecall));
    }

    /// Padding is what puts the next thing at an address the machine looks for.
    #[test]
    fn align_pads_and_says_where_it_landed() {
        let body = Body::<4>::at(0x1000).li32(Xreg::RA, 0x4000).align(16);
        assert_eq!(body.here(), 0x1010);
        assert_eq!(body.len(), 4);
        assert_eq!(body.word(2), 0, "padding is a word nothing is meant to execute");
    }

    /// A finished body is exactly the room it asked for — no trailing zeros to run into.
    #[test]
    fn a_finished_body_is_its_capacity() {
        let body = Body::<1>::at(0).spin().finish();
        assert_eq!(body.len(), 1);
    }
}
