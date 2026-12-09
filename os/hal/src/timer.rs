//! The timer as a **behaviour**, not a register layout.
//!
//! Two machines put the counter and the compare in different places: the Pocket's timer has them
//! at 0 and 8 in a 16-byte window, and the FU540's CLINT has them at 0xbff8 and 0x4000 in 48 KiB.
//! The *shape* is the same — a 64-bit counter and a 64-bit compare, four 32-bit words on this bus —
//! so the seam is a trait over "read the counter" and "set the compare", with one type per layout.
//!
//! The carry discipline is the part that is not a layout: the counter is two halves and it moves
//! under you, so it is read high-low-high with a retry; the compare is written low-then-high so a
//! carry between the halves cannot fire a spurious interrupt.

use crate::mmio::{MmioWindow, ReadOnly, ReadWrite, WriteOnly};

/// A counter and a compare a machine provides.
pub trait Timer {
    /// Bytes the device's window must cover.
    const BYTES: usize;

    /// The counter, read without tearing across a low-word rollover.
    fn now(&self) -> u64;

    /// Set the compare. The interrupt stays pending until the counter passes it.
    fn set_compare(&self, value: u64);
}

/// A CLINT-shaped counter and compare register on a 32-bit bus.
pub struct TimerPort<'a> {
    window: MmioWindow<'a, ReadWrite>,
}

impl<'a> TimerPort<'a> {
    /// The two 64-bit registers, accessed as four aligned words.
    pub const BYTES: usize = 16;

    /// # Safety
    ///
    /// The window must exclusively map a CLINT-shaped timer for `'a`, with readable 32-bit
    /// counter words at offsets 0 and 4 and writable compare words at offsets 8 and 12.
    /// # Safety
    ///
    /// The window must map a timer of this shape — counter at 0 and 4, compare at 8 and 12 — and
    /// must remain mapped and exclusive for `'a`. `pub` for the same reason
    /// [`MmioWindow::from_address`] is: a machine lives outside this crate and is the only thing
    /// that knows where its timer is.
    pub const unsafe fn from_mmio(window: MmioWindow<'a, ReadWrite>) -> Self {
        Self { window }
    }

    fn read_word(&self, offset: usize) -> u32 {
        let register = unsafe { self.window.register::<u32, ReadOnly>(offset) }
            .expect("the bound timer port was validated");
        register.read()
    }

    fn write_word(&self, offset: usize, value: u32) {
        let mut register = unsafe { self.window.register::<u32, WriteOnly>(offset) }
            .expect("the bound timer port was validated");
        register.write(value);
    }

    /// Read a consistent counter across a low-word rollover.
    pub fn now(&self) -> u64 {
        loop {
            let high = self.read_word(4);
            let low = self.read_word(0);
            if high == self.read_word(4) {
                return (u64::from(high) << 32) | u64::from(low);
            }
        }
    }

    /// Set the compare without a transient early interrupt on a 32-bit bus.
    pub fn set_compare(&self, value: u64) {
        self.write_word(12, u32::MAX);
        self.write_word(8, value as u32);
        self.write_word(12, (value >> 32) as u32);
    }
}

/// The FU540's CLINT: the same two 64-bit registers, 16 KiB apart.
pub struct ClintTimer<'a> {
    window: MmioWindow<'a, ReadWrite>,
}

impl ClintTimer<'_> {
    /// The shared counter, one word in.
    pub const MTIME: usize = 0xbff8;
    /// Hart 0's compare.
    pub const MTIMECMP0: usize = 0x4000;
    /// Bytes the window needs: the counter is the last register and it is one word wide.
    pub const BYTES: usize = ClintTimer::MTIME + 8;
}

impl<'a> ClintTimer<'a> {
    /// The window must map the CLINT and remain mapped and exclusive for `'a`.
    pub const unsafe fn from_window(window: MmioWindow<'a, ReadWrite>) -> Self {
        Self { window }
    }

    fn read(&self, offset: usize) -> u32 {
        let register = unsafe { self.window.register::<u32, ReadOnly>(offset) }
            .expect("the bound timer port was validated");
        register.read()
    }

    fn write(&self, offset: usize, value: u32) {
        let mut register = unsafe { self.window.register::<u32, WriteOnly>(offset) }
            .expect("the bound timer port was validated");
        register.write(value);
    }
}

impl Timer for ClintTimer<'_> {
    const BYTES: usize = ClintTimer::BYTES;

    fn now(&self) -> u64 {
        loop {
            let high = self.read(Self::MTIME + 4);
            let low = self.read(Self::MTIME);
            if high == self.read(Self::MTIME + 4) {
                return (u64::from(high) << 32) | u64::from(low);
            }
        }
    }

    fn set_compare(&self, value: u64) {
        // Low half first: writing the high half first would let a carry land between the two and
        // arm a deadline that is one 2³² out.
        self.write(Self::MTIMECMP0, value as u32);
        self.write(Self::MTIMECMP0 + 4, (value >> 32) as u32);
    }
}

impl Timer for TimerPort<'_> {
    const BYTES: usize = TimerPort::BYTES;

    fn now(&self) -> u64 {
        TimerPort::now(self)
    }

    fn set_compare(&self, value: u64) {
        TimerPort::set_compare(self, value);
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use core::ptr::NonNull;

    /// The CLINT is 48 KiB, so the fake device is a static rather than a stack array.
    static mut CLINT: [u32; ClintTimer::BYTES / 4] = [0; ClintTimer::BYTES / 4];

    fn console_window() -> MmioWindow<'static, ReadWrite> {
        unsafe {
            MmioWindow::<ReadWrite>::from_raw_parts(
                NonNull::new(core::ptr::addr_of_mut!(CLINT) as *mut u8).unwrap(),
                ClintTimer::BYTES,
            )
            .expect("a static array is a valid window")
        }
    }

    #[test]
    fn the_clint_timer_reads_its_counter_and_writes_its_compare_low_half_first() {
        let timer = unsafe { ClintTimer::from_window(console_window()) };

        unsafe {
            core::ptr::addr_of_mut!(CLINT)
                .cast::<u32>()
                .add(ClintTimer::MTIME / 4)
                .write_volatile(0x1234_5678);
            core::ptr::addr_of_mut!(CLINT)
                .cast::<u32>()
                .add(ClintTimer::MTIME / 4 + 1)
                .write_volatile(0x9abc_def0);
        }
        assert_eq!(timer.now(), 0x9abc_def0_1234_5678);

        timer.set_compare(0x1122_3344_5566_7788);
        unsafe {
            let base = core::ptr::addr_of!(CLINT).cast::<u32>();
            assert_eq!(
                base.add(ClintTimer::MTIMECMP0 / 4).read_volatile(),
                0x5566_7788
            );
            assert_eq!(
                base.add(ClintTimer::MTIMECMP0 / 4 + 1).read_volatile(),
                0x1122_3344
            );
        }
    }
}
