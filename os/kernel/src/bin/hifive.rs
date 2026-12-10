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
//! Every address and every interrupt number comes from `soc::machine::Hifive`'s table — by
//! name, so a number written there twice cannot disagree with itself. Nothing here spells one.

#![no_std]
#![no_main]

use core::panic::PanicInfo;

use hal::system::ORDER_NAMES;
use hal::{
    ConsoleDevice, HartContext, InputDevice, IrqSource, Link, Msg, Plic, TimerDevice,
};

use soc::machine::{source_of, Hifive};

/// The PLIC's number for UART0, read out of the board's row by name — a controller source, not an
/// `mcause`, and not a number this file is allowed to spell. The name is the *capability*
/// (`console`), which is how the table keys every device; UART0 is the part.
///
/// It used to be `IrqSource::new(10)` here and `IrqSource::new(10)` in the row, which is worse than
/// one wrong number: the two agreed with each other, so a reviewer comparing them saw a match. The
/// FU540's UART0 is source 4 (from its device tree, and QEMU's `SIFIVE_U_UART0_IRQ`), and 10 is the
/// FU540's GPIO3.
const UART0: IrqSource = source_of::<Hifive>("console");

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
/// One trap entry, two causes, and the difference between them is the whole architecture:
/// `mcause` 7 is the timer, which the core raised itself; `mcause` 11 is "something external", and
/// the only way to find out *what* is to ask the controller. That is why this function has a branch
/// for the timer and a `claim` for everything else.
extern "C" fn on_trap(cause: usize, _epc: usize) {
    if cause == MACHINE_TIMER {
        // The handler is the *producer*: it does not count, it sends. If the ring is full the
        // message is dropped, which is the honest answer for an interrupt source — a producer that
        // blocked here would be a producer that cannot service its own interrupt.
        unsafe {
            let count = core::ptr::read_volatile(&raw const HEARTBEATS);
            core::ptr::write_volatile(&raw mut HEARTBEATS, count.wrapping_add(1));
        }
        let _ = TICKS.send(Tick(heartbeats()));
        arm();
        return;
    }
    if cause == MACHINE_EXTERNAL {
        external();
    }
}

/// Machine external: ask the controller, answer it, and let it interrupt again.
///
/// The `Claimed` token is why this cannot go wrong: it is not `Clone`, and `complete` consumes it,
/// so the source cannot be answered twice or left gated by an early return — which is what a
/// controller's own protocol says, enforced by the borrow checker instead of by care.
fn external() {
    // SAFETY: the table's region is the machine's controller, and this image owns the machine.
    let plic: Plic<'static> = unsafe { Hifive::plic() };
    let Some(claimed) = plic.claim(HartContext::MACHINE_HART0) else {
        // A spurious claim: nothing to answer.
        return;
    };
    if claimed.source() == UART0 {
        if let Some(byte) = machine().input.poll() {
            unsafe { core::ptr::write_volatile(&raw mut FROM_INTERRUPT, true) };
            let _ = KEYS.send(Key(byte));
        }
    }
    claimed.complete();
}

/// How many ticks the handler has produced.
static mut HEARTBEATS: u32 = 0;

/// Did a keystroke arrive as an *interrupt*? Written by the handler when it claims the UART's
/// source, read by the foreground to report which path the keyboard actually took — which is not a
/// detail: the two machines this OS runs on disagree, and a silent fallback would hide it.
static mut FROM_INTERRUPT: bool = false;

fn heartbeats() -> u32 {
    unsafe { core::ptr::read_volatile(&raw const HEARTBEATS) }
}

/// Did the keyboard arrive as an interrupt rather than a poll?
fn interrupted() -> bool {
    unsafe { core::ptr::read_volatile(&raw const FROM_INTERRUPT) }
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

/// `mstatus.MIE`, from the generated register table rather than typed.
const MSTATUS_MIE: usize = isa::csr::mstatus::MIE.mask(64) as usize;
// `mie`'s bits, from the CSR table — and the code table agrees with it, which
// `isa`'s `the_mie_bits_are_the_interrupt_codes` checks.
const MIE_MTIE: usize = isa::csr::mie::MTIE.mask(64) as usize;
/// Machine external: the door every controller source comes through.
const MIE_MEIE: usize = isa::csr::mie::MEIE.mask(64) as usize;

// The two causes this kernel takes, from the generated tables — `interrupt_cause` puts the interrupt
// bit where XLEN puts it, so the width is stated once instead of remembered.
const MACHINE_TIMER: usize = isa::interrupt_cause(isa::InterruptCode::MachineTimer, 64) as usize;
const MACHINE_EXTERNAL: usize = isa::interrupt_cause(isa::InterruptCode::MachineExternal, 64) as usize;

fn install() {
    unsafe {
        // The address the CSR wants. `trap_entry` is a naked function, so a plain `as usize` is the
        // address and the lint that complains is about *safe* function items — allowed here with
        // the reason, which is that a naked entry has no Rust body to call.
        #[allow(function_casts_as_integer)]
        let entry: usize = trap_entry as usize;
        core::arch::asm!("csrw mtvec, {t}", t = in(reg) entry);
        // Timer and external: the two this kernel takes. The external one is what makes the
        // keyboard an interrupt rather than a poll.
        core::arch::asm!("csrs mie, {b}", b = in(reg) MIE_MTIE | MIE_MEIE);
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

    // The keyboard becomes an interrupt: the UART raises, the controller routes it to `mcause` 11,
    // and the handler asks the controller which source it was. Both halves are needed — an enable
    // without a priority is silence (priority 0 means "never interrupt"), and a 16550-shaped part
    // without `rxen` never sees the byte at all.
    let plic: Plic<'static> = unsafe { Hifive::plic() };
    plic.set_priority(UART0, Plic::LOWEST_PRIORITY);
    plic.enable(HartContext::MACHINE_HART0, UART0);
    plic.set_threshold(HartContext::MACHINE_HART0, Plic::THRESHOLD_ALL);
    // `start()` first, and this is the third time it has mattered: the receiver is **off** at reset,
    // and a receiver that is off ignores the pin — so enabling the *interrupt* on a disabled
    // receiver is a machine that silently never types. Polling used to hide it, because `read()`
    // called `start()` for us; an interrupt path has to say it out loud.
    machine().input.start();
    machine().input.enable_receive_interrupt();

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
        // The timer is always an interrupt, and the keyboard is too: on `sifive_u` the UART's line
        // is wired to the controller (QEMU's `sifive_u.c` hands UART0's IRQ to
        // `SIFIVE_U_UART0_IRQ`), so with the right source number the interrupt path runs and this
        // loop never polls.
        //
        // It used to, and the reason is worth keeping: this file and the row both said source 10,
        // which is `virt`'s 16550 and the FU540's GPIO3. The UART asserted and the PLIC was
        // configured, and no source went pending — because the configured one was the wrong one.
        // The conclusion drawn at the time was that the model had a gap. The fallback stays for a
        // board that really does leave the line unconnected; the report says which path ran, so a
        // model that stops wiring it is visible rather than silent.
        //
        // The fallback only *produces*; the drain below is the one place a key is counted, so the
        // accounting cannot double-count a byte that came in this way.
        if ticks_seen >= 5 && keys_seen == 0 {
            if let Some(byte) = computer.read() {
                let _ = KEYS.send(Key(byte));
            }
        }
        if TICKS.recv().is_some() {
            ticks_seen += 1;
            let _ = WORK.send(Work(b'.'));
        }
        if let Some(Key(byte)) = KEYS.recv() {
            keys_seen += 1;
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
        print("graph ran on ");
        print(if interrupted() { "irq" } else { "poll" });
        print(", ");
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
