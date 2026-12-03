//! A run queue for one clock domain.
//!
//! [`Executor`](crate::clock::Executor) drives *one* future and says how many edges it cost. That
//! is the right shape for a generator or a test, and it stops being enough the moment two futures
//! exist. Two things turn "drive a future" into "run a system", and they are the first two
//! components an operating system needs on this machine:
//!
//! - a **task list**, so a wake names the task that asked for it instead of everybody, and
//! - a **deadline**, so a task waiting on time is not polled at all until its edge arrives.
//!
//! Both are the clock's idea again: nothing happens without an edge, and the clock is the only
//! thing that spends one. A pass over the queue is one edge. A task that is not ready is skipped
//! without a poll. Edges on which nothing is due are skipped in a single counter step — that is
//! the whole job of [`Ticker`], and it is why a task asleep for a thousand edges costs two polls
//! rather than a thousand:
//!
//! ```text
//! edge n:     [task] [task] [ ]      ready tasks are polled once each, in queue order
//!
//! edge n + k: [ ]    [task] [ ]      k is the nearest deadline; the edges between cost nothing
//! ```
//!
//! # What this is not
//!
//! No preemption: a task that never awaits never yields, and taking the machine back from one is a
//! trap and a register swap rather than an executor. No priorities, no join handles, no
//! cancellation. A [`Task`] runs one future and then stays finished, because a slot that could be
//! refilled would have to run the old future's destructor, and this machine's kernel has no
//! allocator to have allocated anything for it to free.
//!
//! # One hart, and no atomics
//!
//! The wake flag is a [`Cell`], not an [`AtomicBool`](core::sync::atomic::AtomicBool), because
//! the core has no A extension yet: `docs/generated/CPU.md` keeps "A when async needs it" on the milestone
//! list, and this is the first thing that would use it. So a waker may be called by anything
//! running on the one hart — another task, a driver, a `main` — and *only* by that. A wake from an
//! interrupt would race the poll it interrupted. When the timer starts taking traps the flag
//! becomes an atomic or the wake is masked; until then the rule lives here instead of being
//! assumed, and the [`Ticker`] is what the timer will drive when it arrives.

use core::cell::{Cell, UnsafeCell};
use core::future::Future;
use core::marker::PhantomData;
use core::mem::MaybeUninit;
use core::pin::Pin;
use core::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

use crate::clock::{ClockDomain, Domain, Overrun};

/// Half the edge counter: the widest wait that can never be confused with one already past.
/// Edges are compared with wrapping arithmetic, so a deadline is "near" iff the distance to it is
/// below this.
const HALF: u32 = 1 << 31;

/// The longest wait [`Ticker::wait_edges`] will accept. A `u32` counter wraps after 2^32 edges —
/// about 58 seconds at 74.25 MHz — and half a counter is the least that stays unambiguous.
pub const MAX_WAIT: u32 = HALF - 1;

/// What a task is doing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// No future has been put here yet.
    Idle,
    /// A future is here and has not returned.
    Live,
    /// The future returned. This slot is finished.
    Done,
}

/// A slot that is not free: it holds a future, or the future it held has finished.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Busy;

/// The bytes a future lives in, at an alignment no future on a 32-bit machine can exceed.
#[repr(align(16))]
struct Storage<const CAP: usize>(UnsafeCell<MaybeUninit<[u8; CAP]>>);

/// The shape a task polls through: the future, erased, and the context it is polled with.
type Erased = fn(*mut (), &mut Context<'_>) -> Poll<()>;

/// A future with a place to live and a flag to be woken with.
///
/// The slot is `static`, so the future never moves and a [`Waker`] made from it points at the same
/// flag forever. `CAP` is the space the future gets — a task budget written in the type, checked
/// when a future is placed in it, so a task that does not fit is a build error instead of a write
/// past the end of a `static`.
pub struct Task<const CAP: usize = 256> {
    storage: Storage<CAP>,
    /// How to poll what is in `storage`, chosen when the future was placed there.
    run: Cell<Option<Erased>>,
    state: Cell<State>,
    woken: Cell<bool>,
    /// The edge this task asked for, as an offset from the ticker's zero.
    due: Cell<Option<u32>>,
}

// SAFETY: one hart. Every field is a `Cell` because a waker runs *inside* a poll (another task, or
// this one asking to be polled again) and there is no second hart to interleave it with. See the
// module note: an interrupt that woke a task would be a race, which is what atomics are for, and
// the core does not have them yet.
unsafe impl<const CAP: usize> Sync for Task<CAP> {}

impl<const CAP: usize> Task<CAP> {
    pub const fn new() -> Self {
        Task {
            storage: Storage(UnsafeCell::new(MaybeUninit::uninit())),
            run: Cell::new(None),
            state: Cell::new(State::Idle),
            woken: Cell::new(false),
            due: Cell::new(None),
        }
    }

    /// Put `future` here and wake it for the first edge.
    ///
    /// `&'static self` because the slot must outlive every waker made from it. A slot that is
    /// `Live` or `Done` is refused rather than overwritten: the old future's destructor would have
    /// to run, and a machine with no allocator has nothing to reclaim.
    pub fn spawn<F: Future<Output = ()> + 'static>(&'static self, future: F) -> Result<(), Busy> {
        const {
            assert!(
                core::mem::size_of::<F>() <= CAP,
                "the future is larger than this task's slot: raise its CAP"
            );
            assert!(
                core::mem::align_of::<F>() <= core::mem::align_of::<Storage<CAP>>(),
                "the future needs a stricter alignment than a task slot gives it"
            );
        }
        if self.state.get() != State::Idle {
            return Err(Busy);
        }
        self.state.set(State::Live);
        // SAFETY: the slot was `Idle`, so nothing live is overwritten; `storage` is `CAP` bytes at
        // `Storage`'s alignment and `F` fits both, checked above; the value is never moved again,
        // and it is reached only through `run`, chosen for this same `F`.
        unsafe { (self.storage.0.get() as *mut F).write(future) };
        self.run.set(Some(poll_erased::<F>));
        self.woken.set(true);
        Ok(())
    }

    pub fn state(&self) -> State {
        self.state.get()
    }

    /// A future is here and has not returned.
    pub fn is_live(&self) -> bool {
        self.state.get() == State::Live
    }

    /// Something asked to be polled again, on the next edge that is offered.
    pub fn is_woken(&self) -> bool {
        self.woken.get()
    }

    /// The edge this task asked for, if it asked for one.
    pub fn due(&self) -> Option<u32> {
        self.due.get()
    }

    /// Whether this task should be polled at `now`.
    pub fn ready(&self, now: u32) -> bool {
        self.woken.get() || self.due.get().is_some_and(|due| now.wrapping_sub(due) < HALF)
    }

    /// Wake it: poll it on the next pass over the queue.
    #[cfg_attr(feature = "trace", tracing::instrument(name = "wake", skip_all))]
    pub fn wake(&self) {
        self.woken.set(true);
    }

    /// A [`Waker`] for this task: waking it sets this task's flag and nobody else's.
    pub fn waker(&'static self) -> Waker {
        // SAFETY: the data pointer is this task's own flag, and the task is `'static`, so the
        // pointer outlives every clone of the waker — which is the contract `from_raw` asks for.
        unsafe { Waker::from_raw(RawWaker::new(self.woken.as_ptr() as *const (), &VTABLE)) }
    }

    /// Poll the future once. The driver owns this; a task's own code never calls it.
    pub(crate) fn poll(&'static self, cx: &mut Context<'_>) -> Poll<()> {
        // Both notes are cleared first: a wake that happens *during* the poll, or a deadline the
        // poll asks for, must survive this edge rather than being undone by it.
        self.woken.set(false);
        self.due.set(None);
        let run = self.run.get().expect("a task is polled only after `spawn`");
        let out = run(self.storage.0.get() as *mut (), cx);
        if out.is_ready() {
            self.state.set(State::Done);
        }
        out
    }

    /// Ask to be polled again on `now + edges`.
    fn wake_in(&self, now: u32, edges: u32) {
        self.due.set(Some(now.wrapping_add(edges)));
    }
}

impl<const CAP: usize> Default for Task<CAP> {
    fn default() -> Self {
        Self::new()
    }
}

/// Poll an `F` through the pointer a task kept when it was spawned.
fn poll_erased<F: Future<Output = ()>>(data: *mut (), cx: &mut Context<'_>) -> Poll<()> {
    // SAFETY: `data` is the slot `spawn::<F>` filled, `F` has not moved since, and one driver
    // polls at a time.
    let future = unsafe { &mut *(data as *mut F) };
    // SAFETY: the future lives in a `static` slot and is never moved again, which is the promise
    // `Pin` asks for.
    unsafe { Pin::new_unchecked(future) }.poll(cx)
}

static VTABLE: RawWakerVTable = RawWakerVTable::new(duplicate, wake, wake_by_ref, forget);

unsafe fn duplicate(data: *const ()) -> RawWaker {
    RawWaker::new(data, &VTABLE)
}

unsafe fn wake(data: *const ()) {
    // SAFETY: `wake` and `wake_by_ref` have the same contract; only the ownership of the data
    // differs, and this vtable owns nothing.
    unsafe { wake_by_ref(data) }
}

unsafe fn wake_by_ref(data: *const ()) {
    // SAFETY: `data` is a task's `woken` flag, and the task outlives every waker made from it.
    unsafe { (*(data as *const Cell<bool>)).set(true) }
}

unsafe fn forget(_: *const ()) {}

/// A domain's edge count, shared: the clock in edges, and the note a poll leaves for the driver.
///
/// This is what makes a deadline cheap. A task that is waiting says so with [`Ticker::wait`], and
/// the run loop reads the note after each poll and does not visit that task again until the edge
/// it named. A note is per poll rather than per task, so a future that polls two waits in one poll
/// gets the *nearer* deadline: polling early is always safe, just wasted.
///
/// Nothing here is a timer. A timer would be an interrupt that moves `now`; a ticker is one that
/// the run loop moves, which is why it works before rung 12 lands.
pub struct Ticker<C: ClockDomain> {
    now: Cell<u32>,
    ask: Cell<Option<u32>>,
    _domain: PhantomData<C>,
}

// SAFETY: one hart, exactly as for `Task`: the run loop moves `now` and only a poll writes `ask`,
// and no poll can run while another does.
unsafe impl<C: ClockDomain> Sync for Ticker<C> {}

impl<C: ClockDomain> Ticker<C> {
    pub const fn new() -> Self {
        Ticker {
            now: Cell::new(0),
            ask: Cell::new(None),
            _domain: PhantomData,
        }
    }

    pub fn hz(&self) -> u32 {
        C::HZ
    }

    /// Edges since this ticker was made. Wraps, and every comparison here is written to survive
    /// that.
    pub fn now(&self) -> u32 {
        self.now.get()
    }

    /// `ms` milliseconds in this domain's edges, saturating at [`MAX_WAIT`] so the answer is always
    /// a wait that can be told apart from one already past.
    pub fn edges(&self, ms: u32) -> u32 {
        // u64 so a long wait at a fast clock does not wrap on the way in, rather than saturating
        // by accident at 2^32 edges.
        let edges = (C::HZ as u64 * ms as u64) / 1000;
        edges.min(MAX_WAIT as u64) as u32
    }

    /// Wait `ms` milliseconds on this domain.
    pub fn wait(&'static self, ms: u32) -> Wait<C> {
        self.wait_edges(self.edges(ms))
    }

    /// The same, in edges rather than milliseconds: the unit a test can count in.
    pub fn wait_edges(&'static self, edges: u32) -> Wait<C> {
        Wait {
            ticker: self,
            edges: edges.min(MAX_WAIT),
            start: None,
        }
    }

    /// Advance the clock. The run loop is the only caller.
    fn tick(&self, edges: u32) {
        self.now.set(self.now.get().wrapping_add(edges));
    }

    /// Leave a note: poll the task being polled again in `edges` edges.
    fn ask(&self, edges: u32) {
        let ask = self.ask.get();
        self.ask.set(Some(ask.map_or(edges, |named| named.min(edges))));
    }

    /// Take the note, if the last poll left one.
    fn take(&self) -> Option<u32> {
        self.ask.take()
    }
}

impl<C: ClockDomain> Default for Ticker<C> {
    fn default() -> Self {
        Self::new()
    }
}

/// A future that is not polled again until a number of edges have passed on the domain.
///
/// It asks for the edges it has left, not the edges it first wanted, so a poll that arrives early
/// — because something else woke the task — costs one note and no drift.
pub struct Wait<C: ClockDomain + 'static> {
    ticker: &'static Ticker<C>,
    edges: u32,
    start: Option<u32>,
}

impl<C: ClockDomain + 'static> Future for Wait<C> {
    type Output = ();

    #[cfg_attr(feature = "trace", tracing::instrument(name = "wait", skip_all))]
    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        let this = self.get_mut();
        let now = this.ticker.now();
        let start = *this.start.get_or_insert(now);
        let waited = now.wrapping_sub(start);
        if waited >= this.edges {
            Poll::Ready(())
        } else {
            this.ticker.ask(this.edges - waited);
            Poll::Pending
        }
    }
}

/// Ask for the next edge, and get it: a cooperative yield, in the shape of a future.
///
/// This is the `yield` of a cooperative scheduler, said the only way an `async` task can say it.
/// It costs exactly one edge: a task that never awaits never gives the queue one.
pub fn yield_now() -> Yield {
    Yield(false)
}

pub struct Yield(bool);

impl Future for Yield {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let this = self.get_mut();
        if this.0 {
            Poll::Ready(())
        } else {
            this.0 = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }
}

/// What a run cost: clock edges spent and task polls made.
///
/// Two numbers, because they are the two different things a scheduler can waste. Edges are time,
/// and every task shares them; polls are work, and a task asleep for a thousand edges should not
/// have a thousand of them. A test asserts both.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Run {
    pub edges: u64,
    pub polls: u64,
}

/// The run queue for one domain: a fixed list of tasks, polled in turn, one edge at a time.
///
/// The queue is fixed because the list is what a machine is made of: a task that exists is one
/// somebody wrote down. Nothing is spawned after the run starts, so the queue needs no lock and the
/// list can be as small as the program.
pub struct Scheduler<'a, C: ClockDomain> {
    domain: &'a Domain<'a>,
    ticker: &'a Ticker<C>,
}

impl<'a, C: ClockDomain> Scheduler<'a, C> {
    /// Run `tasks` on `domain`'s edges.
    ///
    /// The borrow is the clock-tree check again: a scheduler borrowing a domain cannot outlive the
    /// clock that domain branched from. `ticker` is the domain's shared edge count, and must be the
    /// one its tasks wait on — the debug assert catches the one mistake that reads fine.
    pub fn new(domain: &'a Domain<'a>, ticker: &'a Ticker<C>) -> Scheduler<'a, C> {
        debug_assert_eq!(
            domain.hz(),
            C::HZ,
            "the domain and the type that names it disagree about its rate"
        );
        Scheduler { domain, ticker }
    }

    pub fn domain(&self) -> &'a Domain<'a> {
        self.domain
    }

    pub fn hz(&self) -> u32 {
        C::HZ
    }

    /// The edge the queue is on.
    pub fn now(&self) -> u32 {
        self.ticker.now()
    }

    /// Run until every task has returned.
    pub fn run<const CAP: usize>(&self, tasks: &[&'static Task<CAP>]) -> Run {
        match self.run_within(tasks, u64::MAX) {
            Ok(run) => run,
            Err(over) => unreachable!("u64::MAX edges: {over:?}"),
        }
    }

    /// Run with a foreground callback between queue passes, outside every task poll.
    ///
    /// A callback sharing a stream with tasks must arrange for each task to yield only at a safe
    /// boundary. A task that never yields cannot reach the callback.
    pub fn run_with<const CAP: usize>(
        &self,
        tasks: &[&'static Task<CAP>],
        on_pass: impl FnMut(),
    ) -> Run {
        match self.run_within_hook(tasks, u64::MAX, on_pass) {
            Ok(run) => run,
            Err(over) => unreachable!("u64::MAX edges: {over:?}"),
        }
    }

    /// The same, with a watchdog: a queue that has not finished inside `edges` edges is a failure
    /// rather than a hang.
    ///
    /// The budget counts *edges*, not polls, so a task that is legitimately asleep spends its wait
    /// against it — a sleep past the budget is an overrun with the same error as a deadlock, which
    /// is what a generator running a program with a loop in it needs to hear.
    #[cfg_attr(feature = "trace", tracing::instrument(name = "run", skip_all))]
    pub fn run_within<const CAP: usize>(
        &self,
        tasks: &[&'static Task<CAP>],
        edges: u64,
    ) -> Result<Run, Overrun> {
        self.run_within_hook(tasks, edges, || {})
    }

    fn run_within_hook<const CAP: usize>(
        &self,
        tasks: &[&'static Task<CAP>],
        edges: u64,
        mut on_pass: impl FnMut(),
    ) -> Result<Run, Overrun> {
        let start = self.now();
        let mut polls = 0u64;
        let mut spent = 0u64;
        let mut cursor = 0usize;
        loop {
            if !tasks.iter().any(|task| task.is_live()) {
                return Ok(Run { edges: spent, polls });
            }
            let edge = self.now();
            let used = edge.wrapping_sub(start) as u64 + 1;
            if used > edges {
                return Err(Overrun { edges });
            }
            spent = used;
            // One pass: every task that is ready is polled once, in queue order from the cursor,
            // so no task is always first.
            for i in 0..tasks.len() {
                let task = tasks[(cursor + i) % tasks.len()];
                if !task.is_live() || !task.ready(edge) {
                    continue;
                }
                #[cfg(feature = "trace")]
                let _polled = tracing::info_span!(
                    "poll",
                    task = (cursor + i) % tasks.len(),
                    edge = edge as u64
                )
                .entered();
                let waker = task.waker();
                let mut cx = Context::from_waker(&waker);
                // A note left by an earlier poll is not this poll's, and would be a deadline the
                // task never asked for.
                self.ticker.take();
                let out = task.poll(&mut cx);
                polls += 1;
                if out.is_pending() {
                    if let Some(edges) = self.ticker.take() {
                        task.wake_in(edge, edges);
                    }
                }
            }
            on_pass();
            cursor = (cursor + 1) % tasks.len();
            self.ticker.tick(self.gap(tasks));
        }
    }

    /// Edges from now until the queue has something to do. Always at least one, because the queue
    /// has just been visited.
    fn gap<const CAP: usize>(&self, tasks: &[&'static Task<CAP>]) -> u32 {
        let now = self.now();
        // A task that asked to be polled on the next edge keeps the queue on every edge, even if
        // another task is asleep for longer: the nearer of the two is what the clock moves to.
        if tasks.iter().any(|task| task.is_live() && task.is_woken()) {
            return 1;
        }
        tasks
            .iter()
            .filter(|task| task.is_live())
            .filter_map(|task| task.due())
            .map(|due| due.wrapping_sub(now))
            .min()
            .unwrap_or(1)
            .max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Clock;

    /// The domain the tests run on. The rate only has to agree with the clock the scheduler is
    /// handed, which `Scheduler::new` checks.
    struct Core;
    impl ClockDomain for Core {
        const NAME: &'static str = "core";
        const HZ: u32 = 74_250_000;
    }

    /// A slot that lives as long as the test, because a waker made from it must outlive the run.
    fn slot() -> &'static Task<128> {
        Box::leak(Box::new(Task::new()))
    }

    fn counter() -> &'static Cell<u32> {
        Box::leak(Box::new(Cell::new(0)))
    }

    fn ticker() -> &'static Ticker<Core> {
        Box::leak(Box::new(Ticker::new()))
    }

    fn scheduler(ticker: &'static Ticker<Core>) -> Scheduler<'static, Core> {
        let clock: &'static Clock = Box::leak(Box::new(Clock::new(Core::NAME, Core::HZ)));
        let domain: &'static Domain<'static> = Box::leak(Box::new(clock.branch()));
        Scheduler::new(domain, ticker)
    }

    /// Done as soon as somebody else sets the flag; woken by another task, not by time.
    struct Until(&'static Cell<u32>);

    impl Future for Until {
        type Output = ();

        fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
            if self.0.get() == 0 {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        }
    }

    #[test]
    fn callback_runs_while_a_task_is_still_live() {
        let task = slot();
        let completed = counter();
        task.spawn(async move {
            while completed.get() == 0 {
                yield_now().await;
            }
        })
        .expect("a fresh slot");
        let mut live_passes = 0;
        scheduler(ticker()).run_with(&[task], || {
            if task.is_live() {
                live_passes += 1;
                completed.set(1);
            }
        });
        assert!(live_passes > 0);
        assert_eq!(task.state(), State::Done);
    }

    /// The claim the whole module exists for: two tasks on one clock interleave, and the edges they
    /// share are counted once rather than once each.
    #[test]
    fn two_tasks_share_the_clock() {
        let clock = ticker();
        let (short, long) = (slot(), slot());
        let (ns, nl) = (counter(), counter());

        short
            .spawn(async move {
                for _ in 0..3 {
                    ns.set(ns.get() + 1);
                    yield_now().await;
                }
            })
            .expect("a fresh slot");
        long.spawn(async move {
            for _ in 0..5 {
                nl.set(nl.get() + 1);
                yield_now().await;
            }
        })
        .expect("a fresh slot");

        let run = scheduler(clock).run(&[short, long]);

        assert_eq!((ns.get(), nl.get()), (3, 5));
        assert_eq!(run.polls, 10, "four polls for the short task, six for the long");
        assert_eq!(
            run.edges, 6,
            "one clock, two tasks: six edges, not three plus five"
        );
    }

    /// A deadline is the reason a scheduler is not a polling loop. The task is asked once, and not
    /// again until the edge it named — so the cost of sleeping is the ask, not the sleep.
    #[test]
    fn a_sleeping_task_costs_two_polls_however_long_it_sleeps() {
        let clock = ticker();
        let sleeper = slot();
        let done = counter();

        sleeper
            .spawn(async move {
                clock.wait_edges(1000).await;
                done.set(1);
            })
            .expect("a fresh slot");

        let run = scheduler(clock).run(&[sleeper]);

        assert_eq!(done.get(), 1, "the wait ended");
        assert_eq!(
            run.polls, 2,
            "one poll to ask for the edge, one to arrive at it"
        );
        assert_eq!(run.edges, 1001, "the thousand edges were spent, not removed");
    }

    /// A wake names one task. The third task sleeps through a wake that was not for it, and the
    /// poll counts say so: `Waker` from a flag per task, not a flag for everybody.
    #[test]
    fn a_wake_reaches_the_task_that_owns_it() {
        let clock = ticker();
        let (waker_task, woken_task, sleeper) = (slot(), slot(), slot());
        let flag = counter();
        let slept = counter();
        let wake_woken = woken_task.waker();

        waker_task
            .spawn(async move {
                clock.wait_edges(2).await;
                flag.set(1);
                wake_woken.wake();
            })
            .expect("a fresh slot");
        woken_task.spawn(Until(flag)).expect("a fresh slot");
        sleeper
            .spawn(async move {
                clock.wait_edges(100).await;
                slept.set(1);
            })
            .expect("a fresh slot");

        let run = scheduler(clock).run(&[waker_task, woken_task, sleeper]);

        assert_eq!((flag.get(), slept.get()), (1, 1));
        assert_eq!(
            run.polls, 6,
            "two polls each: the waker asked then arrived, the woken task waited then was woken, \
             and the sleeper was not touched by a wake that was not its own"
        );
        assert_eq!(run.edges, 101);
    }

    /// A yielding task must not be kept waiting by a task asleep for much longer: the clock moves
    /// to the *nearer* of the two, which is the edge the busy task asked for.
    #[test]
    fn a_woken_task_is_not_kept_waiting_for_a_longer_sleep() {
        let clock = ticker();
        let (busy, sleeper) = (slot(), slot());
        let turns = counter();

        busy.spawn(async move {
            for _ in 0..3 {
                turns.set(turns.get() + 1);
                yield_now().await;
            }
        })
        .expect("a fresh slot");
        sleeper
            .spawn(async move { clock.wait_edges(1000).await })
            .expect("a fresh slot");

        let run = scheduler(clock).run(&[busy, sleeper]);

        assert_eq!(turns.get(), 3, "the busy task ran to its end");
        assert_eq!(run.polls, 6);
        assert_eq!(run.edges, 1001);
    }

    /// The cooperative yield, priced: one edge, two polls, and a task that never awaits pays
    /// neither.
    #[test]
    fn a_yield_asks_for_the_next_edge() {
        let clock = ticker();
        let task = slot();
        task.spawn(async { yield_now().await })
            .expect("a fresh slot");

        assert_eq!(
            scheduler(clock).run(&[task]),
            Run {
                edges: 2,
                polls: 2
            },
            "the yield itself costs the edge, and asking for it costs a poll"
        );
    }

    /// A queue nobody can wake runs out of edges instead of hanging, and the error is the clock's
    /// own: how many edges it was given.
    #[test]
    fn a_stalled_queue_runs_out_of_edges() {
        let clock = ticker();
        let task = slot();
        task.spawn(Until(counter())).expect("a fresh slot");

        assert_eq!(
            scheduler(clock).run_within(&[task], 5),
            Err(Overrun { edges: 5 })
        );
    }

    /// A slot runs one future: a second spawn would have to drop the first, and there is nothing
    /// here that can free what it held.
    #[test]
    fn a_slot_runs_one_future() {
        let task = slot();
        assert_eq!(task.spawn(async {}), Ok(()));
        assert_eq!(task.spawn(async {}), Err(Busy));
    }

    /// A queue with nothing live is free, and a task that is ready on the first edge costs that
    /// one edge — the same accounting `Executor::block_on` uses.
    #[test]
    fn a_queue_with_nothing_to_run_costs_nothing() {
        let clock = ticker();
        let nothing: [&'static Task<128>; 0] = [];
        let task = slot();
        task.spawn(async {}).expect("a fresh slot");
        let queue = scheduler(clock);

        assert_eq!(
            queue.run(&[task]),
            Run {
                edges: 1,
                polls: 1
            }
        );
        assert_eq!(
            queue.run(&[task]),
            Run {
                edges: 0,
                polls: 0
            },
            "a finished task is Done, so it is neither polled nor waited on"
        );
        assert_eq!(
            queue.run(&nothing),
            Run {
                edges: 0,
                polls: 0
            }
        );
    }

    /// Milliseconds become edges at the domain's rate, and a wait is capped where the wrapping
    /// comparison stops being unambiguous.
    #[test]
    fn a_millisecond_is_the_domains_edges() {
        let clock = ticker();
        assert_eq!(clock.edges(0), 0);
        assert_eq!(clock.edges(1), 74_250);
        assert_eq!(clock.edges(u32::MAX), MAX_WAIT);
    }
}
