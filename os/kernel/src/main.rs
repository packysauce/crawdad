//! The first kernel.
//!
//! No runtime, no HAL crates: `_start` is ours, the panic handler is ours, and the only things it
//! knows about the machine are the console port, the exit device and the clock domain its table
//! declares. Every address comes from the same table the RTL is generated from, so this file cannot
//! disagree with the bus about where anything lives.
//!
//! What it does now: two tasks on the core domain, run by `hal`'s scheduler. Both print three times
//! a millisecond apart, one after its print and the other before, so the two take turns on one
//! clock. The interleaving is the evidence that more than one task exists; the report at the end is
//! what the run cost — edges are the scheduler's clock (not hardware cycles: an edge with nothing
//! due is one counter step) and polls are the work, which is the number a deadline keeps small.

#![no_std]
#![no_main]

use core::arch::naked_asm;
use core::panic::PanicInfo;

use hal::schedule::{Scheduler, Task, Ticker};
use isa::asm::Body;
use isa::Xreg;
use soc::spec::domains::crawdad::Core;

/// Both addresses come from the machine table — the same one the RTL is generated from, so
/// the kernel cannot disagree with the bus about where anything lives.
const CONSOLE: *mut u8 = soc::READY.console as *mut u8;
const EXIT: *mut u8 = soc::READY.exit as *mut u8;

/// The domain the tasks run on. `Core` is the table's marker and its `CLOCK` carries the rate, so
/// the rate the scheduler measures time in is the rate the hardware is clocked at — the same two
/// facts `typed_domain!` builds `ClockDomain` from.
static CLOCK: hal::Clock = hal::Clock::new(Core::CLOCK.name, Core::CLOCK.hz());
static TICKER: Ticker<Core> = Ticker::new();

/// One slot per task, and one future per slot, for the life of the machine.
static GREET: Task = Task::new();
static BEAT: Task = Task::new();

fn put(byte: u8) {
    unsafe { core::ptr::write_volatile(CONSOLE, byte) }
}

fn puts(text: &str) {
    for byte in text.bytes() {
        put(byte);
    }
}

/// Print `n` in decimal. Ten lines rather than a formatter: the kernel has no allocator, and
/// `core::fmt` would be more code than the scheduler it is reporting on.
fn number(mut n: u32) {
    let mut digits = [0u8; 10];
    let mut at = digits.len();
    loop {
        at -= 1;
        digits[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    for &digit in &digits[at..] {
        put(digit);
    }
}

fn exit(code: u8) -> ! {
    unsafe { core::ptr::write_volatile(EXIT, code) };
    loop {
        core::hint::spin_loop();
    }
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

    let domain = CLOCK.branch();
    let scheduler = Scheduler::new(&domain, &TICKER);

    GREET
        .spawn(async {
            for _ in 0..3 {
                puts("Hi\n");
                TICKER.wait(1).await;
            }
        })
        .expect("one future per slot");
    BEAT.spawn(async {
        for _ in 0..3 {
            TICKER.wait(1).await;
            puts("beat\n");
        }
    })
    .expect("one future per slot");

    let run = scheduler.run(&[&GREET, &BEAT]);
    // Saturated rather than truncated: a run this machine cannot reach still prints a number that
    // is not quietly wrong.
    let edges = run.edges.min(u32::MAX as u64) as u32;
    let polls = run.polls.min(u32::MAX as u64) as u32;
    puts("ran ");
    number(edges);
    puts(" edges, ");
    number(polls);
    puts(" polls\n");
    exit(0)
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    puts("panic\n");
    exit(1)
}
