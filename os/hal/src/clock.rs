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

impl<'a> Domain<'a> {
    /// Drive `future` on this clock, and say how many edges it took.
    ///
    /// Every `Poll::Pending` costs a whole edge, so a bus that is not ready yet is a *latency*
    /// rather than a missing feature: the interpreter that runs here measures the same stalls the
    /// hardware would, and nothing has to keep a cycle counter beside it.
    ///
    /// The waker is never consulted because this executor polls every edge, which is what a
    /// clock does. That is why this is `core` and allocator-free: a CPU does not need a reactor.
    ///
    /// What it cannot do is tell two clocks apart *at compile time*: a domain carries the lifetime
    /// of the clock it branched from, and two clocks alive at once have the same lifetime. Making
    /// a cross-clock await a type error needs clocks to be types rather than the table of names in
    /// `spec.rs` — data cannot do it.
    pub fn block_on<F: core::future::Future>(&self, future: F) -> (F::Output, u64) {
        match self.block_on_within(future, u64::MAX) {
            Ok(done) => done,
            Err(over) => unreachable!("u64::MAX edges: {over:?}"),
        }
    }

    /// The same, with a watchdog: a future that has not finished inside `edges` edges is a
    /// failure rather than a hang.
    ///
    /// This is not only about tests. A generated program with a loop in it, run through the
    /// interpreter to produce the vectors a bench will be diffed against, hangs the *generator* —
    /// so the machine never gets as far as failing. A bounded run turns that into a named error.
    /// Like [`Domain::block_on_within`], but it polls only when the future has been woken.
    ///
    /// The difference is the one that matters once more than the bus is async: an edge with
    /// nothing woken costs a counter and no work, so a future waiting on something that is not
    /// the clock — a transaction, another task — does not get polled until it says so.
    #[cfg(feature = "std")]
    pub fn block_on_woken<F: core::future::Future>(
        &self,
        future: F,
        edges: u64,
    ) -> Result<(F::Output, u64), Overrun> {
        drive_woken(future, edges)
    }

    pub fn block_on_within<F: core::future::Future>(
        &self,
        future: F,
        edges: u64,
    ) -> Result<(F::Output, u64), Overrun> {
        drive(future, edges)
    }
}

/// A clock domain, as a **type**.
///
/// This is the memory story again: a width became `Riscv<64, 56>` so that two boards differing
/// only in width are two types, and a domain becomes a marker so that two domains differing only
/// in rate — or not even in rate — are two types. The rate is still a number and the name is
/// still a string, because those are things to print and to compare; the *identity* is the type,
/// and that is the thing a future can be tied to.
pub trait ClockDomain {
    /// The name the machine's table uses, and the one the Spade sees.
    const NAME: &'static str;
    /// How fast it runs.
    const HZ: u32;
}

/// The executor for one clock domain, named by its type.
///
/// `Domain<'a>` is a domain carried as a *borrow* of the clock; this is the same domain carried as
/// a *type parameter*, which is what lets two domains be two types even at the same rate. Its work
/// is driving futures — every method below ends in `block_on` — so it is named for the job rather
/// than for the mechanism that makes the job possible.
#[derive(Clone, Copy, Debug, Default)]
pub struct Executor<C: ClockDomain>(core::marker::PhantomData<C>);

impl<C: ClockDomain> Executor<C> {
    pub const fn new() -> Self {
        Executor(core::marker::PhantomData)
    }

    pub const fn hz(&self) -> u32 {
        C::HZ
    }

    pub const fn name(&self) -> &'static str {
        C::NAME
    }

    /// Drive `future` on this domain, and say how many edges it took.
    pub fn block_on<F: core::future::Future>(&self, future: F) -> (F::Output, u64) {
        match drive(future, u64::MAX) {
            Ok(done) => done,
            Err(over) => unreachable!("u64::MAX edges: {over:?}"),
        }
    }

    pub fn block_on_within<F: core::future::Future>(
        &self,
        future: F,
        edges: u64,
    ) -> Result<(F::Output, u64), Overrun> {
        drive(future, edges)
    }

    #[cfg(feature = "std")]
    pub fn block_on_woken<F: core::future::Future>(
        &self,
        future: F,
        edges: u64,
    ) -> Result<(F::Output, u64), Overrun> {
        drive_woken(future, edges)
    }
}

/// In the ecosystem's terms this is the `Future`/`Waker` contract plus the smallest entry point on
/// top of it — the shape `pollster::block_on` has, and `embassy`'s `Executor::run` without its task
/// list.
///
/// **Nothing calls this yet.** When it was written, `Cpu::step` was an `async fn` that something
/// had to poll; the CPU drives its own bus now, so the only executor in use is `isa`'s. This one
/// stays because it is the interface for the day something *else* is async — a task list, a timer,
/// a second core — and because deleting it would mean rebuilding it then. If that day does not
/// come, it is dead weight and should go.
///
/// What it is deliberately *not*: no `spawn`, no `JoinHandle`, no `Spawner`, no timer queue. Those
/// exist to schedule several futures and to sleep between polls. This machine drives one
/// instruction at a time on a clock that never sleeps, so the smallest interface is the honest
/// one — and the two things a real runtime adds that we would want first are a *task list* (so a
/// waker can carry an index instead of a flag) and a *deadline* (so a `Pending` that is waiting on
/// time costs no polls at all).
///
/// Poll once per edge until the future is done, or until the edges run out.
///
/// One loop, shared by both executors: the difference between a domain carried as a value and one
/// carried as a type is what the *caller* can express, not what the clock does.
fn drive<F: core::future::Future>(future: F, edges: u64) -> Result<(F::Output, u64), Overrun> {
    let mut future = core::pin::pin!(future);
    let waker = core::task::Waker::noop();
    let mut cx = core::task::Context::from_waker(waker);
    let mut taken = 0u64;
    while taken < edges {
        taken += 1;
        if let core::task::Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return Ok((out, taken));
        }
    }
    Err(Overrun { edges })
}

/// The same, polling only on an edge where something asked to be polled.
#[cfg(feature = "std")]
fn drive_woken<F: core::future::Future>(
    future: F,
    edges: u64,
) -> Result<(F::Output, u64), Overrun> {
    let mut future = core::pin::pin!(future);
    let signal = Signal::new(true);
    let waker = Signal::waker(&signal);
    let mut cx = core::task::Context::from_waker(&waker);
    let mut taken = 0u64;
    while taken < edges {
        taken += 1;
        if signal.take() {
            if let core::task::Poll::Ready(out) = future.as_mut().poll(&mut cx) {
                return Ok((out, taken));
            }
        }
    }
    Err(Overrun { edges })
}

/// A waker that records that it was woken.
///
/// Every async thing on this machine will eventually want one: the bus today, and whatever else
/// stops being synchronous tomorrow. What it means here is narrow and exact — "something wants to
/// be polled again" — and the executor is the thing that decides *when* that is, because the
/// clock decides. A waker is a note to the runtime, not a thread.
#[cfg(feature = "std")]
mod waker {
    use std::sync::Arc;
    use core::sync::atomic::{AtomicBool, Ordering};
    use std::task::{Wake, Waker};

    /// A single flag, because a woken future is woken: the count does not matter, only that the
    /// next edge should poll it.
    pub struct Signal(AtomicBool);

    impl Signal {
        pub fn new(woken: bool) -> Arc<Self> {
            Arc::new(Signal(AtomicBool::new(woken)))
        }

        /// Take the wake, if there was one. Polling without a wake is work a clock does not need.
        pub fn take(&self) -> bool {
            self.0.swap(false, Ordering::Relaxed)
        }

        pub fn waker(signal: &Arc<Signal>) -> Waker {
            Waker::from(Arc::clone(signal))
        }
    }

    impl Wake for Signal {
        fn wake(self: Arc<Self>) {
            self.0.store(true, Ordering::Relaxed);
        }
        fn wake_by_ref(self: &Arc<Self>) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(feature = "std")]
pub use waker::Signal;

/// A future that ran out of clock edges before it was done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overrun {
    /// How many edges it was given.
    pub edges: u64,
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

    /// The trace is process-wide, so these two tests cannot run at the same time:
    /// `a_domain_lends_its_own_clock` branches, and that edge lands inside
    /// `a_branch_is_an_edge`'s count when the test threads interleave — three becomes four, once
    /// in a while. One mutex here is cheaper than serialising the whole suite.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn a_branch_is_an_edge() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        clear_edges();
        let core = Clock::new("core", 74_250_000);
        let pixel = Clock::new("pixel", 12_288_000);
        let _a = core.branch();
        let _b = pixel.branch();
        let _c = core.branch();
        let taken = edges();
        // The whole trace, not its length. A count of three can only say "wrong"; the trace says
        // *which* edge was not ours, which is the difference between a 20-minute chase and a
        // glance.
        assert_eq!(taken, [("core", 0), ("pixel", 1), ("core", 2)]);
        clear_edges();
        assert!(edges().is_empty());
    }

    /// A future that is not ready costs edges, which is the whole claim of the executor.
    struct Yields(u32);

    impl core::future::Future for Yields {
        type Output = u32;
        fn poll(
            mut self: core::pin::Pin<&mut Self>,
            cx: &mut core::task::Context<'_>,
        ) -> core::task::Poll<u32> {
            if self.0 == 0 {
                core::task::Poll::Ready(7)
            } else {
                self.0 -= 1;
                cx.waker().wake_by_ref();
                core::task::Poll::Pending
            }
        }
    }

    /// One poll per edge: four polls is four cycles, and the count is returned rather than kept
    /// beside the future.
    #[test]
    fn a_pending_future_costs_edges() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let clock = Clock::new("core", 74_250_000);
        let domain = clock.branch();
        assert_eq!(domain.block_on(Yields(3)), (7, 4));
        assert_eq!(domain.block_on(Yields(0)), (7, 1), "ready on the first edge");
    }

    /// A future that never finishes is an error, not a hang — and the error says how long we
    /// waited.
    #[test]
    fn a_watchdog_turns_a_hang_into_an_error() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let clock = Clock::new("core", 74_250_000);
        let domain = clock.branch();
        assert_eq!(
            domain.block_on_within(Yields(u32::MAX), 20),
            Err(Overrun { edges: 20 })
        );
        // And a future that does finish inside its budget still reports its cycles.
        assert_eq!(domain.block_on_within(Yields(3), 20), Ok((7, 4)));
        assert_eq!(domain.block_on_within(Yields(3), 3), Err(Overrun { edges: 3 }));
    }

    /// A future that asks to be woken every poll gets polled every edge …
    struct Wakes(u32);

    impl core::future::Future for Wakes {
        type Output = u32;
        fn poll(
            mut self: core::pin::Pin<&mut Self>,
            cx: &mut core::task::Context<'_>,
        ) -> core::task::Poll<u32> {
            if self.0 == 0 {
                core::task::Poll::Ready(9)
            } else {
                self.0 -= 1;
                cx.waker().wake_by_ref();
                core::task::Poll::Pending
            }
        }
    }

    /// … and one that never wakes is polled once and then left alone, which is the whole point of
    /// having a waker: an edge with nothing woken costs a counter and no work.
    struct Silent;

    impl core::future::Future for Silent {
        type Output = u32;
        fn poll(
            self: core::pin::Pin<&mut Self>,
            _cx: &mut core::task::Context<'_>,
        ) -> core::task::Poll<u32> {
            core::task::Poll::Pending
        }
    }

    #[test]
    fn a_woken_future_is_polled_on_its_edges() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let clock = Clock::new("core", 74_250_000);
        let domain = clock.branch();
        assert_eq!(domain.block_on_woken(Wakes(3), 20), Ok((9, 4)));
        // Nothing ever wakes this one, so the watchdog is what ends it — not a poll per edge.
        assert_eq!(domain.block_on_woken(Silent, 20), Err(Overrun { edges: 20 }));
    }

    /// A domain carried as a type and one carried as a borrow are the same executor with the same
    /// clock: the difference is only what a caller can *say* about it.
    struct Core;
    impl ClockDomain for Core {
        const NAME: &'static str = "core";
        const HZ: u32 = 74_250_000;
    }

    #[test]
    fn a_named_domain_drives_like_a_borrowed_one() {
        let typed = Executor::<Core>::new();
        assert_eq!(typed.name(), "core");
        assert_eq!(typed.hz(), 74_250_000);
        let clock = Clock::new("core", 74_250_000);
        assert_eq!(typed.block_on(Yields(3)), clock.branch().block_on(Yields(3)));
        assert_eq!(
            typed.block_on_within(Yields(3), 20),
            Ok((7, 4)),
            "the watchdog works on the typed executor too"
        );
    }

    #[test]
    fn a_domain_lends_its_own_clock() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        use core::borrow::Borrow;
        let core = Clock::new("core", 74_250_000);
        let domain = core.branch();
        assert_eq!(domain.hz(), 74_250_000);
        assert_eq!(domain.clock().cycles_per_ms(), 74_250);
        assert_eq!(Borrow::<Clock>::borrow(&domain).hz, 74_250_000);
    }
}
