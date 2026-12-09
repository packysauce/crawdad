//! The board's console and its clock, per machine.

#[cfg(target_pointer_width = "32")]
mod imp {
    pub const NAME: &[u8] = b"virt (rv32, QEMU)";
    pub const CLINT_MTIME: *const u64 = 0x0200_BFF8 as *const u64;
    pub const CLINT_MTIMECMP: *mut u64 = 0x0200_4000 as *mut u64;

    const THR: *mut u8 = 0x1000_0000 as *mut u8;
    const LSR: *const u8 = 0x1000_0005 as *const u8;
    const LSR_THR_EMPTY: u8 = 1 << 5;

    /// Nothing to turn on before a 16550 will transmit.
    pub fn init() {}

    pub fn putc(byte: u8) {
        for _ in 0..100_000 {
            if unsafe { core::ptr::read_volatile(LSR) } & LSR_THR_EMPTY != 0 {
                break;
            }
        }
        unsafe { core::ptr::write_volatile(THR, byte) };
    }
}

#[cfg(target_pointer_width = "64")]
mod imp {
    pub const NAME: &[u8] = b"sifive_u (rv64, the HiFive Unleashed)";
    pub const CLINT_MTIME: *const u64 = 0x0200_BFF8 as *const u64;
    pub const CLINT_MTIMECMP: *mut u64 = 0x0200_4000 as *mut u64;

    // UART0 is 0x1001_0000. Not 0x1000_0000 (the PRCI) and not a 16550: `txdata` is word-wide
    // with bit 31 reading "fifo full", a byte read at offset 5 faults because the map has gaps,
    // and `txctrl`'s bit 0 is `txen` — which is 0 at reset, so a transmitter that is off accepts
    // bytes and drops them. All three cost a run of this test to find.
    const TXDATA: *mut u32 = 0x1001_0000 as *mut u32;
    const TXCTRL: *mut u32 = 0x1001_0008 as *mut u32;
    const TXDATA_FULL: u32 = 1 << 31;
    const TXCTRL_TXEN: u32 = 1 << 0;

    pub fn init() {
        unsafe { core::ptr::write_volatile(TXCTRL, TXCTRL_TXEN) };
    }

    pub fn putc(byte: u8) {
        for _ in 0..100_000 {
            if unsafe { core::ptr::read_volatile(TXDATA) } & TXDATA_FULL == 0 {
                break;
            }
        }
        unsafe { core::ptr::write_volatile(TXDATA, byte as u32) };
    }
}

pub use imp::{init, putc, CLINT_MTIMECMP, CLINT_MTIME, NAME};

/// How far apart the timer ticks. Not a wall-clock number: `mtime`'s rate is the board's, and the
/// test only needs ticks to arrive promptly, not to be any particular duration.
pub const TICK: u64 = 100_000;

pub fn write(text: &[u8]) {
    for &byte in text {
        putc(byte);
    }
}

pub fn mtime() -> u64 {
    unsafe { core::ptr::read_volatile(CLINT_MTIME) }
}

/// Arm the machine timer `ticks` of `mtime` from now. Writing `mtimecmp` is also what clears a
/// pending timer interrupt, so the handler does this once per tick.
pub fn arm(ticks: u64) {
    let next = mtime().saturating_add(ticks);
    unsafe { core::ptr::write_volatile(CLINT_MTIMECMP, next) };
}

/// Stop the timer: a deadline that can never arrive.
pub fn disarm() {
    unsafe { core::ptr::write_volatile(CLINT_MTIMECMP, u64::MAX) };
}

/// Stop the hart. The runner is what turns "it said PASS" into an exit status.
pub fn halt() -> ! {
    loop {
        unsafe { core::arch::asm!("wfi", options(nomem, nostack)) };
    }
}
