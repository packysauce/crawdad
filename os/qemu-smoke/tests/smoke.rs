//! One test image that runs on QEMU, so `cargo test` exercises the target instead of the host.
//!
//! The point is the loop, not the assertions: this is the smallest thing that proves
//! `cargo test` → QEMU → a verdict, with the pass/fail coming from the *image* rather than from
//! the host's linker. The assertions it carries are the ones that need a target: the machine
//! table's answers are `const fn`s, and a const that is wrong on the host can still be wrong when
//! the kernel is linked against it.
//!
//! Deliberately no `embedded-test`, no `probe-rs`, no `defmt`: the mechanism is Cargo's `runner`
//! key plus `harness = false`, and a smoke test should show the mechanism rather than a framework
//! built on top of it. Replacing this file with `embedded-test` later is a two-line change.

#![no_std]
#![no_main]

use core::panic::PanicInfo;

use soc::machine::{cpu_fetch_align, cpu_word, declared_bus_width, declared_latencies, Pocket};

// `-bios none` drops us at the base of RAM with no stack pointer, no `.bss` clear and no runtime,
// so the entry point does the three things a `crt0` would. `_start` goes in its own section so the
// linker script can assert it landed at 0x8000_0000.
core::arch::global_asm!(
    ".section .text.entry",
    ".globl _start",
    "_start:",
    // `sifive_u` starts *every* hart at the reset vector, and two harts racing through the same
    // image is two programs sharing one UART and one finisher. The boot hart is the only one that
    // carries on; the rest park here. `virt` starts one hart, so this is free there.
    "    csrr t0, mhartid",
    "    bnez t0, 2f",
    "    la sp, __stack_top",
    "    call {clear_bss}",
    "    call {main}",
    "1:  j 1b",           // `main` never returns; if it does, stop rather than run off the end
    "2:  j 2b",           // a parked hart
    clear_bss = sym clear_bss,
    main = sym main,
);

/// Zero `.bss`, which a bare image does not get for free.
unsafe extern "C" fn clear_bss() {
    extern "C" {
        static mut __bss_start: u8;
        static mut __bss_end: u8;
    }
    let mut p = core::ptr::addr_of_mut!(__bss_start);
    let end = core::ptr::addr_of!(__bss_end) as usize;
    while (p as usize) < end {
        core::ptr::write_volatile(p, 0);
        p = p.add(1);
    }
}

// ---------------------------------------------------------------------------------------------
// Saying something, and leaving.
//
// Neither board has a device that exits QEMU, so the verdict is a *line of text* and the runner
// reads it. That is the technique that also works on the physical HiFive, which has no finisher
// either — and it is one mechanism for both machines instead of two.
//
// The two UARTs are genuinely different parts, which is worth knowing before a HAL is written
// against the wrong one:
//
//   QEMU `virt`        NS16550A — THR at 0x0, LSR at 0x5, byte-wide, bit 5 "transmitter empty"
//   `sifive_u` (FU540) SiFive UART — TXDATA at 0x0, *word*-wide, bit 31 "fifo full", and a byte
//                      read at offset 5 faults because the register map has gaps there
//
// Semihosting would be the machine-independent way to do both and it does not work here: QEMU
// 11.1.4 takes the `ebreak` as a breakpoint exception (cause 3) and traps to `mtvec`, which on
// bare metal is zero. `-cpu rv32,s=true` does not change it.
// ---------------------------------------------------------------------------------------------

/// `sifive_u` starts *every* hart at the reset vector, so the image parks all but hart 0 — two
/// harts racing through one UART is two programs writing over each other. `virt` starts one, so
/// this costs nothing there. Written in the entry stub, before any Rust runs.
#[cfg(target_pointer_width = "32")]
mod board {
    pub const NAME: &[u8] = b"virt (rv32, QEMU)\n";
    pub const CLINT_MTIME: *const u64 = 0x0200_BFF8 as *const u64;

    /// Nothing to turn on before a 16550 will transmit.
    pub fn init() {}

    const THR: *mut u8 = 0x1000_0000 as *mut u8;
    const LSR: *const u8 = 0x1000_0005 as *const u8;
    const LSR_THR_EMPTY: u8 = 1 << 5;

    pub fn putc(byte: u8) {
        // Bounded: QEMU's UART is always ready, and a real one that is not should give up
        // visibly rather than spin for ever inside a test.
        for _ in 0..100_000 {
            if unsafe { core::ptr::read_volatile(LSR) } & LSR_THR_EMPTY != 0 {
                break;
            }
        }
        unsafe { core::ptr::write_volatile(THR, byte) };
    }
}

#[cfg(target_pointer_width = "64")]
mod board {
    pub const NAME: &[u8] = b"sifive_u (rv64, the HiFive Unleashed)\n";
    pub const CLINT_MTIME: *const u64 = 0x0200_BFF8 as *const u64;

    // UART0 is 0x1001_0000 — not 0x1000_0000, which is the PRCI, and not 0x1000_0005 either.
    // Both mistakes were made and both fault on load, which is how the map got read.
    const TXDATA: *mut u32 = 0x1001_0000 as *mut u32;
    const TXCTRL: *mut u32 = 0x1001_0008 as *mut u32;
    const TXDATA_FULL: u32 = 1 << 31;
    const TXCTRL_TXEN: u32 = 1 << 0;

    /// The SiFive UART's transmitter is **off** at reset: without `txen` the FIFO accepts bytes and
    /// drops them, which reads exactly like "the image never printed" and cost an hour. OpenSBI
    /// writes this register before its banner for the same reason.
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

fn write(text: &[u8]) {
    for &byte in text {
        board::putc(byte);
    }
}

/// Stop the hart. The runner is what turns "it said PASS" into an exit status.
fn halt() -> ! {
    loop {
        unsafe { core::arch::asm!("wfi", options(nomem, nostack)) };
    }
}

// ---------------------------------------------------------------------------------------------
// The assertions.
// ---------------------------------------------------------------------------------------------

/// Cases that have to hold wherever this image boots. Returning a count of failures rather than
/// panicking on the first one means a wrong table reports every wrong answer in a single run.
fn check() -> u32 {
    let mut failures = 0;

    // The CPU's own description, from the table rather than from a `cfg`.
    if cpu_word::<Pocket>() != 32 {
        write(b"FAIL cpu_word is not 32\n");
        failures += 1;
    }
    // `cpu_fetch_align` is a *log2* count, not a byte count: 2 means a four-byte-aligned fetch.
    // Worth pinning on the target because it reads like bytes and the mistake is silent.
    if cpu_fetch_align::<Pocket>() != 2 {
        write(b"FAIL cpu_fetch_align is not 2 (log2 of four bytes)\n");
        failures += 1;
    }

    // The widest port any region declares, which is the width the bus is built to.
    let width = declared_bus_width::<Pocket>();
    if width != 32 {
        write(b"FAIL declared_bus_width is not 32\n");
        failures += 1;
    }

    // Devices answer on different cycles and the table says so: the RAMs register their read (1)
    // and the MMIO devices answer in the cycle they are asked (0). A table that has lost that
    // difference is the bug `declared_latencies` exists to catch, and it is cheapest to catch here.
    let (low, high) = declared_latencies::<Pocket>();
    if low != 0 || high != 1 {
        write(b"FAIL declared_latencies is not (0, 1)\n");
        failures += 1;
    }

    // Something that is about *this image* rather than the table: the linker put `_start` at the
    // bottom of RAM and `__bss_end` above it, so the layout the script asserts is the layout that
    // ran. If this fails, the test is not testing what it says.
    extern "C" {
        static __bss_end: u8;
    }
    let bss_end = core::ptr::addr_of!(__bss_end) as usize;
    if bss_end < 0x8000_0000 {
        write(b"FAIL __bss_end is below the base of RAM\n");
        failures += 1;
    }

    // The counter the kernel's timer compares against has to be running. Two reads with work
    // between them: a CLINT that never ticks is the "timer never fires" bug, and it is far cheaper
    // to see here than in a scheduler.
    let first = unsafe { core::ptr::read_volatile(board::CLINT_MTIME) };
    let mut sink = first;
    for i in 0..1000u64 {
        sink = sink.wrapping_add(i);
    }
    let second = unsafe { core::ptr::read_volatile(board::CLINT_MTIME) };
    if second <= first || sink == u64::MAX {
        write(b"FAIL the CLINT mtime counter is not advancing\n");
        failures += 1;
    }

    failures
}

#[no_mangle]
pub extern "C" fn main() -> ! {
    board::init();
    write(b"qemu-smoke: running on ");
    write(board::NAME);
    let failures = check();
    if failures == 0 {
        write(b"qemu-smoke: PASS\n");
    } else {
        write(b"qemu-smoke: FAIL ");
        board::putc(b'0' + failures as u8);
        write(b"\n");
    }
    halt()
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    // A panic is a failure of the image, not of a case, so it exits with its own code and says so.
    let _ = info;
    write(b"qemu-smoke: FAIL panic\n");
    halt()
}
