//! A field of a register: an offset, a width, and the arithmetic that turns one into the other.
//!
//! The repository already had this idea once, in the protection bits: `isa::pmp::Access` names
//! read, write and execute, and `permission_bit` answers **where** each one lives. That is a field
//! — an offset and a width — written as a `const fn` over a marker type, and it is why no code
//! masks a protection permission by hand.
//!
//! Device registers were the other half of the same problem, and they were masked by hand:
//! `1 << 31` for a fifo flag, `1 << 0` for an enable, `1 << 3` for an interrupt. This is that
//! vocabulary, once, so a field has a name, a position and a width in one place — and so a write
//! that sets a field preserves its neighbours by construction rather than by remembering to.
//!
//! What it deliberately is *not*: a bitfield DSL. There is no macro, no group type and no
//! generated accessor. A `Field` is a value, because that is the smallest thing that removes the
//! masking, and the device tables this repository builds are small enough to read.

/// A contiguous run of bits in a 32-bit register.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Field {
    offset: u8,
    width: u8,
}

impl Field {
    /// Bits `offset..offset + width`. Panics at compile time for a run that does not fit a word,
    /// because a field that runs past its register is a datasheet reading error, not a runtime one.
    pub const fn new(offset: u8, width: u8) -> Field {
        assert!(width >= 1, "a field is at least one bit wide");
        assert!(
            (offset as u32) + (width as u32) <= 32,
            "a field must fit in the 32-bit register it lives in"
        );
        Field { offset, width }
    }

    /// A one-bit field, which is most of them.
    pub const fn bit(offset: u8) -> Field {
        Field::new(offset, 1)
    }

    /// Where it starts.
    pub const fn offset(self) -> u8 {
        self.offset
    }

    /// How many bits it is.
    pub const fn width(self) -> u8 {
        self.width
    }

    /// The bits, shifted into place — what a hand-written `1 << n` was for.
    pub const fn mask(self) -> u32 {
        // A 32-bit-wide field shifted by 32 is not expressible, so the full-width case is its own
        // answer: all ones.
        if self.width == 32 {
            u32::MAX
        } else {
            ((1u32 << self.width) - 1) << self.offset
        }
    }

    /// The field's value, unshifted.
    pub const fn read(self, word: u32) -> u32 {
        (word & self.mask()) >> self.offset
    }

    /// `word` with the field's bits replaced. Everything outside the mask is untouched, which is
    /// the property a hand-written read-modify-write gets wrong when the mask is typed from memory.
    pub const fn write(self, word: u32, value: u32) -> u32 {
        let mask = self.mask();
        (word & !mask) | ((value << self.offset) & mask)
    }

    /// Is the field's low bit set? The commonest question about a one-bit field.
    pub const fn is_set(self, word: u32) -> bool {
        word & self.mask() != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every position, every width, and the two constants that were typed by hand before.
    #[test]
    fn the_mask_is_the_shift() {
        assert_eq!(Field::bit(31).mask(), 1 << 31);
        assert_eq!(Field::bit(0).mask(), 1 << 0);
        assert_eq!(Field::new(0, 8).mask(), 0xff);
        assert_eq!(Field::new(4, 2).mask(), 0b11 << 4);
        assert_eq!(Field::new(0, 32).mask(), u32::MAX);
        assert_eq!(Field::new(30, 2).mask(), 0b11 << 30);
    }

    /// A write touches its own bits and nothing else — for every field of a word, at every value.
    #[test]
    fn a_write_preserves_the_neighbours() {
        let word = 0xffff_ffffu32;
        assert_eq!(Field::bit(31).write(word, 0), 0x7fff_ffff);
        assert_eq!(Field::new(4, 4).write(word, 0), 0xffff_ff0f);
        assert_eq!(Field::new(0, 32).write(word, 0), 0);

        // And a value wider than the field is truncated by the mask rather than bleeding out.
        assert_eq!(Field::new(4, 2).write(0, 0xff), 0b11 << 4);
    }

    /// Read is the inverse of write, and `is_set` agrees with it.
    #[test]
    fn reading_is_the_inverse_of_writing() {
        for offset in 0..32u8 {
            for width in 1..=(32 - offset) {
                let field = Field::new(offset, width);
                let value = if width == 32 { u32::MAX } else { (1u32 << width) - 1 };
                let word = field.write(0, value);
                assert_eq!(field.read(word), value, "field {offset}:{width}");
                assert_eq!(field.mask(), word);
            }
        }
        assert!(Field::bit(3).is_set(1 << 3));
        assert!(!Field::bit(3).is_set(1 << 4));
    }
}
