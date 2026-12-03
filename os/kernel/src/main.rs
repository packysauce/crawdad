//! The first kernel.
//!
//! No runtime: `_start` and the panic handler are ours, and the machine addresses come from the
//! screen, console, timer and exit devices in its table. Every address comes from the same table
//! the RTL is generated from, so this file cannot disagree with the bus about where anything lives.
//!
//! It installs a machine-mode timer trap, then runs two tasks on the core domain with `hal`'s
//! scheduler. Both print three times a millisecond apart, one after its print and the other
//! before, so the two take turns on one clock. A hardware timer heartbeat interrupts the kernel
//! while it waits to exit; the scheduler's reported edges remain logical ticks, not hardware cycles.

#![no_std]
#![no_main]

use core::arch::{asm, naked_asm};
use core::panic::PanicInfo;

use hal::schedule::{Scheduler, Task, Ticker};
use hal::Display;
use isa::asm::Body;
use isa::Xreg;
use soc::machine::domains::crawdad::Core;

/// The exit device, from the machine table — the same one the RTL is generated from, so the kernel
/// cannot disagree with the bus about where it lives.
const EXIT: *mut u8 = soc::READY.exit as *mut u8;
const TIMER: *mut u32 = soc::READY.timer as *mut u32;
const CONSOLE: *mut u8 = soc::READY.console as *mut u8;
const TIMER_IRQ_MASK: u32 = 1 << soc::READY.irq_timer;
const TIMER_IRQ_CAUSE: u32 = 0x8000_0000 | soc::READY.irq_timer;
const HEARTBEAT_HZ: u32 = 1_000;
const HEARTBEAT_CYCLES: u32 = if Core::CLOCK.hz() / HEARTBEAT_HZ == 0 {
    1
} else {
    Core::CLOCK.hz() / HEARTBEAT_HZ
};
const HEARTBEATS_BEFORE_EXIT: u32 = 3;
const HEARTBEAT_WAIT_CYCLES: u64 = HEARTBEAT_CYCLES as u64 * HEARTBEATS_BEFORE_EXIT as u64;

/// The domain the tasks run on. `Core` is the table's marker and its `CLOCK` carries the rate, so
/// the rate the scheduler measures time in is the rate the hardware is clocked at — the same two
/// facts `typed_domain!` builds `ClockDomain` from.
static CLOCK: hal::Clock = hal::Clock::new(Core::CLOCK.name, Core::CLOCK.hz());
static TICKER: Ticker<Core> = Ticker::new();

/// One slot per task, and one future per slot, for the life of the machine.
static GREET: Task = Task::new();
static BEAT: Task = Task::new();

/// The screen both tasks write on. A `static` rather than a value in `main` because a task's
/// future is `'static`: the screen has to outlive the scheduler that runs it, and two tasks that
/// shared a `&mut` would not compile — which is the borrow checker saying the interesting thing
/// about this kernel, that the cursor is contended.
static SCREEN: Display = Display::new(soc::READY);

// Written by the timer handler and taken by the foreground with interrupts disabled.
static mut PENDING_HEARTBEATS: u32 = 0;

fn exit(code: u8) -> ! {
    unsafe { core::ptr::write_volatile(EXIT, code) };
    loop {
        core::hint::spin_loop();
    }
}

/// x[n] is at byte offset `4 * n`; `mepc` follows the register array.
#[repr(C)]
struct TrapFrame {
    x: [u32; 32],
    mepc: u32,
}

const TRAP_STACK_SIZE: usize = (core::mem::size_of::<TrapFrame>() + 15) & !15;

fn read_mtime() -> u64 {
    loop {
        // SAFETY: TIMER is the machine-table address of the timer's volatile MMIO registers.
        let (high_before, low, high_after) = unsafe {
            (
                core::ptr::read_volatile(TIMER.add(1)),
                core::ptr::read_volatile(TIMER),
                core::ptr::read_volatile(TIMER.add(1)),
            )
        };
        if high_before == high_after {
            return (u64::from(high_after) << 32) | u64::from(low);
        }
    }
}

fn arm_timer() {
    let compare = read_mtime().wrapping_add(u64::from(HEARTBEAT_CYCLES));
    // SAFETY: mtimecmp is a 64-bit MMIO register on a 32-bit bus. Moving its high half out of
    // range before updating the low half avoids a transient compare against a partial deadline.
    unsafe {
        core::ptr::write_volatile(TIMER.add(3), u32::MAX);
        core::ptr::write_volatile(TIMER.add(2), compare as u32);
        core::ptr::write_volatile(TIMER.add(3), (compare >> 32) as u32);
    }
}

fn start_timer() -> u64 {
    arm_timer();
    // Install the vector and its source before opening the global machine interrupt gate.
    unsafe {
        asm!(
            "csrw mtvec, {vector}",
            vector = in(reg) trap_entry as usize,
            options(nostack),
        );
        asm!(
            "csrw mie, {mask}",
            mask = in(reg) TIMER_IRQ_MASK,
            options(nostack),
        );
        asm!("csrsi mstatus, 8", options(nostack));
    }
    read_mtime()
}

fn console_write(bytes: &[u8]) {
    for &byte in bytes {
        // SAFETY: the machine table binds CONSOLE to the byte-wide console port.
        unsafe { core::ptr::write_volatile(CONSOLE, byte) }
    }
}

fn flush_heartbeats() {
    let status: u32;
    // The handler cannot update the count between the read and reset.
    let pending = unsafe {
        asm!("csrrci {status}, mstatus, 8", status = out(reg) status, options(nostack));
        let pending = core::ptr::read_volatile(&raw const PENDING_HEARTBEATS);
        core::ptr::write_volatile(&raw mut PENDING_HEARTBEATS, 0);
        if status & 8 != 0 {
            asm!("csrsi mstatus, 8", options(nostack));
        }
        pending
    };
    for _ in 0..pending {
        console_write(b"tick\n");
    }
}

extern "C" fn timer_interrupt(_frame: &mut TrapFrame) {
    let cause: u32;
    // SAFETY: mcause is the machine-mode trap cause captured by hardware on entry.
    unsafe {
        asm!(
            "csrr {cause}, mcause",
            cause = out(reg) cause,
            options(nomem, nostack),
        );
    }
    if cause != TIMER_IRQ_CAUSE {
        console_write(b"unexpected trap\n");
        exit(1);
    }

    arm_timer();
    unsafe {
        let pending = core::ptr::read_volatile(&raw const PENDING_HEARTBEATS);
        core::ptr::write_volatile(&raw mut PENDING_HEARTBEATS, pending.saturating_add(1));
    }
}

/// Save every integer register and mepc on a 16-byte-aligned stack before entering Rust. The
/// machine trap already saves interrupt-enable state in mstatus; mret restores it on return.
#[unsafe(naked)]
#[unsafe(link_section = ".text.trap")]
extern "C" fn trap_entry() -> ! {
    naked_asm!(
        "addi sp, sp, -{stack_size}",
        "sw zero, 0(sp)",
        "sw ra, 4(sp)",
        "sw t0, 20(sp)",
        "addi t0, sp, {stack_size}",
        "sw t0, 8(sp)",
        "sw gp, 12(sp)",
        "sw tp, 16(sp)",
        "sw t1, 24(sp)",
        "sw t2, 28(sp)",
        "sw s0, 32(sp)",
        "sw s1, 36(sp)",
        "sw a0, 40(sp)",
        "sw a1, 44(sp)",
        "sw a2, 48(sp)",
        "sw a3, 52(sp)",
        "sw a4, 56(sp)",
        "sw a5, 60(sp)",
        "sw a6, 64(sp)",
        "sw a7, 68(sp)",
        "sw s2, 72(sp)",
        "sw s3, 76(sp)",
        "sw s4, 80(sp)",
        "sw s5, 84(sp)",
        "sw s6, 88(sp)",
        "sw s7, 92(sp)",
        "sw s8, 96(sp)",
        "sw s9, 100(sp)",
        "sw s10, 104(sp)",
        "sw s11, 108(sp)",
        "sw t3, 112(sp)",
        "sw t4, 116(sp)",
        "sw t5, 120(sp)",
        "sw t6, 124(sp)",
        "csrr t0, mepc",
        "sw t0, 128(sp)",
        "mv a0, sp",
        "call {handler}",
        "lw t0, 128(sp)",
        "csrw mepc, t0",
        "lw ra, 4(sp)",
        "lw gp, 12(sp)",
        "lw tp, 16(sp)",
        "lw t1, 24(sp)",
        "lw t2, 28(sp)",
        "lw s0, 32(sp)",
        "lw s1, 36(sp)",
        "lw a0, 40(sp)",
        "lw a1, 44(sp)",
        "lw a2, 48(sp)",
        "lw a3, 52(sp)",
        "lw a4, 56(sp)",
        "lw a5, 60(sp)",
        "lw a6, 64(sp)",
        "lw a7, 68(sp)",
        "lw s2, 72(sp)",
        "lw s3, 76(sp)",
        "lw s4, 80(sp)",
        "lw s5, 84(sp)",
        "lw s6, 88(sp)",
        "lw s7, 92(sp)",
        "lw s8, 96(sp)",
        "lw s9, 100(sp)",
        "lw s10, 104(sp)",
        "lw s11, 108(sp)",
        "lw t3, 112(sp)",
        "lw t4, 116(sp)",
        "lw t5, 120(sp)",
        "lw t6, 124(sp)",
        "lw t0, 20(sp)",
        "lw sp, 8(sp)",
        "mret",
        stack_size = const TRAP_STACK_SIZE,
        handler = sym timer_interrupt,
    )
}

unsafe extern "C" {
    static mut __bss_start: u8;
    static mut __bss_end: u8;
}

/// Zero `.bss` before anything reads a `static`.
///
/// Nothing else does it: the loader copies the image into BRAM and jumps, and an image ends at its
/// last non-zero byte. That did not matter while the kernel had no statics. The scheduler's slots
/// and the ticker live here and start out all zero, so this is the line between "works because
/// BRAM happens to start zeroed" and "works".
fn zero_bss() {
    // SAFETY: the linker script defines both symbols, and this runs before any `static` is read.
    unsafe {
        let mut at = &raw mut __bss_start;
        let end = &raw mut __bss_end;
        while at < end {
            core::ptr::write_volatile(at, 0);
            at = at.add(1);
        }
    }
}

/// The top of the machine's own memory: where the stack starts, from the table rather than here.
const STACK_TOP: u32 = soc::MEMORY0_BASE + soc::MEMORY0_SIZE;

/// The reset vector, as words from the ISA table: `sp` becomes the top of memory.
///
/// Two words because `li` of anything wider than twelve bits is `lui`+`addi`, and a stub that grew
/// or shrank with its constant would be a different stub. The origin is the machine's memory base,
/// which is where the image is loaded and therefore where these words run.
const ENTER: Body<2> = Body::at(soc::MEMORY0_BASE).li32(Xreg::SP, STACK_TOP);

/// Where the machine waits if the entry ever returns: a jump to itself, at the address right after
/// the tail call below.
const SPIN: Body<1> = Body::at(soc::MEMORY0_BASE + (ENTER.len() as u32 + 1) * 4).spin();

/// First in the image, at address 0, because the reset vector is address 0 and the linker script
/// puts `.text.entry` ahead of everything else the compiler emits.
///
/// Nothing has set `sp` when the machine starts, and every function that spills a register writes
/// through it — so the entry is *naked*: a normal function's prologue would use the stack this is
/// meant to set up.
///
/// The instructions are `isa::asm`'s words, not mnemonics. The branch is the exception and stays
/// assembly: it names `main`, whose address the linker chooses, and no table knows that yet.
#[unsafe(naked)]
#[no_mangle]
#[link_section = ".text.entry"]
pub extern "C" fn _start() -> ! {
    naked_asm!(
        ".word {enter_hi}",
        ".word {enter_lo}",
        "j {main}",
        ".word {spin}",
        enter_hi = const ENTER.word(0),
        enter_lo = const ENTER.word(1),
        spin = const SPIN.word(0),
        main = sym main,
    )
}

fn main() -> ! {
    zero_bss();
    SCREEN.clear();
    let timer_started = start_timer();

    let domain = CLOCK.branch();
    let scheduler = Scheduler::new(&domain, &TICKER);

    GREET
        .spawn(async {
            for _ in 0..3 {
                SCREEN.print("Hi\n");
                TICKER.wait(1).await;
            }
        })
        .expect("one future per slot");
    BEAT.spawn(async {
        for _ in 0..3 {
            TICKER.wait(1).await;
            SCREEN.print("beat\n");
        }
    })
    .expect("one future per slot");

    let run = scheduler.run(&[&GREET, &BEAT]);
    // Saturated rather than truncated: a run this machine cannot reach still prints a number that
    // is not quietly wrong.
    let edges = run.edges.min(u32::MAX as u64) as u32;
    let polls = run.polls.min(u32::MAX as u64) as u32;
    SCREEN.print("ran ");
    SCREEN.number(edges);
    SCREEN.print(" edges, ");
    SCREEN.number(polls);
    SCREEN.print(" polls\n");
    while read_mtime().wrapping_sub(timer_started) < HEARTBEAT_WAIT_CYCLES {
        flush_heartbeats();
    }
    flush_heartbeats();
    exit(0)
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    SCREEN.print("panic\n");
    exit(1)
}
