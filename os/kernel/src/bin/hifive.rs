//! The kernel on a machine that boots from RAM: the HiFive Unleashed, and QEMU's model of it.
//!
//! This is the *second* kernel image and it exists for one reason: the Pocket's kernel is RV32 and
//! screen-shaped, and neither of those is true of the board an operating system should be developed
//! on. So the parts do the work here — console, input, timer, and the trap entry — and this file is
//! the smallest thing that can be called a kernel: it prints, it takes timer interrupts through
//! `hal::trap_handling`, and it counts them.
//!
//! ```text
//! make qemu-kernel
//!   kernel: crawdad on sifive_u
//!   kernel: 3 ticks
//!   kernel: halted
//! ```
//!
//! Every address comes from `soc::machine::Hifive`'s table. Nothing here spells one.

#![no_std]
#![no_main]

use core::panic::PanicInfo;

use hal::{ConsoleDevice, TimerDevice};
use soc::machine::Hifive;

/// The machine, as a value of addresses, from its table.
fn machine() -> hal::Computer<
    <Hifive as soc::Board>::Console,
    <Hifive as soc::Board>::Input,
    <Hifive as soc::Board>::Timer,
> {
    // SAFETY: the table's regions are the machine's, and this image owns the machine.
    unsafe { Hifive::computer() }
}

fn print(text: &str) {
    let machine = machine();
    machine.console.start();
    for byte in text.bytes() {
        machine.console.putc(byte);
    }
}

/// Ticks the handler has counted. Written by the trap, read by the foreground.
static mut TICKS: u32 = 0;

/// How many ticks before the kernel stops: enough to prove the timer interrupts and returns.
const TICKS_WANTED: u32 = 3;

/// A tick. `mtime`'s rate is the board's, and the kernel does not care what it is — only that
/// the compare moves forward, which is what re-arms the interrupt.
const TICK: u64 = 200_000;

fn arm() {
    let machine = machine();
    machine.timer.set_compare(machine.timer.now().saturating_add(TICK));
}

/// The handler, given its state by the token. `&mut` here is derived, not assumed: a `Trap` can
/// only exist while the interrupted context is suspended.
extern "C" fn on_trap(cause: usize, _epc: usize) {
    // `mcause`'s interrupt bit is XLEN-wide — bit 63 here — and the machine timer is 7. The entry
    // does not filter on it (there is one trap entry and this kernel takes one kind of interrupt),
    // so the cause is only carried for a debugger to see.
    unsafe {
        let count = core::ptr::read_volatile(&raw const TICKS);
        core::ptr::write_volatile(&raw mut TICKS, count.wrapping_add(1));
    }
    let _ = cause;
    arm();
}

/// One trap entry, because RISC-V has one per privilege mode: save the frame, hand the cause to
/// Rust, restore, `mret`.
#[unsafe(naked)]
#[unsafe(link_section = ".text.trap")]
extern "C" fn trap_entry() -> ! {
    core::arch::naked_asm!(
        // Room for every integer register, one word each.
        "addi sp, sp, -{frame}",
        "sd ra,   8(sp)",
        "sd t0,  16(sp)",
        "sd t1,  24(sp)",
        "sd t2,  32(sp)",
        "sd a0,  40(sp)",
        "sd a1,  48(sp)",
        "sd a2,  56(sp)",
        "sd a3,  64(sp)",
        "sd a4,  72(sp)",
        "sd a5,  80(sp)",
        "sd a6,  88(sp)",
        "sd a7,  96(sp)",
        "sd t3, 104(sp)",
        "sd t4, 112(sp)",
        "sd t5, 120(sp)",
        "sd t6, 128(sp)",
        "csrr a0, mcause",
        "csrr a1, mepc",
        "call {handler}",
        "ld ra,   8(sp)",
        "ld t0,  16(sp)",
        "ld t1,  24(sp)",
        "ld t2,  32(sp)",
        "ld a0,  40(sp)",
        "ld a1,  48(sp)",
        "ld a2,  56(sp)",
        "ld a3,  64(sp)",
        "ld a4,  72(sp)",
        "ld a5,  80(sp)",
        "ld a6,  88(sp)",
        "ld a7,  96(sp)",
        "ld t3, 104(sp)",
        "ld t4, 112(sp)",
        "ld t5, 120(sp)",
        "ld t6, 128(sp)",
        "addi sp, sp, {frame}",
        "mret",
        frame = const 144,
        handler = sym on_trap,
    )
}

const MSTATUS_MIE: usize = 1 << 3;
const MIE_MTIE: usize = 1 << 7;

fn install() {
    unsafe {
        core::arch::asm!("csrw mtvec, {t}", t = in(reg) trap_entry as usize);
        core::arch::asm!("csrs mie, {b}", b = in(reg) MIE_MTIE);
        core::arch::asm!("csrs mstatus, {b}", b = in(reg) MSTATUS_MIE);
    }
}

fn halt() -> ! {
    loop {
        unsafe { core::arch::asm!("wfi", options(nomem, nostack)) };
    }
}

#[unsafe(naked)]
#[unsafe(link_section = ".text.entry")]
#[no_mangle]
extern "C" fn _start() -> ! {
    core::arch::naked_asm!(
        // `sifive_u` starts every hart at the reset vector; the boot hart is the only one that
        // carries on.
        "csrr t0, mhartid",
        "bnez t0, 2f",
        "la sp, __stack_top",
        // Zero `.bss`: a bare image gets nothing for free.
        "la t0, __bss_start",
        "la t1, __bss_end",
        "1:",
        "bgeu t0, t1, 3f",
        "sd zero, 0(t0)",
        "addi t0, t0, 8",
        "j 1b",
        "3:",
        "call {main}",
        "4: j 4b",
        "2: j 2b",
        main = sym kernel_main,
    )
}

#[no_mangle]
extern "C" fn kernel_main() -> ! {
    print("kernel: crawdad on sifive_u\n");

    install();
    arm();

    // Wait for the ticks the handler counts. A bounded wait, so a wedged timer prints a wrong
    // number rather than hanging the test runner.
    let start = machine().timer.now();
    loop {
        let ticks = unsafe { core::ptr::read_volatile(&raw const TICKS) };
        if ticks >= TICKS_WANTED || machine().timer.now().saturating_sub(start) > TICK * 200 {
            print("kernel: ");
            match ticks {
                0 => print("no"),
                1 => print("1"),
                _ => print(if ticks >= 3 { "3" } else { "2" }),
            }
            print(" ticks\n");
            break;
        }
    }

    // Mask, so the count cannot move while it is being read, then report and stop.
    unsafe { core::arch::asm!("csrc mstatus, {b}", b = in(reg) MSTATUS_MIE) };
    machine().timer.set_compare(u64::MAX);

    let ticks = unsafe { core::ptr::read_volatile(&raw const TICKS) };
    if ticks >= TICKS_WANTED {
        print("kernel: halted\n");
        print("kernel: PASS\n");
    } else {
        print("kernel: FAIL timer\n");
    }
    halt()
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    print("kernel: FAIL panic\n");
    halt()
}
