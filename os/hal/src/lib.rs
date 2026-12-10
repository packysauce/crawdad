#![cfg_attr(all(not(test), not(feature = "std")), no_std)]
//! The seam between a machine and the kernel.
//!
//! The kernel says what it needs; a machine says where it is. [`Hal`] is the half-built
//! thing only a machine can write into, and [`Soc`] is the sealed result — [`Hal::seal`]
//! refuses to produce one with a slot still empty. Both sides are `const fn`, so the whole
//! exchange happens at compile time and its completeness is a build error, not a boot error.
//!
//! The machine supplies addresses, bounds, and requested [`protection::Rights`] from its own
//! table. Requested rights are policy metadata only, not a grant of access or proof of
//! enforcement; MMIO windows separately carry the operations their typed handles allow.
//!
//! # Three layers, and which one this is
//!
//! 1. **The machine** — a table of regions, registers, ports and interrupts, and the *types* of
//!    the parts that answer there. Compile-time, `const`, no kernel code knows a register.
//! 2. **The driver** — one trait implementation per *part*: [`console::ByteConsole`] or
//!    [`console::FifoConsole`], [`TimerPort`] or [`ClintTimer`]. The machine names which.
//! 3. **The kernel's use** — the log, the scheduler tick, the screen. Written against the traits
//!    and unaware of which part it is on.
//!
//! This is deliberately *not* a device model, and the temptation to grow one has a nameable shape:
//! a `Device` trait with `probe`, `read`, `write` and `ioctl`, a registry matched at boot, and a
//! `compatible` string per part. None of those can appear here without changing what the machine
//! *is*, because:
//!
//! - **there is nothing to probe.** A machine is a `const` — [`crate::Soc`] is evaluated and
//!   sealed at compile time. The bitstream is fixed before the kernel exists, so a device that
//!   appeared at runtime would be a device the silicon does not have.
//! - **the table names capabilities, never parts.** A machine declares that it *provides a console*
//!   and then says which part does it, by naming a driver type. A table entry keyed
//!   `sifive,uart0` would satisfy no [`Need`], so [`Hal::seal`] refuses it: the line is enforced,
//!   not merely intended.
//! - **the kernel path allocates nothing and holds no trait objects.** Every port is built by a
//!   `const unsafe fn from_window`, so a driver has no place to keep a heap node or a vtable.
//!
//! # What this crate assumes about the machine
//!
//! A machine with **atomics**. [`sync`] is a spinlock and a once-cell built on `AtomicBool` and
//! `AtomicU8`, and the two targets the OS is developed against both have them: `riscv32imac`
//! (QEMU `virt`) and `riscv64gc` (the HiFive Unleashed). The Pocket is *not* one of them — its
//! ISA is `rv32().zicsr()`, with no `A`, and `riscv32i-unknown-none-elf` has no atomics at all —
//! so the FPGA core is a later, separate configuration rather than a constraint on the seam. When
//! it grows `A`, it gets [`sync`] for free.
//!
//! For the same reason the single-hart reasoning in [`trap_handling`] is about *interrupts*, not
//! about concurrency: [`Trap`] proves the interrupted context is suspended on this hart, which is
//! what makes `&mut` honest — and says nothing about another hart, which is [`sync`]'s job.
//!
//! What is allowed to grow is layer 2: another part, another trait implementation, another
//! `provides = "..."` on a machine. What is not is a *registry* — one trait held by another, or a
//! device that knows how to find a device.
//!
//! Two rules that follow, learned the hard way: **a trait stays about one device** (`Display` used
//! to own a `ConsolePort`, and unpicking that was the first slice of the second-machine work), and
//! **composition happens in the kernel, not here** — a screen that also logs is the kernel's
//! sentence to write, not `hal`'s.

use crate::protection::Rights;

/// What a kernel can ask a machine for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Need {
    Console,
    Display,
    Timer,
    Exit,
}

/// A device's claim on a [`Need`]. The machine wires by type, never by index:
/// `hal.region::<Console>(base, size, requested_rights)`.
pub trait Driver {
    const NEED: Need;
}

pub mod clock;
mod console;
pub mod display;
pub mod exit;
pub mod graph;
mod input;
mod link;
mod irq;
mod plic;
// Only on a machine with atomics. `riscv32i-unknown-none-elf` — the Pocket — has none at all, so
// this module does not exist there and nothing above it may be written as if it did. That is the
// whole of the "the OS targets machines with atomics" decision, expressed where the compiler can
// enforce it rather than in a document.
#[cfg(target_has_atomic = "8")]
mod sync;
mod trap_handling;
pub mod mmio;
pub mod protection;
pub mod schedule;
pub mod system;
pub mod timer;

pub use clock::{Clock, ClockDomain, Domain, Executor, Overrun};
pub use display::{ConsolePort, Display};
pub use console::{ByteConsole, Console as ConsoleDevice, FifoConsole};
pub use exit::ExitPort;
pub use isa::field::Field;
pub use input::{ButtonInput, Input as InputDevice, NoInput, Ns16550Input, UartInput};
pub use link::{Link, Msg};
pub use irq::{Cause, IrqSource};
pub use plic::{Claimed, HartContext, Plic};
#[cfg(target_has_atomic = "8")]
pub use sync::{Guard, OnceLock, SpinLock};
pub use trap_handling::{with_context, Context, Trap};
pub use mmio::{MmioError, MmioWindow, ReadOnly, ReadWrite, WriteOnly};
pub use schedule::{yield_now, Busy, Run, Scheduler, State, Task, Ticker, Wait, MAX_WAIT};
pub use timer::{ClintTimer, Timer as TimerDevice, TimerPort};

/// The device a [`Display`] draws on: the window a kernel's text layer lives in.
///
/// It is not [`Console`]: the console is a byte stream with no geometry, and a machine may have
/// one without the other. On this machine the display is the screen and the console is the log
/// beside it, and a `Display` writes both.
pub struct Screen;
pub struct Console;
pub struct Timer;
pub struct Exit;

impl Driver for Screen {
    const NEED: Need = Need::Display;
}

impl Driver for Console {
    const NEED: Need = Need::Console;
}

impl Driver for Timer {
    const NEED: Need = Need::Timer;
}

impl Driver for Exit {
    const NEED: Need = Need::Exit;
}

/// A device's machine-table region: address, bounds, and its requested rights.
///
/// # Here be page tables
///
/// The address is **physical and directly addressable** — the core puts it on the bus. On a machine
/// with paging that is only true while the region is identity-mapped, and a driver built from this
/// would be touching a physical address the kernel believes is virtual. See `soc::machine::Region`.
///
/// `requested` is policy metadata only. It does not grant MMIO access or prove that a protection
/// backend installed or enforced these rights.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Region {
    pub base: usize,
    pub size: usize,
    pub requested: Rights,
}

/// Where a device is and which interrupt it raises.
#[derive(Clone, Copy)]
pub struct Bind {
    region: Option<Region>,
    irq: Option<u32>,
}

impl Bind {
    const EMPTY: Bind = Bind {
        region: None,
        irq: None,
    };

    pub const fn region(mut self, region: Region) -> Bind {
        self.region = Some(region);
        self
    }

    pub const fn irq(mut self, code: u32) -> Bind {
        self.irq = Some(code);
        self
    }
}

/// What a machine fills. The kernel cannot fill it: every field is private and the only
/// ways in are the const fns below.
#[derive(Clone, Copy)]
pub struct Hal {
    console: Bind,
    display: Bind,
    timer: Bind,
    exit: Bind,
}

impl Hal {
    pub const fn new() -> Hal {
        Hal {
            console: Bind::EMPTY,
            display: Bind::EMPTY,
            timer: Bind::EMPTY,
            exit: Bind::EMPTY,
        }
    }
    /// Bind a bounded machine region and retain its requested rights separately from access
    /// permissions granted by MMIO handles.
    pub const fn region<D: Driver>(
        &mut self,
        base: usize,
        size: usize,
        requested: Rights,
    ) {
        let region = Region {
            base,
            size,
            requested,
        };
        match D::NEED {
            Need::Console => self.console = self.console.region(region),
            Need::Display => self.display = self.display.region(region),
            Need::Timer => self.timer = self.timer.region(region),
            Need::Exit => self.exit = self.exit.region(region),
        }
    }

    /// Bind an interrupt to the device that raises it.
    pub const fn irq<D: Driver>(&mut self, code: u32) {
        match D::NEED {
            Need::Console => self.console = self.console.irq(code),
            Need::Display => self.display = self.display.irq(code),
            Need::Timer => self.timer = self.timer.irq(code),
            Need::Exit => self.exit = self.exit.irq(code),
        }
    }

    /// Refuse to hand the kernel a platform with a hole in it.
    pub const fn seal(self) -> Soc {
        assert!(self.console.region.is_some(), "the machine has no console");
        assert!(self.display.region.is_some(), "the machine has no screen");
        assert!(self.timer.region.is_some(), "the machine has no timer");
        assert!(
            self.timer.irq.is_some(),
            "the machine has no timer interrupt"
        );
        // A machine need not have an exit device. The HiFive Unleashed has none — there is no
        // halt register on the board and none in the emulator — and inventing one would be the
        // abstraction lying. A kernel on a machine with no exit halts where it would have exited.
        let console = self.console.region.unwrap();
        let display = self.display.region.unwrap();
        let timer = self.timer.region.unwrap();
        assert!(
            console.base != 0 && console.base.checked_add(console.size).is_some(),
            "the console region has an invalid address range"
        );
        assert!(
            display.base != 0 && display.base.checked_add(display.size).is_some(),
            "the screen region has an invalid address range"
        );
        assert!(
            timer.base != 0 && timer.base.checked_add(timer.size).is_some(),
            "the timer region has an invalid address range"
        );
        if let Some(exit) = self.exit.region {
            assert!(
                exit.base != 0 && exit.base.checked_add(exit.size).is_some(),
                "the exit region has an invalid address range"
            );
            assert!(exit.size > 0, "the exit region is empty");
            assert!(
                exit.requested.write,
                "the exit device's requested policy does not allow writes"
            );
        }
        assert!(console.size > 0, "the console region is empty");
        assert!(
            display.size >= Display::BYTES as usize,
            "the screen window is smaller than the text layer"
        );
        assert!(
            display.base.is_multiple_of(core::mem::align_of::<u32>()),
            "the screen window is not word-aligned"
        );
        assert!(timer.size >= TimerPort::BYTES, "the timer window is too small");
        assert!(
            timer.base.is_multiple_of(core::mem::align_of::<u32>()),
            "the timer window is not word-aligned"
        );
        assert!(
            console.requested.write,
            "the console's requested policy does not allow writes"
        );
        assert!(
            display.requested.write,
            "the screen's requested policy does not allow writes"
        );
        assert!(
            timer.requested.read,
            "the timer's requested policy does not allow reads"
        );
        assert!(
            timer.requested.write,
            "the timer's requested policy does not allow writes"
        );

        Soc {
            console,
            display,
            timer,
            irq_timer: self.timer.irq.unwrap(),
            exit: self.exit.region,
        }
    }
}

impl Default for Hal {
    fn default() -> Self {
        Self::new()
    }
}

/// What the kernel gets: every need filled.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Soc {
    pub console: Region,
    pub display: Region,
    pub timer: Region,
    pub irq_timer: u32,
    /// `None` on a machine with no halt device — the HiFive Unleashed has none. The kernel halts
    /// instead, which on that board is the same thing to everything outside it.
    pub exit: Option<Region>,
}

/// A primitive computer: the parts a kernel can actually use, together.
///
/// This is the thing the whole seam is for. Before it, every driver was reachable only through
/// `Soc` — a struct of *addresses*, which is what a machine knows and not what a kernel wants. A
/// `Computer` is the other side: a console it can write to, an input it can poll, a timer it can
/// read and arm, and a screen, with no address in sight.
///
/// It is built by the **machine**, in a `const fn`, because the machine is the only thing that
/// knows where its parts are. That is also why there is no constructor here: a `Computer` cannot
/// be assembled from nothing, only from a machine's own table.
pub struct Computer<C: ConsoleDevice, I: InputDevice, T: TimerDevice> {
    pub console: C,
    pub input: I,
    pub timer: T,
    /// `None` on a machine with no halt device.
    pub exit: Option<ExitPort<'static>>,
    /// The machine's timer interrupt, as `mcause` reports it.
    pub irq_timer: u32,
}

// SAFETY: every method is a volatile access to a device address, on one hart. There is no Rust
// memory inside — an `MmioWindow` built by `from_address` is an *address*, not a borrow, and the
// hardware serialises the accesses. That is also why an interrupt may look at one: a trap does not
// stop being a trap of *this* core.
//
// A `Display` deliberately does not live here. It has a cursor — real mutable state — and a handler
// that printed through one while the interrupted code was mid-print would interleave two lines and
// clobber the cursor. Sharing an address is free; sharing a cursor is not.
unsafe impl<C, I, T> Sync for Computer<C, I, T>
where
    C: ConsoleDevice + Sync,
    I: InputDevice + Sync,
    T: TimerDevice + Sync,
{
}

impl<C: ConsoleDevice, I: InputDevice, T: TimerDevice> Computer<C, I, T> {
    /// Write a string to the console, starting it if the part needs that.
    pub fn print(&self, text: &str) {
        self.console.start();
        for byte in text.bytes() {
            self.console.putc(byte);
        }
    }

    /// One byte a person produced, if there is one waiting.
    ///
    /// Starting the input here rather than once at boot is deliberate: a receiver that is off
    /// reports an empty fifo for ever, and that is the bug this call makes impossible.
    pub fn read(&self) -> Option<u8> {
        self.input.start();
        self.input.poll()
    }

    /// The counter, and a deadline against it.
    pub fn now(&self) -> u64 {
        self.timer.now()
    }

    pub fn arm(&self, at: u64) {
        self.timer.set_compare(at);
    }
}

/// A running platform's typed device consumers.
pub struct MappedPlatform<'a> {
    pub display: Display<'a>,
    pub timer: TimerPort<'a>,
    pub exit: Option<ExitPort<'a>>,
    /// The table's timer interrupt code, unchanged by MMIO binding.
    pub irq_timer: u32,
}

impl Soc {
    /// Turn the machine's descriptors into the kernel's typed device consumers.
    ///
    /// Safe code cannot turn arbitrary addresses into device handles:
    ///
    /// ```compile_fail
    /// use hal::protection::Rights;
    /// use hal::{Region, Soc};
    ///
    /// let device = Region {
    ///     base: 0x1000,
    ///     size: 0x1000,
    ///     requested: Rights::new(false, true, false),
    /// };
    /// let platform = Soc {
    ///     console: device,
    ///     display: device,
    ///     timer: device,
    ///     irq_timer: 7,
    ///     exit: Some(device),
    /// };
    /// platform.map();
    /// ```
    ///
    /// # Safety
    ///
    /// Each region must be a live mapping of its declared device for the machine's lifetime and
    /// valid for volatile access under the target's MMIO model. The display region must be at
    /// least `Display::BYTES` long and word-aligned; the console and exit regions must each be at
    /// least one byte long. The timer must be word-aligned and at least `TimerPort::BYTES` long.
    /// No conflicting CPU-side access may occur while the returned consumers
    /// exist. The console and exit regions must implement one-byte write ports at offset zero;
    /// the display region must permit byte and aligned word writes throughout the text layer.
    /// The timer must implement the counter and compare registers documented on `TimerPort`.
    /// `requested` rights are retained as machine intent only: this function does not install or
    /// imply hardware protection.
    pub const unsafe fn map(&self) -> MappedPlatform<'static> {
        let console = unsafe { MmioWindow::<WriteOnly>::from_address(self.console.base, self.console.size) }
            ;
        let display_window = unsafe { MmioWindow::<WriteOnly>::from_address(self.display.base, self.display.size) }
            ;
        // `Option::map` is not const, so the absence is handled the long way.
        let exit = match self.exit {
            Some(exit) => {
                let window = unsafe { MmioWindow::<WriteOnly>::from_address(exit.base, exit.size) }
                    ;
                Some(unsafe { ExitPort::from_mmio(window) })
            }
            None => None,
        };
        let timer_window = unsafe { MmioWindow::<ReadWrite>::from_address(self.timer.base, self.timer.size) }
            ;
        let display = unsafe { Display::from_mmio(display_window, Some(console)) };
        let timer = unsafe { TimerPort::from_mmio(timer_window) };
        MappedPlatform {
            display,
            timer,
            exit,
            irq_timer: self.irq_timer,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(align(4))]
    struct TestScreen([u8; Display::BYTES as usize]);

    static mut PIXELS: TestScreen = TestScreen([0; Display::BYTES as usize]);
    static mut CONSOLE: [u8; 1] = [0];
    static mut EXIT: [u8; 1] = [0];
    static mut TIMER: [u32; 4] = [0; 4];

    #[test]
    fn mapped_devices_use_the_bound_windows_and_keep_timer_irq() {
        let (pixels, console, exit, timer) = unsafe {
            (
                core::ptr::addr_of_mut!(PIXELS.0).cast::<u8>(),
                core::ptr::addr_of_mut!(CONSOLE).cast::<u8>(),
                core::ptr::addr_of_mut!(EXIT).cast::<u8>(),
                core::ptr::addr_of_mut!(TIMER).cast::<u32>(),
            )
        };
        let mut hal = Hal::new();
        hal.region::<Console>(
            console as usize,
            1,
            Rights::new(false, true, false),
        );
        hal.region::<Screen>(
            pixels as usize,
            Display::BYTES as usize,
            Rights::new(false, true, false),
        );
        hal.region::<Timer>(timer as usize, TimerPort::BYTES, Rights::new(true, true, false));
        hal.irq::<Timer>(7);
        hal.region::<Exit>(exit as usize, 1, Rights::new(false, true, false));

        {
            // SAFETY: the buffers stay live and exclusive until the mapped platform is dropped.
            unsafe {
                core::ptr::write_volatile(timer, 0x1234_5678);
                core::ptr::write_volatile(timer.add(1), 0x9abc_def0);
            }
            let platform = unsafe { hal.seal().map() };
            assert!(platform.display.console().is_some());
            platform.display.console().unwrap().write(b'!');
            platform.display.clear();
            platform.display.print("T\n");
            platform.exit.expect("this machine has an exit device").write(0x5a);
            assert_eq!(platform.timer.now(), 0x9abc_def0_1234_5678);
            platform.timer.set_compare(0x1122_3344_5566_7788);
            assert_eq!(platform.irq_timer, 7);
        }

        let (first_pixel, console_byte, exit_byte) = unsafe {
            (
                core::ptr::read_volatile(pixels),
                core::ptr::read_volatile(console),
                core::ptr::read_volatile(exit),
            )
        };
        assert_ne!(first_pixel, 0);
        assert_eq!(console_byte, b'\n');
        assert_eq!(exit_byte, 0x5a);
        assert_eq!(unsafe { core::ptr::read_volatile(timer.add(2)) }, 0x5566_7788);
        assert_eq!(unsafe { core::ptr::read_volatile(timer.add(3)) }, 0x1122_3344);
    }

    const COMPLETE: Hal = {
        let mut hal = Hal::new();
        hal.region::<Console>(
            0x8000_0000,
            0x1000,
            Rights::new(false, true, false),
        );
        hal.region::<Screen>(
            0x8000_2000,
            0x2000,
            Rights::new(false, true, false),
        );
        hal.region::<Timer>(0x8004_0000, 0x1000, Rights::new(true, true, false));
        hal.irq::<Timer>(7);
        hal.region::<Exit>(
            0x8000_1000,
            0x1000,
            Rights::new(false, true, false),
        );
        hal
    };

    #[test]
    fn sealing_fills_the_platform() {
        let platform = COMPLETE.seal();
        assert_eq!(
            platform,
            Soc {
                console: Region {
                    base: 0x8000_0000,
                    size: 0x1000,
                    requested: Rights::new(false, true, false),
                },
                display: Region {
                    base: 0x8000_2000,
                    size: 0x2000,
                    requested: Rights::new(false, true, false),
                },
                timer: Region {
                    base: 0x8004_0000,
                    size: 0x1000,
                    requested: Rights::new(true, true, false),
                },
                irq_timer: 7,
                exit: Some(Region {
                    base: 0x8000_1000,
                    size: 0x1000,
                    requested: Rights::new(false, true, false),
                }),
            }
        );
    }

    #[test]
    fn the_same_wiring_works_in_a_const() {
        const PLATFORM: Soc = COMPLETE.seal();
        assert_eq!(PLATFORM.console.base, 0x8000_0000);
    }

    #[test]
    #[should_panic(expected = "timer window is too small")]
    fn refuses_a_short_timer_window() {
        let mut hal = COMPLETE;
        hal.region::<Timer>(0x8004_0000, 12, Rights::new(true, true, false));
        hal.seal();
    }

    #[test]
    #[should_panic(expected = "timer window is not word-aligned")]
    fn refuses_an_unaligned_timer_window() {
        let mut hal = COMPLETE;
        hal.region::<Timer>(0x8004_0001, 16, Rights::new(true, true, false));
        hal.seal();
    }

    #[test]
    #[should_panic(expected = "timer's requested policy does not allow reads")]
    fn refuses_a_timer_without_requested_read_access() {
        let mut hal = COMPLETE;
        hal.region::<Timer>(0x8004_0000, 0x1000, Rights::new(false, true, false));
        hal.seal();
    }

    #[test]
    #[should_panic(expected = "timer's requested policy does not allow writes")]
    fn refuses_a_timer_without_requested_write_access() {
        let mut hal = COMPLETE;
        hal.region::<Timer>(0x8004_0000, 0x1000, Rights::new(true, false, false));
        hal.seal();
    }

    #[test]
    #[should_panic(expected = "timer's requested policy does not allow reads")]
    fn refuses_an_inaccessible_timer() {
        let mut hal = COMPLETE;
        hal.region::<Timer>(0x8004_0000, 0x1000, Rights::new(false, false, false));
        hal.seal();
    }

    #[test]
    fn drivers_touch_only_their_own_slot() {
        let mut hal = Hal::new();
        hal.region::<Timer>(0x2000, 0x1000, Rights::new(true, true, false));
        hal.irq::<Timer>(3);
        hal.region::<Console>(0x1000, 0x1000, Rights::new(false, true, false));
        hal.region::<Screen>(0x4000, 0x2000, Rights::new(false, true, false));
        hal.region::<Exit>(0x3000, 0x1000, Rights::new(false, true, false));
        let platform = hal.seal();
        assert_eq!(platform.console.base, 0x1000);
        assert_eq!(platform.display.base, 0x4000);
        assert_eq!(platform.timer.base, 0x2000);
        assert_eq!(platform.irq_timer, 3);
    }

    #[test]
    #[should_panic(expected = "no console")]
    fn refuses_a_machine_without_a_console() {
        let mut hal = Hal::new();
        hal.region::<Screen>(
            0x8000_2000,
            0x2000,
            Rights::new(false, true, false),
        );
        hal.region::<Timer>(0x8004_0000, 0x1000, Rights::new(true, true, false));
        hal.irq::<Timer>(7);
        hal.seal();
    }

    #[test]
    #[should_panic(expected = "no screen")]
    fn refuses_a_machine_without_a_screen() {
        let mut hal = Hal::new();
        hal.region::<Console>(
            0x8000_0000,
            0x1000,
            Rights::new(false, true, false),
        );
        hal.region::<Timer>(0x8004_0000, 0x1000, Rights::new(true, true, false));
        hal.irq::<Timer>(7);
        hal.region::<Exit>(
            0x8000_1000,
            0x1000,
            Rights::new(false, true, false),
        );
        hal.seal();
    }

    #[test]
    #[should_panic(expected = "no timer interrupt")]
    fn refuses_a_timer_without_an_interrupt() {
        let mut hal = Hal::new();
        hal.region::<Console>(
            0x8000_0000,
            0x1000,
            Rights::new(false, true, false),
        );
        hal.region::<Screen>(
            0x8000_2000,
            0x2000,
            Rights::new(false, true, false),
        );
        hal.region::<Timer>(0x8004_0000, 0x1000, Rights::new(true, true, false));
        hal.seal();
    }

    #[test]
    #[should_panic(expected = "the console's requested policy does not allow writes")]
    fn refuses_a_console_whose_requested_policy_is_read_only() {
        let mut hal = Hal::new();
        hal.region::<Console>(
            0x8000_0000,
            0x1000,
            Rights::new(true, false, false),
        );
        hal.region::<Screen>(
            0x8000_2000,
            0x2000,
            Rights::new(false, true, false),
        );
        hal.region::<Timer>(0x8004_0000, 0x1000, Rights::new(true, true, false));
        hal.irq::<Timer>(7);
        hal.region::<Exit>(
            0x8000_1000,
            0x1000,
            Rights::new(false, true, false),
        );
        hal.seal();
    }

    #[test]
    #[should_panic(expected = "the screen window is smaller than the text layer")]
    fn refuses_a_screen_region_too_small_for_the_consumer() {
        let mut hal = Hal::new();
        hal.region::<Console>(
            0x8000_0000,
            0x1000,
            Rights::new(false, true, false),
        );
        hal.region::<Screen>(
            0x8000_2000,
            Display::BYTES as usize - 1,
            Rights::new(false, true, false),
        );
        hal.region::<Timer>(0x8004_0000, 0x1000, Rights::new(true, true, false));
        hal.irq::<Timer>(7);
        hal.region::<Exit>(
            0x8000_1000,
            0x1000,
            Rights::new(false, true, false),
        );
        hal.seal();
    }
}
