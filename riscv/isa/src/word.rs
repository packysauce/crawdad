//! A word algebra: one algorithm, many widths and many interpretations.
//!
//! [`Word`] is what an algorithm is allowed to know about a word — the ordinary arithmetic
//! operators, plus a literal, an unsigned compare, a select, and the two operations that say what
//! a *word form* means at any width. Two types implement it:
//!
//! - [`Val`], a word of `BITS` bits, which is the arithmetic the simulator executes at that width;
//! - [`Sym`], a `Copy` handle into an [`Arena`], where every operator appends a node.
//!
//! So a function written over `W: Word` is both the reference implementation at every width and,
//! evaluated symbolically, a graph of gates that `riscv/soc` prints as Spade. The ALU is therefore
//! not *checked against* the hardware — it *is* the hardware, in both readings.
//!
//! The width is the trait, not a macro parameter. `soc::spec` already describes a machine's word
//! as a const-generic marker (`Word<const BITS>`), and this is the same idea one layer down: a
//! width is a number, so `Val<32>` and `Val<64>` are two instantiations of one body rather than
//! two copies of it. What a macro cannot do is the other axis — it expands to concrete code, and a
//! symbolic reading needs one function generic over a type. Two axes, so a trait rather than a
//! macro, and the price is that such a function cannot be a `const fn` (a trait method may not be
//! called from a const context on stable).
//!
//! The discipline the trait imposes is the whole of it: **static** control flow is fine (a
//! `match` on a tag disappears at compile time), but **data-dependent** control flow is not,
//! because a symbolic word has no value to branch on. Where an algorithm would write `if`, it
//! writes [`Word::mux`] — and that is exactly the difference between code that describes a
//! computation and code that describes a circuit.

use core::ops::{Add, BitAnd, BitOr, BitXor, Not, Shl, Shr, Sub};

use crate::MulDiv;

/// The graph half is a build tool, not a kernel type: it needs `alloc` for its arena, so it is
/// behind `std` exactly as `rom.rs`'s text path is. A kernel that links this crate for its
/// types does not link an allocator with it.
#[cfg(feature = "std")]
mod graph;

#[cfg(feature = "std")]
pub use graph::{eval, Arena, Bin, Id, Node, Sym};

/// The bits a word of `bits` bits has set. Written once: `all`, the storage's mask, a symbolic
/// literal and [`eval`] all mean this, and four copies of `(1 << bits) - 1` is four chances to
/// disagree about what a width is.
pub const fn width_mask(bits: u32) -> u64 {
    if bits >= 64 {
        u64::MAX
    } else {
        (1u64 << bits) - 1
    }
}

/// A word the algorithm can do arithmetic on, at some width.
/// The word algebra — and the list of what the hardware actually has.
///
/// There are two kinds of member here, and the difference is the whole design.
///
/// **Intrinsics.** The leaf operations an FPGA has as gates, and the only things an
/// implementation has to provide: `Add`, `Sub`, `BitAnd`, `BitOr`, `BitXor`, `Not`, `Shl`, `Shr`,
/// [`Word::lit`], [`Word::ltu`], [`Word::mux`], and the width itself. A shift is one of these.
/// It is not derived from anything and should not be: `shl` *is* the barrel shifter, and writing
/// it as repeated addition would describe different hardware. The set is deliberately small
/// enough to be enumerated, which is what makes the equivalence proof a proof and not a sample.
///
/// **Derived.** Everything with a default body is written from the intrinsics and has no
/// separate existence: `zero`, `one`, `all`, [`Word::sign`], [`Word::top_bit`], [`Word::half`],
/// [`Word::widen`], [`Word::sra`], [`Word::slt`]. `sra` is the interesting one — the hardware has
/// a signed shift, and this deliberately uses `mux` and a mask instead, so that no signedness
/// type has to exist. That is a *choice*, visible here rather than hidden in an opcode table.
///
/// This is what makes Rust the microcode: the composed operations in `isa::alu` are the machine's
/// instruction semantics written over these, and the Spade is that source rendered.
pub trait Word:
    Copy
    + Add<Output = Self>
    + Sub<Output = Self>
    + BitAnd<Output = Self>
    + BitOr<Output = Self>
    + BitXor<Output = Self>
    + Not<Output = Self>
    + Shl<Output = Self>
    + Shr<Output = Self>
{
    /// How many bits a word is.
    ///
    /// An associated const rather than a method: the width is a property of the *type*, so it
    /// folds at compile time and the literals it feeds are constants rather than data carried in
    /// every value.
    const BITS: u32;

    /// The literal `v`, truncated to the width. A symbolic word needs an arena to hold the node,
    /// and `self` is the only thing that has one — so a literal is written `a.lit(1)`.
    fn lit(self, v: u64) -> Self;

    fn zero(self) -> Self {
        self.lit(0)
    }

    fn one(self) -> Self {
        self.lit(1)
    }

    /// Every bit set, at this width.
    fn all(self) -> Self {
        self.lit(width_mask(Self::BITS))
    }

    /// 1 if `self` is below `other` as a bit pattern, else 0.
    fn ltu(self, other: Self) -> Self;

    /// `a` if `self` is nonzero, else `b`. The one way to make a choice.
    fn mux(self, a: Self, b: Self) -> Self;

    /// The low thirty-two bits, zero-extended: the operand of a word form.
    ///
    /// Defined here, from the operators, rather than left to each implementation: a default of
    /// `self` would be right at thirty-two bits and silently wrong at sixty-four, and the
    /// symbolic reading would never say so. At thirty-two bits `lit(0xffff_ffff)` is every bit,
    /// so this is the identity — which is why one body serves both widths.
    fn half(self) -> Self {
        self & self.lit(0xffff_ffff)
    }

    /// A thirty-two-bit answer, sign-extended back to the word. Also the identity at thirty-two
    /// bits, because there is nothing above bit thirty-one to fill.
    fn widen(self) -> Self {
        let low = self.half();
        let sign = (self >> self.lit(31)) & self.one();
        sign.mux(low | !self.lit(0xffff_ffff), low)
    }

    /// The bit that makes a word negative.
    fn sign(self) -> Self {
        self.lit(1u64 << (Self::BITS - 1))
    }

    /// The sign bit, as 0 or 1.
    fn top_bit(self) -> Self {
        (self >> self.lit(Self::BITS as u64 - 1)) & self.one()
    }

    /// Arithmetic shift right: copy the sign down. `!(all >> n)` is the mask of the top `n` bits,
    /// so the fill needs no shift by the width anywhere.
    fn sra(self, n: Self) -> Self {
        let down = self >> n;
        self.top_bit().mux(down | !(self.all() >> n), down)
    }

    /// Signed less-than. Flipping the sign bit makes the unsigned compare agree with the signed
    /// one, which is the cheapest correct form and needs no signed type anywhere.
    fn slt(self, other: Self) -> Self {
        (self ^ self.sign()).ltu(other ^ self.sign())
    }
}

// ---------------------------------------------------------------------------------------------
// Val: the simulator's arithmetic at a width.
// ---------------------------------------------------------------------------------------------

/// A word of `BITS` bits, stored wide and masked at every operation.
///
/// One type rather than two so `Val<32>` and `Val<64>` are the same body: a `u32`-backed and a
/// `u64`-backed version would be two implementations of one idea, which is what the width axis
/// exists to stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Val<const BITS: u32>(pub u64);

impl<const BITS: u32> Val<BITS> {
    /// An immediate-shaped constructor, usable in a `const` context: `Val::<32>::new(0x1f)`.
    pub const fn new(v: u64) -> Self {
        Val(v & Self::mask())
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    const fn mask() -> u64 {
        width_mask(BITS)
    }

    /// The bit pattern, read as a signed number of this width.
    pub const fn signed(self) -> i64 {
        if BITS >= 64 {
            self.0 as i64
        } else {
            (self.0 as u32 as i32) as i64
        }
    }

    /// A signed answer, truncated to this width.
    pub const fn from_signed(self, v: i64) -> Self {
        Val(v as u64 & Self::mask())
    }

    /// The M extension, at this width.
    ///
    /// Inherent to [`Val`] rather than a [`Word`] method, and that is the point: a graph has no
    /// divide and no wide-multiply node, so `Sym` must not be able to claim it can compute one.
    /// The boundary between what can be rendered and what only the simulator can do is drawn by
    /// which type the method sits on.
    pub fn mul(k: MulDiv, a: Self, b: Self) -> Self {
        let (ua, ub) = (a.0, b.0);
        let (sa, sb) = (a.signed(), b.signed());
        // The most negative number at this width, and the low half read as thirty-two-bit
        // operands for the word forms.
        let min = if BITS >= 64 {
            i64::MIN
        } else {
            -(1i64 << (BITS - 1))
        };
        let (wa, wb) = (ua as u32, ub as u32);
        let widen = |v: u64| <Self as Word>::widen(Val(v));
        match k {
            MulDiv::Mul => Val(ua.wrapping_mul(ub) & Self::mask()),
            MulDiv::Mulh => a.from_signed(((sa as i128 * sb as i128) >> BITS) as i64),
            MulDiv::Mulhsu => a.from_signed(((sa as i128 * ub as i128) >> BITS) as i64),
            MulDiv::Mulhu => Val((((ua as u128 * ub as u128) >> BITS) as u64) & Self::mask()),
            // Division is total: dividing by zero has a defined answer and signed overflow does
            // not trap. Those two rules written once is how a simulator gets them right.
            MulDiv::Div => a.from_signed(match (sa, sb) {
                (_, 0) => -1,
                (x, -1) if x == min => min,
                (x, y) => x / y,
            }),
            MulDiv::Divu => Val(if ub == 0 { Self::mask() } else { ua.checked_div(ub).unwrap_or(Self::mask()) }),
            MulDiv::Rem => a.from_signed(match (sa, sb) {
                (x, 0) => x,
                (x, -1) if x == min => 0,
                (x, y) => x % y,
            }),
            MulDiv::Remu => Val(if ub == 0 { ua } else { ua % ub }),
            // The word forms: thirty-two bits of arithmetic, sign-extended back.
            MulDiv::Mulw => widen(ua.wrapping_mul(ub) & 0xffff_ffff),
            MulDiv::Divw => {
                let (x, y) = (wa as i32 as i64, wb as i32 as i64);
                let q = match (x, y) {
                    (_, 0) => -1,
                    (x, -1) if x == i32::MIN as i64 => i32::MIN as i64,
                    (x, y) => x / y,
                };
                widen(q as u32 as u64)
            }
            MulDiv::Divuw => widen(wa.checked_div(wb).unwrap_or(u32::MAX) as u64),
            MulDiv::Remw => {
                let (x, y) = (wa as i32 as i64, wb as i32 as i64);
                let r = match (x, y) {
                    (x, 0) => x,
                    (x, -1) if x == i32::MIN as i64 => 0,
                    (x, y) => x % y,
                };
                widen(r as u32 as u64)
            }
            MulDiv::Remuw => widen(if wb == 0 { wa } else { wa % wb } as u64),
        }
    }
}

macro_rules! masked_binop {
    ($trait:ident, $method:ident, $wrapping:ident, $op:tt) => {
        // The `&` is the width mask, not arithmetic on a borrowed operand: a narrower addition
        // wraps at its own width and the storage is wider than the width.
        #[allow(clippy::suspicious_arithmetic_impl)]
        impl<const BITS: u32> $trait for Val<BITS> {
            type Output = Self;
            fn $method(self, o: Self) -> Self {
                // Wrap, then mask: a width's addition wraps at that width, and the storage is
                // wider than the width so the wrap has to be explicit.
                Val((self.0.$wrapping(o.0)) & Self::mask())
            }
        }
    };
}

masked_binop!(Add, add, wrapping_add, +);
masked_binop!(Sub, sub, wrapping_sub, -);

// The bitwise operators cannot overflow, so they have nothing to wrap: the mask is the whole job.
macro_rules! bitwise_binop {
    ($trait:ident, $method:ident, $op:tt) => {
        // The `&` is the width mask, not arithmetic on a borrowed operand: a narrower addition
        // wraps at its own width and the storage is wider than the width.
        #[allow(clippy::suspicious_arithmetic_impl)]
        impl<const BITS: u32> $trait for Val<BITS> {
            type Output = Self;
            fn $method(self, o: Self) -> Self {
                Val((self.0 $op o.0) & Self::mask())
            }
        }
    };
}

bitwise_binop!(BitAnd, bitand, &);
bitwise_binop!(BitOr, bitor, |);
bitwise_binop!(BitXor, bitxor, ^);

impl<const BITS: u32> Not for Val<BITS> {
    type Output = Self;
    fn not(self) -> Self {
        Val(!self.0 & Self::mask())
    }
}

// The shifts are strict about the amount and truncating about the result. Masking the amount here
// would hide a missing `& (bits - 1)` in the algorithm, and the ISA's rule about the amount
// belongs where a reader can see it.
impl<const BITS: u32> Shl for Val<BITS> {
    type Output = Self;
    fn shl(self, o: Self) -> Self {
        assert!(o.0 < BITS as u64, "shift by {} leaves a {BITS}-bit word", o.0);
        Val((self.0 << o.0) & Self::mask())
    }
}

impl<const BITS: u32> Shr for Val<BITS> {
    type Output = Self;
    fn shr(self, o: Self) -> Self {
        assert!(o.0 < BITS as u64, "shift by {} leaves a {BITS}-bit word", o.0);
        Val((self.0 >> o.0) & Self::mask())
    }
}

impl<const BITS: u32> Word for Val<BITS> {
    const BITS: u32 = BITS;

    fn lit(self, v: u64) -> Self {
        Val(v & Self::mask())
    }

    fn ltu(self, other: Self) -> Self {
        Val((self.0 < other.0) as u64)
    }

    fn mux(self, a: Self, b: Self) -> Self {
        if self.0 != 0 {
            a
        } else {
            b
        }
    }

}

