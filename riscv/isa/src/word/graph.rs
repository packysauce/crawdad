//! The same arithmetic, as a graph of gates.
//!
//! `Sym` is the second interpretation of [`crate::word::Word`]: each operator appends a node to an
//! [`Arena`] instead of computing. `riscv/soc` prints the graph as Spade, so the ALU is one
//! function in both readings.

use alloc::vec::Vec;
use core::cell::RefCell;
use core::ops::{Add, BitAnd, BitOr, BitXor, Not, Shl, Shr, Sub};

use super::Word;
use crate::Shape;

/// A node in the graph. Nothing here is evaluated; [`eval`] is what gives it a meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Node {
    Lit(u64),
    /// A named input. The printer writes these as plain identifiers.
    Var(&'static str),
    Bin(Bin, Id, Id),
    Not(Id),
    Ltu(Id, Id),
    Mux(Id, Id, Id),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bin {
    Add,
    Sub,
    Xor,
    Or,
    And,
    Shl,
    Shr,
}

/// A handle to a node. `Copy` on purpose: a body that reads an operand twice must not move it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id(u32);

impl Id {
    /// The node's position, for a printer that wants a stable name.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Nodes, in the order they were made — which is always operands before the node that uses them,
/// so a printer can emit them in order and never needs a topological sort.
#[derive(Default, Debug)]
pub struct Arena {
    nodes: RefCell<Vec<Node>>,
}

impl Arena {
    fn push(&self, node: Node) -> Id {
        let mut nodes = self.nodes.borrow_mut();
        let id = Id(nodes.len() as u32);
        nodes.push(node);
        id
    }

    /// An input, named as it will appear in the printed file.
    pub fn var(&self, name: &'static str) -> Id {
        self.push(Node::Var(name))
    }

    pub fn node(&self, id: Id) -> Node {
        self.nodes.borrow()[id.index()]
    }

    pub fn len(&self) -> usize {
        self.nodes.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A word that is a node in an [`Arena`].
///
/// Carries the arena so an operator needs no other argument, and the machine's *shape* so the
/// width is a type rather than a number carried in every value. `S` is zero-sized, so a `Sym` is a
/// pointer and a handle; the width folds into the literals it emits.
pub struct Sym<'a, S: Shape> {
    arena: &'a Arena,
    id: Id,
    _shape: core::marker::PhantomData<S>,
}

// Hand-written rather than derived: the derive would demand `S: Copy`, and the shape is a
// zero-sized marker that needs to be nothing at all.
impl<S: Shape> Clone for Sym<'_, S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S: Shape> Copy for Sym<'_, S> {}

impl<'a, S: Shape> Sym<'a, S> {
    pub fn new(arena: &'a Arena, id: Id) -> Self {
        Sym {
            arena,
            id,
            _shape: core::marker::PhantomData,
        }
    }

    pub fn id(self) -> Id {
        self.id
    }

    fn bin(self, op: Bin, o: Self) -> Self {
        Sym {
            arena: self.arena,
            id: self.arena.push(Node::Bin(op, self.id, o.id)),
            _shape: core::marker::PhantomData,
        }
    }
}

impl<S: Shape> Add for Sym<'_, S> {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        self.bin(Bin::Add, o)
    }
}

impl<S: Shape> Sub for Sym<'_, S> {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        self.bin(Bin::Sub, o)
    }
}

impl<S: Shape> BitAnd for Sym<'_, S> {
    type Output = Self;
    fn bitand(self, o: Self) -> Self {
        self.bin(Bin::And, o)
    }
}

impl<S: Shape> BitOr for Sym<'_, S> {
    type Output = Self;
    fn bitor(self, o: Self) -> Self {
        self.bin(Bin::Or, o)
    }
}

impl<S: Shape> BitXor for Sym<'_, S> {
    type Output = Self;
    fn bitxor(self, o: Self) -> Self {
        self.bin(Bin::Xor, o)
    }
}

impl<S: Shape> Shl for Sym<'_, S> {
    type Output = Self;
    fn shl(self, o: Self) -> Self {
        self.bin(Bin::Shl, o)
    }
}

impl<S: Shape> Shr for Sym<'_, S> {
    type Output = Self;
    fn shr(self, o: Self) -> Self {
        self.bin(Bin::Shr, o)
    }
}

impl<S: Shape> Not for Sym<'_, S> {
    type Output = Self;
    fn not(self) -> Self {
        Sym {
            arena: self.arena,
            id: self.arena.push(Node::Not(self.id)),
            _shape: core::marker::PhantomData,
        }
    }
}

impl<S: Shape> Word for Sym<'_, S> {
    const BITS: u32 = S::WORD;

    fn lit(self, v: u64) -> Self {
        Sym {
            arena: self.arena,
            id: self.arena.push(Node::Lit(v & super::width_mask(S::WORD))),
            _shape: core::marker::PhantomData,
        }
    }

    fn ltu(self, other: Self) -> Self {
        Sym {
            arena: self.arena,
            id: self.arena.push(Node::Ltu(self.id, other.id)),
            _shape: core::marker::PhantomData,
        }
    }

    fn mux(self, a: Self, b: Self) -> Self {
        Sym {
            arena: self.arena,
            id: self.arena.push(Node::Mux(self.id, a.id, b.id)),
            _shape: core::marker::PhantomData,
        }
    }
}

/// The graph's meaning: evaluate `root`, with `var` supplying each named input.
///
/// This is what makes the rendered hardware worth trusting as *the same function*. The tree is
/// not believed because the same code built it; it is checked by running it.
pub fn eval(arena: &Arena, root: Id, bits: u32, var: &dyn Fn(&str) -> u64) -> u64 {
    let mask = super::width_mask(bits);
    let at = |id: Id| eval(arena, id, bits, var);
    match arena.node(root) {
        Node::Var(name) => var(name) & mask,
        Node::Lit(v) => v & mask,
        Node::Bin(op, x, y) => {
            let (x, y) = (at(x), at(y));
            match op {
                Bin::Add => x.wrapping_add(y) & mask,
                Bin::Sub => x.wrapping_sub(y) & mask,
                Bin::Xor => x ^ y,
                Bin::Or => x | y,
                Bin::And => x & y,
                Bin::Shl => {
                    assert!(y < bits as u64, "shift by {y} leaves the word");
                    (x << y) & mask
                }
                Bin::Shr => {
                    assert!(y < bits as u64, "shift by {y} leaves the word");
                    x >> y
                }
            }
        }
        Node::Not(x) => !at(x) & mask,
        Node::Ltu(x, y) => (at(x) < at(y)) as u64,
        Node::Mux(c, x, y) => {
            if at(c) != 0 {
                at(x)
            } else {
                at(y)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::word::Val;

    /// The two instantiations agree on a body, which is the whole claim. If they can disagree,
    /// the rendered hardware is a second opinion again.
    #[test]
    fn a_body_means_the_same_in_both_readings() {
        let cases = [(0u32, 0u32), (7, 33), (0x8000_0000, 1), (0xffff_ffff, 0xffff_ffff)];
        for (x, y) in cases {
            let arena = Arena::default();
            let a = Sym::<crate::Widths<32>>::new(&arena, arena.var("a"));
            let b = Sym::<crate::Widths<32>>::new(&arena, arena.var("b"));
            let tree = (a ^ b) + (a.ltu(b)) + (a.slt(b)) + a.top_bit().mux(a, b);
            let got = eval(&arena, tree.id(), 32, &|name| if name == "a" { x as u64 } else { y as u64 });

            let (va, vb) = (Val::<32>::new(x as u64), Val::<32>::new(y as u64));
            let want = (va ^ vb) + va.ltu(vb) + va.slt(vb) + va.top_bit().mux(va, vb);
            assert_eq!(got, want.get(), "a={x:08x} b={y:08x}");
        }
    }

    /// A width is a number, so the same body runs at sixty-four bits — including the word form,
    /// whose whole meaning is a thirty-two-bit answer sign-extended back.
    #[test]
    fn the_body_runs_at_more_than_one_width() {
        let wide = Val::<64>::new(0xffff_ffff);
        assert_eq!(wide.widen().get(), 0xffff_ffff_ffff_ffff, "sign-extended");
        assert_eq!(wide.half().get(), 0xffff_ffff, "low half");
        assert_eq!(Val::<64>::new(0x1_0000_0001).half().get(), 1, "high bits dropped");
    }

    /// The builder works where a builder is worth having: in a `const`. If `new` or `get` stopped
    /// being `const fn` this would not compile, which is the whole claim.
    #[test]
    fn the_builder_is_const() {
        const NARROW: u64 = Val::<32>::new(u64::MAX).get();
        const WIDE: u64 = Val::<64>::new(u64::MAX).get();
        assert_eq!(NARROW, 0xffff_ffff, "masked to the width at compile time");
        assert_eq!(WIDE, u64::MAX, "sixty-four bits are all the bits");
    }

    /// The shifts are strict, and they say so, so a body that forgets to mask the amount fails
    /// loudly instead of shifting by whatever the host does.
    #[test]
    #[should_panic(expected = "leaves a 32-bit word")]
    fn a_shift_past_the_word_is_a_bug_not_a_fact() {
        let _ = Val::<32>::new(1) << Val::<32>::new(32);
    }
}
