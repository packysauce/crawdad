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
    "    la sp, __stack_top",
    "    call {clear_bss}",
    "    call {main}",
    "1:  j 1b",           // `main` never returns; if it does, stop rather than run off the end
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
// Semihosting would be the machine-independent way to do both, and it does not work here: QEMU
// 11.1.4 on `-M virt` takes the `ebreak` as a breakpoint exception (cause 3) and traps to
// `mtvec`, which on bare metal is zero. `-cpu rv32,s=true` does not change it. So this image talks
// to the two devices `virt` does model, which is also what the kernel will need:
//
//   0x1000_0000  NS16550A UART — register 0 is the transmit byte, 5 is the line status
//   0x0010_0000  the SiFive test finisher — `0x5555` exits 0, `(code << 16) | 0x3333` exits `code`
//
// The UART is the same part as the `Hifive` machine's `Uart` in the table, so this is the first
// exercise of a real driver rather than a harness-specific channel.
// ---------------------------------------------------------------------------------------------

const UART_THR: *mut u8 = 0x1000_0000 as *mut u8;
const UART_LSR: *const u8 = 0x1000_0005 as *const u8;
const LSR_THR_EMPTY: u8 = 1 << 5;
const TEST_FINISHER: *mut u32 = 0x0010_0000 as *mut u32;

/// How long to wait for the transmitter before writing anyway: QEMU's UART is always ready, and a
/// real one that is not should hang visibly rather than silently drop the message.
const DRAIN_SPINS: u32 = 100_000;

fn write(text: &[u8]) {
    for &byte in text {
        let mut spins = 0;
        while spins < DRAIN_SPINS {
            if unsafe { core::ptr::read_volatile(UART_LSR) } & LSR_THR_EMPTY != 0 {
                break;
            }
            spins += 1;
        }
        unsafe { core::ptr::write_volatile(UART_THR, byte) };
    }
}

/// Leave QEMU with `code`, through the board's own finisher.
fn exit(code: u32) -> ! {
    let value = if code == 0 { 0x5555 } else { (code << 16) | 0x3333 };
    unsafe {
        core::ptr::write_volatile(TEST_FINISHER, value);
        core::arch::asm!("ebreak", options(noreturn));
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

    failures
}

#[no_mangle]
pub extern "C" fn main() -> ! {
    write(b"qemu-smoke: the image is running on the target\n");
    let failures = check();
    if failures == 0 {
        write(b"qemu-smoke: all cases held\n");
        exit(0)
    } else {
        write(b"qemu-smoke: cases failed\n");
        exit(failures)
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    // A panic is a failure of the image, not of a case, so it exits with its own code and says so.
    let _ = info;
    write(b"qemu-smoke: panicked\n");
    exit(101)
}
