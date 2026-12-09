//! One request outstanding, as a type: the bus is a `&mut`, and a `Lease` is the borrow.
//!
//! The core has always obeyed two rules that the hardware never stated: **one request at a
//! time**, and **`ready` is the reply to the request you just made**. Neither is in a signal, so
//! both were conventions held in `core.spade` — and both broke the moment the machine was
//! pipelined. The failure shapes are worth naming because each one has a borrow-checker name:
//!
//! | what went wrong | what it is |
//! | --- | --- |
//! | two fetches issued, one capture register | two live `&mut` |
//! | a fetch in flight across a branch redirect | a lease outliving its holder |
//! | `ready` from a device that answers in a different cycle | using a reply you did not ask for |
//!
//! So the model says what the hardware means. [`Port::request`] hands back a [`Lease`], and the
//! only thing that can consume one is [`poll`]. `Lease` is not `Clone`, not `Copy` and not
//! `Default`, so "two outstanding" is unrepresentable rather than discouraged — the same reason
//! [`crate::cap`] mints a capability instead of passing a string.
//!
//! # What this is *not*
//!
//! It does not drive the bus. `riscv/src/core.spade` still holds `out_valid`, and the RTL is
//! what runs. This is the model the RTL is checked against — the shape `views/core_phase.rs`
//! has with `typestate::RULES`, where the table is the claim and the rendered Spade is one
//! reading of it. Turning `out_valid` into a `Lease` is the change this type exists to make
//! legible, and it is a change to the core, not to the bus.

use isa::Word;

/// What a request is for. Two readers of one bus, and the reason a fetch and a data access
/// cannot both be in flight without a second port — they are two `&mut`s to the same bus.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Fetch,
    Data,
}

/// An address on the bus, in the width the machine declares.
pub type Addr = u32;

/// One outstanding request. Minted only by [`Port::request`] and consumed only by [`poll`] or
/// [`cancel`].
///
/// Deliberately not `Clone` and not constructible: duplicating it would be issuing a second
/// request while the first is unanswered, which is the bug this type exists to prevent.
///
/// ```compile_fail
/// use soc::lease::{Kind, Port};
/// let mut port = Port::new();
/// let lease = port.request(Kind::Fetch, 0x1000).unwrap();
/// let second = lease.clone(); // no Clone: two outstanding requests are unrepresentable
/// ```
///
/// ```compile_fail
/// use soc::lease::{Kind, Lease};
/// // the fields are private, so a lease cannot be invented without a port
/// let fake = Lease { kind: Kind::Data, addr: 0x4000 };
/// ```
///
/// [`poll`]: crate::lease::poll
/// [`cancel`]: crate::lease::cancel
#[derive(PartialEq, Eq, Debug)]
pub struct Lease {
    kind: Kind,
    addr: Addr,
}

impl Lease {
    /// What this request is for. Reading is not owning; the lease is still lost to `poll`.
    pub const fn kind(&self) -> Kind {
        self.kind
    }

    /// Where it went.
    pub const fn addr(&self) -> Addr {
        self.addr
    }
}

/// A reply, and which request it answers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Replied {
    pub kind: Kind,
    pub addr: Addr,
    pub data: Word,
}

/// One bus port. Not `Copy` either: a port is the exclusive access, and two copies of it are two
/// masters, which is the arrangement a second port has to be *designed* for rather than
/// accidental.
pub struct Port {
    busy: bool,
}

impl Default for Port {
    fn default() -> Self {
        Self::new()
    }
}

impl Port {
    pub const fn new() -> Self {
        Port { busy: false }
    }

    /// Is a request outstanding?
    pub const fn busy(&self) -> bool {
        self.busy
    }

    /// Issue a request, or refuse because the last one has not come back.
    ///
    /// `None` is the hardware's own answer as well: the core cannot issue while `out_valid` is
    /// set, and the reason is a borrow, not a policy.
    pub fn request(&mut self, kind: Kind, addr: Addr) -> Option<Lease> {
        if self.busy {
            return None;
        }
        self.busy = true;
        Some(Lease { kind, addr })
    }
}

/// Take the reply, if this cycle carries one.
///
/// `Err(lease)` hands the lease back, because a bus that has not answered has not ended the
/// borrow. That is the whole distinction the hardware makes: `ready` lower means *still mine*,
/// and the only way to stop owing is [`cancel`].
pub fn poll(port: &mut Port, lease: Lease, ready: bool, data: Word) -> Result<Replied, Lease> {
    if !ready {
        return Err(lease);
    }
    port.busy = false;
    Ok(Replied {
        kind: lease.kind,
        addr: lease.addr,
        data,
    })
}

/// Abandon a request without a reply — a redirect, or a fault. Gives the bus back.
pub fn cancel(port: &mut Port, lease: Lease) {
    let _ = lease;
    port.busy = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lease_is_needed_for_every_request() {
        let mut port = Port::new();
        let lease = port.request(Kind::Fetch, 0x1000).expect("the bus is free");
        assert_eq!(lease.kind(), Kind::Fetch);
        assert_eq!(lease.addr(), 0x1000);
        assert!(port.busy());
        // The second request is refused, which is the rule the core has to keep by hand.
        assert!(port.request(Kind::Data, 0x4000).is_none());
    }

    #[test]
    fn a_reply_answers_the_request_it_belongs_to() {
        let mut port = Port::new();
        let lease = port.request(Kind::Data, 0x4004).expect("the bus is free");
        // "Not yet" hands the lease back, so the bus stays busy and nothing is lost.
        let lease = poll(&mut port, lease, false, 0).expect_err("no reply this cycle");
        assert!(port.busy(), "an unanswered request keeps the bus");
        assert!(port.request(Kind::Data, 0x4004).is_none());
        // The same lease, one cycle later, answers.
        let answered = poll(&mut port, lease, true, 0x1234).expect("the reply arrived");
        assert_eq!(answered.kind, Kind::Data);
        assert_eq!(answered.addr, 0x4004);
        assert_eq!(answered.data, 0x1234);
        assert!(!port.busy(), "a reply ends the borrow");
    }

    #[test]
    fn cancelling_gives_the_bus_back() {
        let mut port = Port::new();
        let lease = port.request(Kind::Fetch, 0x2000).expect("the bus is free");
        cancel(&mut port, lease);
        assert!(!port.busy(), "a redirect must not wedge the bus");
        assert!(port.request(Kind::Fetch, 0x0100).is_some());
    }
}
