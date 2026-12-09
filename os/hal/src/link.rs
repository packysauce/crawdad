//! A link between two things: one producer, one consumer, a bounded ring.
//!
//! This is the machine's IPC primitive, and it is deliberately *not* a syscall — there is one
//! address space, so a message is a copy into a ring both ends can already read, and the two ends
//! are pinned to one each by the type:
//!
//! ```text
//!   producer --send--> [ slot | slot | slot ] --recv--> consumer
//! ```
//!
//! One producer and one consumer is what makes it lock-free: the producer owns `tail`, the consumer
//! owns `head`, and the only shared thing is the other index, which is read with `Acquire`. Two
//! producers would need a lock; the graph checker in [`crate::graph`] is what refuses to let one
//! exist.
//!
//! `Link` is neither `Clone` nor `Copy` — that is the capability. A task that has one may send; a
//! task that does not, cannot.
//!
//! # Why the capacity is a const
//!
//! There is no allocator, so a queue that grows is a queue that cannot exist. That constraint is a
//! feature: a bounded ring is a *checkable* ring, and its fullest moment is a number a debugger can
//! read — see `Link::len`.

use core::cell::UnsafeCell;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicU32, Ordering};

/// Something that can be sent down a link.
///
/// `Copy` and small on purpose: the message is written into a slot, not referenced. A pointer in a
/// message would be a pointer into the sender's state, which the graph did not grant.
pub trait Msg: Copy {}

/// A single-producer, single-consumer ring of `N` messages.
pub struct Link<T: Msg, const N: usize> {
    slots: UnsafeCell<[MaybeUninit<T>; N]>,
    /// The consumer's index: how many have been taken.
    head: AtomicU32,
    /// The producer's index: how many have been given.
    tail: AtomicU32,
}

// SAFETY: there is exactly one producer (it owns `tail`) and exactly one consumer (it owns `head`),
// which is the invariant that makes the ring lock-free. `Link` is `!Clone` and nothing in this
// crate mints a second reference to the same ring, so the type system keeps that promise; the
// graph checker keeps it across the whole system.
unsafe impl<T: Msg, const N: usize> Sync for Link<T, N> {}

impl<T: Msg, const N: usize> Link<T, N> {
    /// A new link. `const`, so one can be a `static` or a row in a table.
    pub const fn new() -> Link<T, N> {
        assert!(N > 0, "a link with no slots can never carry anything");
        Link {
            slots: UnsafeCell::new([MaybeUninit::uninit(); N]),
            head: AtomicU32::new(0),
            tail: AtomicU32::new(0),
        }
    }

    /// How many messages it can hold. In the type, and readable.
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Give the consumer a message, or hand it back if the ring is full.
    ///
    /// Non-blocking: a full ring is a fact the caller has to decide about, and a producer that
    /// spun here would be a producer that cannot service its own interrupt.
    pub fn send(&self, message: T) -> Result<(), T> {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail.wrapping_sub(head) >= N as u32 {
            return Err(message);
        }
        // SAFETY: the slot is free — `tail - head < N` means the consumer has moved past it — and
        // only this producer writes `tail`, so no other writer can reach this slot.
        unsafe {
            (*self.slots.get())[(tail % N as u32) as usize].write(message);
        }
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        Ok(())
    }

    /// Take the next message, if there is one.
    pub fn recv(&self) -> Option<T> {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head == tail {
            return None;
        }
        // SAFETY: `head != tail` means the producer has filled this slot and published `tail` with
        // `Release`; the `Acquire` above is what makes the write visible. Only this consumer reads
        // `head`, so the slot cannot be read twice.
        let message = unsafe { (*self.slots.get())[(head % N as u32) as usize].assume_init_read() };
        self.head.store(head.wrapping_add(1), Ordering::Release);
        Some(message)
    }

    /// How many messages are waiting.
    pub fn len(&self) -> usize {
        self.tail
            .load(Ordering::Acquire)
            .wrapping_sub(self.head.load(Ordering::Acquire)) as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn is_full(&self) -> bool {
        self.len() >= N
    }
}

impl<T: Msg, const N: usize> Default for Link<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Word(u32);
    impl Msg for Word {}

    /// In order, out in order, and empty both before and after.
    #[test]
    fn a_link_carries_messages_in_order() {
        let link: Link<Word, 4> = Link::new();
        assert!(link.is_empty());
        assert_eq!(link.recv(), None);

        link.send(Word(1)).expect("room");
        link.send(Word(2)).expect("room");
        assert_eq!(link.len(), 2);
        assert_eq!(link.recv(), Some(Word(1)));
        assert_eq!(link.recv(), Some(Word(2)));
        assert_eq!(link.recv(), None);
        assert!(link.is_empty());
    }

    /// A full ring hands the message *back* rather than dropping it: the caller decides.
    #[test]
    fn a_full_link_returns_what_it_could_not_take() {
        let link: Link<Word, 2> = Link::new();
        link.send(Word(1)).expect("room");
        link.send(Word(2)).expect("room");
        assert!(link.is_full());
        assert_eq!(link.send(Word(3)), Err(Word(3)), "handed back, not lost");
        assert_eq!(link.len(), 2);

        link.recv().expect("a message");
        link.send(Word(3)).expect("room again");
    }

    /// The indices wrap, so a long run through a tiny ring is the case that catches a bad modulus.
    #[test]
    fn the_ring_wraps_without_losing_anything() {
        let link: Link<Word, 3> = Link::new();
        let mut next_out = 0;
        for next_in in 0..100u32 {
            if link.send(Word(next_in)).is_err() {
                assert_eq!(link.recv(), Some(Word(next_out)));
                next_out += 1;
                link.send(Word(next_in)).expect("room after a recv");
            }
        }
        while let Some(word) = link.recv() {
            assert_eq!(word, Word(next_out));
            next_out += 1;
        }
        assert_eq!(next_out, 100, "every message came out exactly once");
    }
}
