//! The image's entry point and its cases: the machine table, the board's devices, and a trap.
//!
//! The point is the loop — `cargo test` → QEMU → a verdict — and the cases are the ones that need
//! a target: `const fn`s from the machine table, an MMIO console, a CLINT counter, and a timer
//! interrupt that has to arrive and be returned from without disturbing the interrupted code.

#![no_std]
#![no_main]

use core::panic::PanicInfo;

use hal::InputDevice as _;
use qemu_smoke::{board, trap};

use soc::machine::{cpu_fetch_align, cpu_word, declared_bus_width, declared_latencies, Pocket};

// `-bios none` drops us at the base of RAM with no stack pointer, no `.bss` clear and no runtime,
// so the entry point does what a `crt0` would. `_start` has its own section so the linker script
// can assert it landed at the base of RAM.
core::arch::global_asm!(
    ".section .text.entry",
    ".globl _start",
    "_start:",
    // `sifive_u` starts *every* hart at the reset vector, and two harts racing through one image
    // is two programs writing over each other's UART. Only the boot hart carries on; `virt`
    // starts one hart, so this is free there.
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

fn check() -> u32 {
    let mut failures = 0;

    if cpu_word::<Pocket>() != 32 {
        board::write(b"FAIL cpu_word is not 32\n");
        failures += 1;
    }
    // A *log2* count, not a byte count: 2 means a four-byte-aligned fetch. Pinned because it
    // reads like bytes and getting it wrong is silent.
    if cpu_fetch_align::<Pocket>() != 2 {
        board::write(b"FAIL cpu_fetch_align is not 2 (log2 of four bytes)\n");
        failures += 1;
    }
    if declared_bus_width::<Pocket>() != 32 {
        board::write(b"FAIL declared_bus_width is not 32\n");
        failures += 1;
    }
    // Devices answer on different cycles and the table says so: the RAMs register their read (1)
    // and MMIO answers in the cycle it is asked (0).
    let (low, high) = declared_latencies::<Pocket>();
    if low != 0 || high != 1 {
        board::write(b"FAIL declared_latencies is not (0, 1)\n");
        failures += 1;
    }

    // The counter the kernel's timer compares against has to be running.
    let first = board::mtime();
    let mut sink = first;
    for i in 0..1000u64 {
        sink = sink.wrapping_add(i);
    }
    if board::mtime() <= first || sink == u64::MAX {
        board::write(b"FAIL the CLINT mtime counter is not advancing\n");
        failures += 1;
    }

    failures
}

/// The timer, end to end: install the entry, arm the CLINT, and wait for ticks.
///
/// The value in `s1` is the point of the case. It is carried by a *callee-saved* register across
/// three interrupts; if the trap entry saves the registers in one order and restores them in
/// another — the classic way to get this wrong — the interrupted code sees a corrupted `s1` and
/// nothing else complains.
fn check_timer() -> u32 {
    trap::install();
    board::arm(board::TICK);
    let deadline = board::mtime().saturating_add(board::TICK * 200);

    // The loop does real work while it is interrupted, and checks the work afterwards. A trap
    // entry that saves the registers in one order and restores them in another does not fault —
    // it corrupts one register and the damage shows up wherever that value was going. A checksum
    // that comes out wrong is that damage, caught where it happened.
    let mut checksum: u64 = 0;
    let mut i: u64 = 0;
    while trap::ticks() < 3 && board::mtime() < deadline {
        i = i.wrapping_add(1);
        checksum = checksum.wrapping_add(i.wrapping_mul(2_654_435_761));
    }
    trap::shutdown();

    let mut failures = 0;
    if trap::ticks() < 3 {
        board::write(b"FAIL the machine timer did not tick three times\n");
        failures += 1;
    }
    if trap::last_cause() != trap::MACHINE_TIMER {
        board::write(b"FAIL the trap entry reported the wrong mcause\n");
        failures += 1;
    }
    if checksum != checksum_expected(i) {
        board::write(b"FAIL a register did not survive the trap\n");
        failures += 1;
    }
    failures
}

/// The same sum, computed the same way, with no interrupts in it.
fn checksum_expected(n: u64) -> u64 {
    let mut sum: u64 = 0;
    let mut i: u64 = 0;
    while i < n {
        i = i.wrapping_add(1);
        sum = sum.wrapping_add(i.wrapping_mul(2_654_435_761));
    }
    sum
}

#[no_mangle]
pub extern "C" fn main() -> ! {
    board::init();
    board::write(b"qemu-smoke: running on ");
    board::write(board::NAME);
    board::write(b"\n");

    // One read of the receive register: on a machine with a UART this touches `rxdata` and its
    // `EMPTY` flag, and on one with no input it is `NoInput`'s `None`. Either way the driver is
    // exercised rather than described — and neither answer is a failure, because a test that
    // requires a keystroke is a test that fails when nobody is watching.
    // Polled for a while rather than once, and through the `Computer` so the receiver is started.
    // A single poll would only ever see a byte that was already in the fifo — the SiFive UART drops
    // one that arrives while its receiver is off, and this image is past that point in microseconds.
    let machine = board::computer();
    let deadline = machine.now().saturating_add(2_000_000);
    let mut key = None;
    while key.is_none() && machine.now() < deadline {
        key = machine.read();
    }
    match key {
        Some(byte) => {
            board::write(b"  key waiting: ");
            board::putc(byte);
            board::write(b"\n");
        }
        None => board::write(b"  no key waiting\n"),
    }

    let failures = check() + check_timer();
    if failures == 0 {
        board::write(b"qemu-smoke: PASS\n");
    } else {
        board::write(b"qemu-smoke: FAIL ");
        board::putc(b'0' + failures as u8);
        board::write(b"\n");

    // One read of the receive register: on a machine with a UART this touches `rxdata` and its
    // `EMPTY` flag, and on one with no input it is `NoInput`'s `None`. Either way the driver is
    // exercised rather than described — and neither answer is a failure, because a test that
    // requires a keystroke is a test that fails when nobody is watching.
    // Polled for a while rather than once, and through the `Computer` so the receiver is started.
    // A single poll would only ever see a byte that was already in the fifo — the SiFive UART drops
    // one that arrives while its receiver is off, and this image is past that point in microseconds.
    let machine = board::computer();
    let deadline = machine.now().saturating_add(2_000_000);
    let mut key = None;
    while key.is_none() && machine.now() < deadline {
        key = machine.read();
    }
    match key {
        Some(byte) => {
            board::write(b"  key waiting: ");
            board::putc(byte);
            board::write(b"\n");
        }
        None => board::write(b"  no key waiting\n"),
    }
    }
    board::halt()
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    board::write(b"qemu-smoke: FAIL panic\n");
    board::halt()
}
