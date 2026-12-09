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

use hal::system::ORDER_NAMES;
use hal::{ConsoleDevice, Link, Msg, TimerDevice};
use soc::machine::Hifive;

/// What the timer sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tick(pub u32);
impl Msg for Tick {}

/// What the keyboard sends: one byte a person typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key(pub u8);
impl Msg for Key {}

/// What the first stage forwards: a byte to put on the console.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Work(pub u8);
impl Msg for Work {}

/// The two rings the demo uses. `Link` is `!Clone`, so the halves below are the only way either end
/// is reached — one producer, one consumer, enforced by the type.
pub static TICKS: Link<Tick, 8> = Link::new();
/// The keyboard's ring: a **second producer** into `stage1`, which is a shape the graph says is
/// legal — one `Link` per edge, one reader each, so a node with two inputs needs no lock.
pub static KEYS: Link<Key, 8> = Link::new();
pub static WORK: Link<Work, 4> = Link::new();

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
    // The handler is the *producer*: it does not count, it sends. If the ring is full the message
    // is dropped, which is the honest answer for an interrupt source — a producer that blocked
    // here would be a producer that cannot service its own interrupt.
    unsafe {
        let count = core::ptr::read_volatile(&raw const HEARTBEATS);
        core::ptr::write_volatile(&raw mut HEARTBEATS, count.wrapping_add(1));
    }
    let _ = TICKS.send(Tick(heartbeats()));
    let _ = cause;
    arm();
}

/// How many ticks the handler has produced.
static mut HEARTBEATS: u32 = 0;

fn heartbeats() -> u32 {
    unsafe { core::ptr::read_volatile(&raw const HEARTBEATS) }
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
        // The address the CSR wants. `trap_entry` is a naked function, so a plain `as usize` is the
        // address and the lint that complains is about *safe* function items — allowed here with
        // the reason, which is that a naked entry has no Rust body to call.
        #[allow(function_casts_as_integer)]
        let entry: usize = trap_entry as usize;
        core::arch::asm!("csrw mtvec, {t}", t = in(reg) entry);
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

    // The two stages, and the proof that the graph is doing something: `stage1` drains **two**
    // rings — the timer's and the keyboard's — and puts work on a third; `stage2` drains that and
    // prints. No lock is taken anywhere, because each ring has one producer and one consumer, which
    // is what `Link` is and what the graph check refuses to let anyone break.
    let computer = machine();
    let mut ticks_seen = 0u32;
    let mut keys_seen = 0u32;
    let mut printed = 0u32;
    let mut echoed = 0u8;
    let start = computer.timer.now();

    loop {
        // The keyboard is a producer here rather than a stage, because polling the device is the
        // only thing that needs to know the device exists — everything downstream sees a byte.
        if let Some(byte) = computer.read() {
            if KEYS.send(Key(byte)).is_ok() {
                keys_seen += 1;
            }
        }
        if TICKS.recv().is_some() {
            ticks_seen += 1;
            let _ = WORK.send(Work(b'.'));
        }
        if let Some(Key(byte)) = KEYS.recv() {
            let _ = WORK.send(Work(byte));
            echoed = byte;
        }
        if let Some(Work(byte)) = WORK.recv() {
            printed += 1;
            computer.console.putc(byte);
        }
        // Bounded, and the bound matters: `mtime` runs at the board's rate, so this is a budget of
        // *time*, not of iterations. Forty ticks is eight seconds at 200k apiece on a 1 MHz counter
        // — generous for three ticks, and short enough that a missing keystroke is a reported
        // failure rather than a runner timeout. That distinction cost a debugging round: the first
        // version's deadline was longer than the runner's patience, so "no key arrived" looked
        // exactly like a hang.
        if (ticks_seen >= TICKS_WANTED && keys_seen >= 1)
            || computer.timer.now().saturating_sub(start) > TICK * 40
        {
            break;
        }
    }

    // Mask, so the count cannot move while it is being read, then report.
    unsafe { core::arch::asm!("csrc mstatus, {b}", b = in(reg) MSTATUS_MIE) };
    machine().timer.set_compare(u64::MAX);

    // The graph is `hal`'s, so the order it starts in is the order the compiler computed — and a
    // cycle in it would have been a build failure rather than a hang here.
    print("\nkernel: order ");
    for (at, name) in ORDER_NAMES.iter().enumerate() {
        if at > 0 {
            print(" -> ");
        }
        print(name);
    }
    print("\n");

    print("kernel: ");
    if ticks_seen >= TICKS_WANTED && keys_seen >= 1 && printed == ticks_seen + keys_seen {
        print("graph ran, ");
        print_count(printed);
        print(" work items, echoed '");
        computer.console.putc(echoed);
        print("'\n");
        print("kernel: halted\n");
        print("kernel: PASS\n");
    } else {
        print("FAIL graph ");
        print_count(ticks_seen);
        print(" ticks/");
        print_count(keys_seen);
        print(" keys/");
        print_count(printed);
        print(" printed\n");
    }
    halt()
}

/// Print a small count without an allocator or a formatting machinery.
fn print_count(mut n: u32) {
    if n == 0 {
        print("0");
        return;
    }
    let mut digits = [0u8; 10];
    let mut at = digits.len();
    while n > 0 {
        at -= 1;
        digits[at] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    for &digit in &digits[at..] {
        let machine = machine();
        machine.console.putc(digit);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    print("kernel: FAIL panic\n");
    halt()
}
