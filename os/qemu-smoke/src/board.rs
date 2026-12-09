//! The board this image runs on, read out of the machine table.
//!
//! Nothing here is an address. `QemuVirt::computer()` and `Hifive::computer()` build the parts from
//! their own tables, so this file decides *which machine* the target is and nothing else — and a
//! wrong part is a wrong table row, in one place, instead of a constant beside a comment that
//! contradicts it.
//!
//! (It was a constant beside a comment that contradicted it: `CLINT_MTIME = 0x0200_BFF8` sat
//! twenty lines from a `TimerPort`, whose counter is at offset 0. That is the bug the third board
//! exists to prevent.)

#[cfg(target_pointer_width = "32")]
mod machine {
    pub use soc::machine::QemuVirt as Board;
    pub const NAME: &[u8] = b"virt (rv32, QEMU)";
}

#[cfg(target_pointer_width = "64")]
mod machine {
    pub use soc::machine::Hifive as Board;
    pub const NAME: &[u8] = b"sifive_u (rv64, the HiFive Unleashed)";
}

pub use machine::{Board, NAME};

/// The machine, as a value of addresses — asked of the table, not restated here.
pub fn computer() -> hal::Computer<
    <Board as soc::Board>::Console,
    <Board as soc::Board>::Input,
    <Board as soc::Board>::Timer,
> {
    // SAFETY: the table's regions are the machine's, and the image owns the machine.
    unsafe { Board::computer() }
}

/// How far apart the timer ticks. Not a wall-clock number: `mtime`'s rate is the board's.
pub const TICK: u64 = 100_000;

/// One byte, for a caller that has one rather than a string.
pub fn putc(byte: u8) {
    use hal::ConsoleDevice as _;
    computer().console.putc(byte);
}

pub fn write(text: &[u8]) {
    use hal::ConsoleDevice as _;
    let machine = computer();
    for &byte in text {
        machine.console.putc(byte);
    }
}

/// Bring the console up. The SiFive UART needs `txen`; a byte console has nothing to do.
pub fn init() {
    use hal::ConsoleDevice as _;
    computer().console.start();
}

/// The counter, from the machine the caller is on.
pub fn mtime() -> u64 {
    use hal::TimerDevice as _;
    computer().timer.now()
}

/// Arm the timer `ticks` of `mtime` from now. Writing the compare is also what clears a pending
/// timer interrupt, so the handler does this once per tick.
pub fn arm(ticks: u64) {
    use hal::TimerDevice as _;
    let machine = computer();
    let now = machine.timer.now();
    machine.timer.set_compare(now.saturating_add(ticks));
}

/// A deadline that can never arrive.
pub fn disarm() {
    use hal::TimerDevice as _;
    computer().timer.set_compare(u64::MAX);
}

/// Stop the hart. The runner is what turns "it said PASS" into an exit status.
pub fn halt() -> ! {
    loop {
        unsafe { core::arch::asm!("wfi", options(nomem, nostack)) };
    }
}
