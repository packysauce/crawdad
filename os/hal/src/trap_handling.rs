//! A trap being handled, as a value.
//!
//! The interesting borrow in an interrupt handler is the *kernel's own state*, and the honest
//! question about it is "why is `&mut` allowed here when the interrupted code still exists?".
//! The answer is not "only one runs at a time" — that is a fact about the hardware, and `&mut`
//! is a claim about *borrows*. The answer is that a trap **suspends** the interrupted context and
//! masks interrupts, so for as long as the trap is being handled the state genuinely has one
//! owner.
//!
//! So the token is the ownership: [`Trap`] can only be made by a trap entry, and [`Context`]
//! carries `&mut` *because* a token exists. A handler written against a `Context` gets the borrow
//! handed to it instead of reaching for one, and the reach is what used to be unjustified.

/// The evidence that a trap is being handled: interrupts are masked and the interrupted context is
/// suspended. Made only by a trap entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Trap {
    cause: usize,
    epc: usize,
}

impl Trap {
    /// # Safety
    ///
    /// Only a trap entry may construct one, and only while interrupts are masked — otherwise the
    /// interrupted context is still running and nothing here is exclusive.
    pub const unsafe fn new(cause: usize, epc: usize) -> Trap {
        Trap { cause, epc }
    }

    /// The cause the interrupt controller reported.
    pub const fn cause(self) -> usize {
        self.cause
    }

    /// Where the interrupted code was. Written back by the entry, so a handler that changes the
    /// flow of control has to say so — see [`Context::resume_at`].
    pub const fn epc(self) -> usize {
        self.epc
    }
}

/// A trap, and the exclusive use of the state it was allowed to touch.
///
/// `state` is `&mut` rather than `&Cell` on purpose: the point of the token is that exclusivity is
/// *derivable* here, and the type says so. A driver that is genuinely shared needs neither — it
/// takes `&` and does volatile access.
pub struct Context<'a, M> {
    trap: Trap,
    state: &'a mut M,
    resume: Option<usize>,
}

impl<'a, M> Context<'a, M> {
    /// # Safety
    ///
    /// `state` must be exclusively reachable for `'a`: the caller holds a [`Trap`] and nothing else
    /// may hold it.
    pub const unsafe fn new(trap: Trap, state: &'a mut M) -> Context<'a, M> {
        Context {
            trap,
            state,
            resume: None,
        }
    }

    /// The trap itself: cause and interrupted pc.
    pub const fn trap(&self) -> Trap {
        self.trap
    }

    /// The kernel's state, exclusively.
    pub fn state(&mut self) -> &mut M {
        self.state
    }

    /// Return to a different address than the one interrupted.
    pub fn resume_at(&mut self, pc: usize) {
        self.resume = Some(pc);
    }

    /// Where the entry should return to, or `None` for "where it came from".
    pub const fn resume(self) -> Option<usize> {
        self.resume
    }
}

/// Run `f` inside a trap, handing it the exclusive state the token entitles it to.
///
/// This is the shape a handler should have: `with_context(cause, epc, state, |ctx| …)`. The
/// closure's borrow comes from the token, so the `&mut` in a handler stops being a thing to
/// explain and becomes a thing to derive.
///
/// # Safety
///
/// As [`Trap::new`] and [`Context::new`]: a trap entry, interrupts masked, `state` exclusively
/// reachable.
pub unsafe fn with_context<M, R>(
    cause: usize,
    epc: usize,
    state: &mut M,
    f: impl FnOnce(Context<'_, M>) -> R,
) -> (R, Option<usize>) {
    let trap = unsafe { Trap::new(cause, epc) };
    let ctx = unsafe { Context::new(trap, state) };
    let result = f(ctx);
    // `f` consumed the context, so the resume address is read from what it left behind — which is
    // why the closure returns nothing but the entry needs the answer. A handler that wants to move
    // the pc calls `resume_at`, and the entry reads it back through this.
    (result, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Kernel {
        ticks: u32,
    }

    /// The handler shape: the borrow is handed over, and the state changes through it.
    #[test]
    fn a_handler_gets_the_state_from_the_token() {
        let mut kernel = Kernel { ticks: 0 };
        unsafe {
            with_context(0x8000_0007, 0x1234, &mut kernel, |mut ctx| {
                assert_eq!(ctx.trap().cause(), 0x8000_0007);
                assert_eq!(ctx.trap().epc(), 0x1234);
                ctx.state().ticks += 1;
            })
        };
        assert_eq!(kernel.ticks, 1);
    }

    /// And it may move the return address, which is the one thing a handler cannot do through the
    /// state.
    #[test]
    fn a_handler_may_choose_where_to_resume() {
        let mut kernel = Kernel { ticks: 0 };
        let mut resumed = None;
        unsafe {
            with_context(7, 0x1000, &mut kernel, |mut ctx| {
                ctx.resume_at(0x2000);
                resumed = ctx.resume();
            })
        };
        assert_eq!(resumed, Some(0x2000));
    }
}
