//! The board, as `hal` parts, in a `static` the trap handler can reach.
//!
//! The parts are *addresses*: a `Computer` built by `from_address` holds no Rust memory, so one
//! may be made anywhere — in `main`, and again in a trap handler — and the hardware serialises
//! them. That is why this image can put one in a `static` without a lock, and why the handler takes
//! `&self`: a trap suspends the interrupted code, it does not stop being this core.

use hal::mmio::MmioWindow;
use hal::{
    ByteConsole, ClintTimer, Computer, ConsoleDevice, FifoConsole, InputDevice, NoInput,
    TimerDevice, UartInput,
};

#[cfg(target_pointer_width = "32")]
mod consts {
    pub const NAME: &[u8] = b"virt (rv32, QEMU)";
    pub const UART: usize = 0x1000_0000;
    pub const UART_BYTES: usize = 1;
    pub const CLINT: usize = 0x0200_0000;
    pub const CLINT_BYTES: usize = 0x1_0000;
}

#[cfg(target_pointer_width = "64")]
mod consts {
    pub const NAME: &[u8] = b"sifive_u (rv64, the HiFive Unleashed)";
    pub const UART: usize = 0x1001_0000;
    pub const UART_BYTES: usize = 0x20;
    pub const CLINT: usize = 0x0200_0000;
    pub const CLINT_BYTES: usize = 0xc000;
}

pub use consts::{CLINT, CLINT_BYTES, NAME, UART, UART_BYTES};

/// How far apart the timer ticks. Not a wall-clock number: `mtime`'s rate is the board's.
pub const TICK: u64 = 100_000;

#[cfg(target_pointer_width = "32")]
// The timer is a CLINT on *both* machines: QEMU's `virt` models the same aclint the FU540 has,
// with the counter at 0xbff8 and the compare at 0x4000. `TimerPort` — the Pocket's part, with
// those registers at 0 and 8 — reads a word that never changes here, which the counter check
// caught immediately rather than as a mysterious "the timer never fires" an hour later.
pub type ThisOne = Computer<ByteConsole<'static>, NoInput, ClintTimer<'static>>;
#[cfg(target_pointer_width = "64")]
pub type ThisOne = Computer<FifoConsole<'static>, UartInput<'static>, ClintTimer<'static>>;

/// The machine, as a value of addresses.
#[cfg(target_pointer_width = "32")]
pub const fn computer() -> ThisOne {
    unsafe {
        Computer {
            console: ByteConsole::from_window(MmioWindow::from_address(UART, UART_BYTES)),
            input: NoInput,
            timer: ClintTimer::from_window(MmioWindow::from_address(CLINT, CLINT_BYTES)),
            exit: None,
            irq_timer: 7,
        }
    }
}

#[cfg(target_pointer_width = "64")]
pub const fn computer() -> ThisOne {
    unsafe {
        Computer {
            // One region, two directions: the console and the input are the same UART.
            console: FifoConsole::from_window(MmioWindow::from_address(UART, UART_BYTES)),
            input: UartInput::from_window(MmioWindow::from_address(UART, UART_BYTES)),
            timer: ClintTimer::from_window(MmioWindow::from_address(CLINT, CLINT_BYTES)),
            exit: None,
            irq_timer: 7,
        }
    }
}

// There is no `static MACHINE`. A `Computer` built by `from_address` is a value of *addresses* and
// nothing else, so making one costs nothing and two of them are not two devices — which is why the
// trap handler builds its own rather than reaching for a shared one. Sharing would need `Sync` on
// types holding raw pointers, and the only thing that would buy is the ability to alias; the cone
// of soundness is smaller this way, not larger.

/// One byte, for a caller that has one rather than a string.
pub fn putc(byte: u8) {
    computer().console.putc(byte);
}

pub fn write(text: &[u8]) {
    let machine = computer();
    for &byte in text {
        machine.console.putc(byte);
    }
}

/// The counter, from the machine the caller is on.
pub fn mtime() -> u64 {
    computer().timer.now()
}

/// Arm the timer `ticks` of `mtime` from now. Writing the compare is also what clears a pending
/// timer interrupt, so the handler does this once per tick.
pub fn arm(ticks: u64) {
    let machine = computer();
    machine.timer.set_compare(machine.timer.now().saturating_add(ticks));
}

/// A deadline that can never arrive.
pub fn disarm() {
    computer().timer.set_compare(u64::MAX);
}

/// Stop the hart. The runner is what turns "it said PASS" into an exit status.
pub fn halt() -> ! {
    loop {
        unsafe { core::arch::asm!("wfi", options(nomem, nostack)) };
    }
}

/// Bring the console up. The SiFive UART needs `txen`; the byte console has nothing to do.
pub fn init() {
    computer().console.start();
}
