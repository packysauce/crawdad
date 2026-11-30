//! Clock domains, as borrows.
//!
//! A [`Clock`] is a root; a [`Domain`] is a branch of it. A handle borrowed from a domain
//! carries the domain's lifetime, so a driver cannot outlive the clock it branched from —
//! the borrow checker is the clock-tree checker.
//!
//! Every acquisition goes through [`Clock::branch`], which is the one place an edge can be
//! recorded. With the `clock-trace` feature on, an edge lands in a process-wide list, so a
//! test can run the machine's own wiring and hand the docs the tree that was actually used
//! rather than the one that was declared. With it off the body is empty and the borrow is
//! free.

/// A clock: its name and frequency. The name is the one the machine table uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub name: &'static str,
    pub hz: u32,
}

impl Clock {
    pub const fn new(name: &'static str, hz: u32) -> Clock {
        Clock { name, hz }
    }

    /// Branch the tree. This is the only place an edge exists, and the only place one can be
    /// recorded.
    pub fn branch(&self) -> Domain<'_> {
        trace::edge(self.name);
        Domain { clock: self }
    }

    /// Count of cycles of this clock in a duration, without floating point.
    pub const fn cycles_per_ms(&self) -> u32 {
        self.hz / 1000
    }
}

/// A branch: a borrow of the clock it runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Domain<'a> {
    clock: &'a Clock,
}

impl<'a> Domain<'a> {
    pub fn clock(&self) -> &'a Clock {
        self.clock
    }

    pub fn hz(&self) -> u32 {
        self.clock.hz
    }
}

/// The clock view of the borrow rule: a domain *is* its clock, but only for as long as the
/// borrow lives.
impl<'a> core::borrow::Borrow<Clock> for Domain<'a> {
    fn borrow(&self) -> &Clock {
        self.clock
    }
}

#[cfg(feature = "clock-trace")]
mod trace {
    extern crate std;

    use std::sync::{Mutex, OnceLock};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Edge {
        pub clock: &'static str,
        pub order: usize,
    }

    fn edges() -> &'static Mutex<Vec<Edge>> {
        static EDGES: OnceLock<Mutex<Vec<Edge>>> = OnceLock::new();
        EDGES.get_or_init(|| Mutex::new(Vec::new()))
    }

    pub fn edge(clock: &'static str) {
        let mut list = edges().lock().unwrap_or_else(|e| e.into_inner());
        let order = list.len();
        list.push(Edge { clock, order });
    }

    /// Every branch taken so far, in the order they were taken.
    pub fn taken() -> Vec<Edge> {
        edges().lock().map(|e| e.clone()).unwrap_or_default()
    }

    /// Forget every edge, so one test cannot see another's.
    pub fn clear() {
        if let Ok(mut list) = edges().lock() {
            list.clear();
        }
    }
}

#[cfg(not(feature = "clock-trace"))]
mod trace {
    pub fn edge(_clock: &'static str) {}
}

/// The edges recorded so far, when tracing is on. Empty otherwise.
#[cfg(feature = "clock-trace")]
pub fn edges() -> Vec<(&'static str, usize)> {
    #[cfg(feature = "clock-trace")]
    {
        trace::taken()
            .into_iter()
            .map(|e| (e.clock, e.order))
            .collect()
    }
}

/// Start a fresh trace, so a doc build sees only its own wiring.
pub fn clear_edges() {
    #[cfg(feature = "clock-trace")]
    trace::clear();
}

#[cfg(all(test, feature = "clock-trace"))]
mod tests {
    use super::*;

    #[test]
    fn a_branch_is_an_edge() {
        clear_edges();
        let core = Clock::new("core", 74_250_000);
        let pixel = Clock::new("pixel", 12_288_000);
        let _a = core.branch();
        let _b = pixel.branch();
        let _c = core.branch();
        let taken = edges();
        assert_eq!(taken.len(), 3);
        assert_eq!(taken[0].0, "core");
        assert_eq!(taken[1].0, "pixel");
        assert_eq!(taken[2].0, "core");
        clear_edges();
        assert!(edges().is_empty());
    }

    #[test]
    fn a_domain_lends_its_own_clock() {
        use core::borrow::Borrow;
        let core = Clock::new("core", 74_250_000);
        let domain = core.branch();
        assert_eq!(domain.hz(), 74_250_000);
        assert_eq!(domain.clock().cycles_per_ms(), 74_250);
        assert_eq!(Borrow::<Clock>::borrow(&domain).hz, 74_250_000);
    }
}
