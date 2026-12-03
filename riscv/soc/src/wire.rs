//! The same table, read as a program: the machine fills the kernel's HAL.
//!
//! The wiring is a function of the table, not a second list beside it. Every `mmio` region is
//! dispatched by name to the driver that needs it, and an `mmio` region with no driver is a
//! compile-time panic — so adding a device to the table and forgetting to wire it fails the
//! build, instead of leaving an address nothing can reach.
//!
//! `ram` regions are memory, not devices: the HAL has no opinion about them — except the one the
//! kernel draws on, which it binds like any other need because a kernel with no screen and no
//! console has no way to be read at all.

use crate::cap::Capability;
use crate::machine::{
    Console as ConsoleCap, Exit as ExitCap, Framebuffer as FramebufferCap, Timer as TimerCap,
};
use hal::{Console, Exit, Hal, RequestedPolicy, Screen, Soc, Timer};

use crate::machine::{Board, Kind, Pocket};
use crate::validate::str_eq;
use crate::Region;

/// Bind every region the kernel needs to the device that needs it.
///
/// The table's name is the contract: `console` and `timer` are what the kernel's drivers ask
/// for, and a machine that calls its console `uart0` fails to build rather than booting blind.
/// The two bindings are different questions. `device` says who answers on the bus, and the
/// table refuses an mmio region without one. `wire` says what the *kernel* asks for: a
/// machine may offer a mailbox the kernel does not use yet, and that is not an error.
/// `Hal::seal` is what catches a needed device going unbound.
pub const fn wire<M: Board>(hal: &mut Hal) {
    let mut i = 0;
    while i < M::REGIONS.len() {
        let region = M::REGIONS[i];
        if str_eq(region.capability.key, <ConsoleCap as Capability>::KEY) {
            assert!(
                matches!(region.kind, Kind::Mmio),
                "the console is not an mmio region"
            );
            hal.region::<Console>(
                region.base.word() as usize,
                region.size as usize,
                requested_policy(region),
            );
        } else if str_eq(region.capability.key, <FramebufferCap as Capability>::KEY) {
            assert!(
                matches!(region.kind, Kind::Ram),
                "the framebuffer is not a ram region"
            );
            hal.region::<Screen>(
                region.base.word() as usize,
                region.size as usize,
                requested_policy(region),
            );
        } else if str_eq(region.capability.key, <TimerCap as Capability>::KEY) {
            assert!(
                matches!(region.kind, Kind::Mmio),
                "the timer is not an mmio region"
            );
            hal.region::<Timer>(
                region.base.word() as usize,
                region.size as usize,
                requested_policy(region),
            );
            hal.irq::<Timer>(irq_code::<M>("timer"));
        } else if str_eq(region.capability.key, <ExitCap as Capability>::KEY) {
            assert!(
                matches!(region.kind, Kind::Mmio),
                "the exit device is not an mmio region"
            );
            hal.region::<Exit>(
                region.base.word() as usize,
                region.size as usize,
                requested_policy(region),
            );
        }
        i += 1;
    }
}

/// Copy machine policy as policy data; it does not create MMIO access permissions.
const fn requested_policy(region: Region) -> RequestedPolicy {
    let rights = match region.rights {
        Some(rights) => rights,
        None => panic!("a kernel-bound region has no requested rights"),
    };
    RequestedPolicy::new(rights.read, rights.write, rights.execute)
}

/// Code of the interrupt called `name`.
const fn irq_code<M: Board>(name: &str) -> u32 {
    let mut i = 0;
    while i < M::IRQS.len() {
        if str_eq(M::IRQS[i].name, name) {
            return M::IRQS[i].code;
        }
        i += 1;
    }
    panic!("the machine has no interrupt with that name")
}

impl Pocket {
    /// Bind every need the kernel has to the region that provides it.
    pub const fn bind(&self, hal: &mut Hal) {
        wire::<Self>(hal)
    }
}

/// The kernel's platform, wired and sealed at compile time.
///
/// Every device the kernel needs is bound here; `seal` refuses to produce a `Soc` with
/// a slot still empty, so a machine that forgets the console does not build.
pub const READY: Soc = {
    let mut hal = Hal::new();
    Pocket.bind(&mut hal);
    hal.seal()
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::{irq, region, Clock, Irq, Kind, Machine, Region};

    #[test]
    fn the_platform_matches_the_table() {
        assert_eq!(
            READY,
            Soc {
                console: hal::Region {
                    base: 0x8000_0000,
                    size: 0x1000,
                    requested: RequestedPolicy::new(false, true, false),
                },
                display: hal::Region {
                    base: 0x0000_2000,
                    size: 0x2000,
                    requested: RequestedPolicy::new(false, true, false),
                },
                timer: hal::Region {
                    base: 0x8004_0000,
                    size: 0x1000,
                    requested: RequestedPolicy::new(true, true, false),
                },
                irq_timer: 7,
                exit: hal::Region {
                    base: 0x8000_1000,
                    size: 0x1000,
                    requested: RequestedPolicy::new(false, true, false),
                }
            }
        );
    }

    /// A second machine, to prove the wiring is a function of the table and not of `Pocket`.
    struct Tiny;

    impl Machine for Tiny {
        type Shape = crate::Riscv<32>;

        // A wiring fixture: the table is the point, and it has no ISA of its own.
        const ISA: Option<crate::Isa> = None;
        const TARGET: Option<&'static str> = None;
    }

    impl Board for Tiny {
        const NAME: &'static str = "tiny";
        const DOC: &'static str = "";
        const TABLE: crate::cap::Table = crate::cap::Table::new();
        const REGIONS: &'static [Region] = &[
            region("console")
                .at(0x1000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(false, true, false)),
            region("framebuffer")
                .at(0x8000)
                .size(0x2000)
                .kind(Kind::Ram)
                .rights(crate::Rights::new(false, true, false)),
            region("timer")
                .at(0x2000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(true, true, false)),
            region("exit")
                .at(0x3000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(false, true, false)),
        ];
        const IRQS: &'static [Irq] = &[irq("timer").code(2)];
        const CLOCKS: &'static [&'static Clock<'static>] = &[];
    }

    #[test]
    fn another_machine_wires_the_same_way() {
        let mut hal = Hal::new();
        wire::<Tiny>(&mut hal);
        let platform = hal.seal();
        assert_eq!(platform.console.base, 0x1000);
        assert_eq!(platform.display.base, 0x8000);
        assert_eq!(platform.timer.base, 0x2000);
        assert_eq!(platform.irq_timer, 2);
        assert_eq!(platform.exit.base, 0x3000);
    }

    /// ...and a device the wiring has never heard of does not.
    struct Undriven;

    impl Machine for Undriven {
        type Shape = crate::Riscv<32>;

        // A wiring fixture: the table is the point, and it has no ISA of its own.
        const ISA: Option<crate::Isa> = None;
        const TARGET: Option<&'static str> = None;
    }

    impl Board for Undriven {
        const NAME: &'static str = "undriven";
        const DOC: &'static str = "";
        const TABLE: crate::cap::Table = crate::cap::Table::new();
        const REGIONS: &'static [Region] = &[
            region("console")
                .at(0x1000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(false, true, false)),
            region("framebuffer")
                .at(0x8000)
                .size(0x2000)
                .kind(Kind::Ram)
                .rights(crate::Rights::new(false, true, false)),
            region("timer")
                .at(0x2000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(true, true, false)),
            region("mailbox")
                .at(0x3000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(true, true, false))
                .device("mailbox::mailbox"),
            region("exit")
                .at(0x4000)
                .size(0x1000)
                .kind(Kind::Mmio)
                .rights(crate::Rights::new(false, true, false)),
        ];
        const IRQS: &'static [Irq] = &[irq("timer").code(2)];
        const CLOCKS: &'static [&'static Clock<'static>] = &[];
    }

    /// A machine may offer more than the kernel asks for: the bus still answers for the
    /// mailbox, the HAL simply has no slot for it.
    #[test]
    fn extra_devices_are_not_an_error() {
        let mut hal = Hal::new();
        wire::<Undriven>(&mut hal);
        hal.seal();
    }
}
