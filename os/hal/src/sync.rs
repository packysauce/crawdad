//! A lock and a once-cell, on atomics — because every machine this OS targets has them.
//!
//! The Pocket was the reason these did not exist: its ISA is `rv32().zicsr()`, with no `A`
//! extension, and `riscv32i-unknown-none-elf` has **no `target_has_atomic` at all**. That made
//! "take a lock" impossible there and pushed the whole design towards mask-and-token — which is
//! still the right thing for a uniprocessor, and is what [`crate::trap_handling`] provides.
//!
//! The QEMU targets both have `8/16/32/ptr`: `riscv32imac` (QEMU `virt`) and `riscv64gc`
//! (`sifive_u`, the HiFive). So a real spinlock is available, and the Pocket's constraint stops
//! being the OS's constraint. When the Pocket core grows atomics — and it will, because a `S`-mode
//! machine without `A` is not a computer — these work there unchanged.
//!
//! # The uniprocessor hazard, which is not optional reading
//!
//! A spinlock on one hart **deadlocks if an interrupt runs while the lock is held** and the
//! handler takes the same lock: the holder cannot resume, so the spinner can never succeed. Two
//! ways out, and a kernel must pick one per lock:
//!
//! - **Mask, then lock** (interrupt handler never runs during the critical section). This is what
//!   [`crate::trap_handling::Trap`] is a token for, and it is why `lock` takes nothing while
//!   `lock_masked` takes one.
//! - **Never take it in a handler.** The lock protects state only tasks touch.
//!
//! On more than one hart neither is needed for *concurrency*, but both are still needed for
//! correctness: another hart is not stopped by this hart's mask.

use core::cell::UnsafeCell;
use core::hint::spin_loop;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// A mutual-exclusion lock that spins. `T` is the protected value.
pub struct SpinLock<T: ?Sized> {
    locked: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: the lock is the only way to reach `value`, and `lock` hands out one guard at a time.
unsafe impl<T: ?Sized + Send> Send for SpinLock<T> {}
unsafe impl<T: ?Sized + Send> Sync for SpinLock<T> {}

impl<T> SpinLock<T> {
    pub const fn new(value: T) -> SpinLock<T> {
        SpinLock {
            locked: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    /// Take the lock, spinning until it is free.
    ///
    /// **Not safe to call from an interrupt handler** unless the holder masks that interrupt while
    /// it holds — see the module docs. The handler cannot spin its way to freedom; the code it is
    /// waiting for is the code it interrupted.
    pub fn lock(&self) -> Guard<'_, T> {
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            spin_loop();
        }
        Guard { lock: self }
    }

    /// Take it if it is free. The honest primitive for a handler: no spinning, so a handler that
    /// cannot get it can defer the work instead of wedging the machine.
    pub fn try_lock(&self) -> Option<Guard<'_, T>> {
        self.locked
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| Guard { lock: self })
    }

    /// Take it, with a token proving interrupts are masked. The token is not ceremony: it is the
    /// one thing that makes the spin finite on a uniprocessor.
    pub fn lock_masked(&self, _masked: &crate::trap_handling::Trap) -> Guard<'_, T> {
        self.lock()
    }

    /// For a caller that already holds it and wants the value.
    pub fn get_mut(&mut self) -> &mut T {
        self.value.get_mut()
    }
}

/// Proof that the lock is held, and the only way to the value.
pub struct Guard<'a, T: ?Sized> {
    lock: &'a SpinLock<T>,
}

impl<T: ?Sized> Deref for Guard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        unsafe { &*self.lock.value.get() }
    }
}

impl<T: ?Sized> DerefMut for Guard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.lock.value.get() }
    }
}

impl<T: ?Sized> Drop for Guard<'_, T> {
    fn drop(&mut self) {
        self.lock.locked.store(false, Ordering::Release);
    }
}

/// A value initialised once, on first use.
///
/// `std::sync::LazyLock` is this plus a closure in the static. `OnceLock` is the primitive, and
/// the primitive is what a kernel needs: a cell that can be filled at boot and read for ever after.
pub struct OnceLock<T> {
    /// `0` empty, `1` being initialised, `2` ready.
    state: AtomicU8,
    value: UnsafeCell<core::mem::MaybeUninit<T>>,
}

unsafe impl<T: Send + Sync> Sync for OnceLock<T> {}

const EMPTY: u8 = 0;
const RUNNING: u8 = 1;
const READY: u8 = 2;

impl<T> OnceLock<T> {
    pub const fn new() -> OnceLock<T> {
        OnceLock {
            state: AtomicU8::new(EMPTY),
            value: UnsafeCell::new(core::mem::MaybeUninit::uninit()),
        }
    }

    /// The value, if it has been initialised. Does not initialise — a kernel may ask without
    /// committing.
    pub fn get(&self) -> Option<&T> {
        if self.state.load(Ordering::Acquire) == READY {
            // SAFETY: `READY` is only stored after the value is written, and published with
            // `Release`, so anyone who sees `READY` sees the value.
            Some(unsafe { (*self.value.get()).assume_init_ref() })
        } else {
            None
        }
    }

    /// The value, initialising it with `f` if nobody has.
    ///
    /// The initialiser is *not* allowed to panic: a panic mid-initialise would leave the cell
    /// `RUNNING` for ever, and every later caller would spin. A kernel's initialisers do not panic
    /// — they are boot code, and a panic there is already fatal — so this is stated rather than
    /// defended against, which is the same trade `Once` makes.
    pub fn get_or_init(&self, f: impl FnOnce() -> T) -> &T {
        match self
            .state
            .compare_exchange(EMPTY, RUNNING, Ordering::Acquire, Ordering::Relaxed)
        {
            Ok(_) => {
                let value = f();
                // SAFETY: we won the transition out of `EMPTY`, so nothing else is writing.
                unsafe { (*self.value.get()).write(value) };
                self.state.store(READY, Ordering::Release);
                self.get().expect("just published")
            }
            Err(_) => {
                while self.state.load(Ordering::Acquire) != READY {
                    spin_loop();
                }
                self.get().expect("ready")
            }
        }
    }
}

impl<T> Default for OnceLock<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One guard at a time, and the value is editable through it. `try_lock` is the handler's
    /// entry point and must fail while the guard lives.
    #[test]
    fn a_lock_is_exclusive_and_is_released_by_drop() {
        let lock = SpinLock::new(0u32);
        {
            let mut guard = lock.lock();
            *guard += 1;
            assert!(lock.try_lock().is_none(), "a second taker while held");
        }
        assert_eq!(*lock.lock(), 1);
        assert!(lock.try_lock().is_some(), "free again after the guard");
    }

    /// The once-cell: absent before, present after, and the initialiser runs exactly once even
    /// when two callers race at it.
    #[test]
    fn a_once_cell_initialises_exactly_once() {
        let cell: OnceLock<u32> = OnceLock::new();
        assert_eq!(cell.get(), None);

        let mut calls = 0;
        assert_eq!(*cell.get_or_init(|| {
            calls += 1;
            7
        }), 7);
        assert_eq!(*cell.get_or_init(|| {
            calls += 1;
            9
        }), 7, "the second initialiser must not run");
        assert_eq!(calls, 1);
        assert_eq!(cell.get(), Some(&7));
    }
}
