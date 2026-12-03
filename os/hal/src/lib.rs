#![cfg_attr(all(not(test), not(feature = "std")), no_std)]
//! The seam between a machine and the kernel.
//!
//! The kernel says what it needs; a machine says where it is. [`Hal`] is the half-built
//! thing only a machine can write into, and [`Soc`] is the sealed result — [`Hal::seal`]
//! refuses to produce one with a slot still empty. Both sides are `const fn`, so the whole
//! exchange happens at compile time and its completeness is a build error, not a boot error.
//!
//! Nothing in here knows an address. That is the point: the machine supplies them, by name,
//! from its own table.

/// What a kernel can ask a machine for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Need {
    Console,
    Display,
    Timer,
    Exit,
}

/// A device's claim on a [`Need`]. The machine wires by type, never by index:
/// `hal.region::<Console>(addr)`.
pub trait Driver {
    const NEED: Need;
}

pub mod clock;
pub mod display;
pub mod mmio;
pub mod protection;
pub mod schedule;

pub use clock::{Clock, ClockDomain, Domain, Executor, Overrun};
pub use display::Display;
pub use schedule::{yield_now, Busy, Run, Scheduler, State, Task, Ticker, Wait, MAX_WAIT};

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

/// Where a device is and which interrupt it raises.
#[derive(Clone, Copy)]
pub struct Bind {
    base: Option<u32>,
    irq: Option<u32>,
}

impl Bind {
    const EMPTY: Bind = Bind {
        base: None,
        irq: None,
    };

    pub const fn at(mut self, base: u32) -> Bind {
        self.base = Some(base);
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
    /// Bind a region to the device that needs it.
    pub const fn region<D: Driver>(&mut self, base: u32) {
        match D::NEED {
            Need::Console => self.console = self.console.at(base),
            Need::Display => self.display = self.display.at(base),
            Need::Timer => self.timer = self.timer.at(base),
            Need::Exit => self.exit = self.exit.at(base),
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
        assert!(self.console.base.is_some(), "the machine has no console");
        assert!(self.display.base.is_some(), "the machine has no screen");
        assert!(self.timer.base.is_some(), "the machine has no timer");
        assert!(
            self.timer.irq.is_some(),
            "the machine has no timer interrupt"
        );
        assert!(self.exit.base.is_some(), "the machine has no exit");
        Soc {
            console: self.console.base.unwrap(),
            display: self.display.base.unwrap(),
            timer: self.timer.base.unwrap(),
            irq_timer: self.timer.irq.unwrap(),
            exit: self.exit.base.unwrap(),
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
    pub console: u32,
    pub display: u32,
    pub timer: u32,
    pub irq_timer: u32,
    pub exit: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPLETE: Hal = {
        let mut hal = Hal::new();
        hal.region::<Console>(0x8000_0000);
        hal.region::<Screen>(0x8000_2000);
        hal.region::<Timer>(0x8004_0000);
        hal.irq::<Timer>(7);
        hal.region::<Exit>(0x8000_1000);
        hal
    };

    #[test]
    fn sealing_fills_the_platform() {
        let platform = COMPLETE.seal();
        assert_eq!(
            platform,
            Soc {
                console: 0x8000_0000,
                display: 0x8000_2000,
                timer: 0x8004_0000,
                irq_timer: 7,
                exit: 0x8000_1000
            }
        );
    }

    #[test]
    fn the_same_wiring_works_in_a_const() {
        const PLATFORM: Soc = COMPLETE.seal();
        assert_eq!(PLATFORM.console, 0x8000_0000);
    }

    #[test]
    fn drivers_touch_only_their_own_slot() {
        let mut hal = Hal::new();
        hal.region::<Timer>(0x2000);
        hal.irq::<Timer>(3);
        hal.region::<Console>(0x1000);
        hal.region::<Screen>(0x4000);
        hal.region::<Exit>(0x3000);
        let platform = hal.seal();
        assert_eq!(platform.console, 0x1000);
        assert_eq!(platform.display, 0x4000);
        assert_eq!(platform.timer, 0x2000);
        assert_eq!(platform.irq_timer, 3);
    }

    #[test]
    #[should_panic(expected = "no console")]
    fn refuses_a_machine_without_a_console() {
        let mut hal = Hal::new();
        hal.region::<Screen>(0x8000_2000);
        hal.region::<Timer>(0x8004_0000);
        hal.irq::<Timer>(7);
        hal.seal();
    }

    #[test]
    #[should_panic(expected = "no screen")]
    fn refuses_a_machine_without_a_screen() {
        let mut hal = Hal::new();
        hal.region::<Console>(0x8000_0000);
        hal.region::<Timer>(0x8004_0000);
        hal.irq::<Timer>(7);
        hal.region::<Exit>(0x8000_1000);
        hal.seal();
    }

    #[test]
    #[should_panic(expected = "no timer interrupt")]
    fn refuses_a_timer_without_an_interrupt() {
        let mut hal = Hal::new();
        hal.region::<Console>(0x8000_0000);
        hal.region::<Screen>(0x8000_2000);
        hal.region::<Timer>(0x8004_0000);
        hal.seal();
    }
}
