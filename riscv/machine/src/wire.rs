//! The same table, read as a program: the machine fills the kernel's HAL.
//!
//! The wiring is a function of the table, not a second list beside it. Every `mmio` region is
//! dispatched by name to the driver that needs it, and an `mmio` region with no driver is a
//! compile-time panic — so adding a device to the table and forgetting to wire it fails the
//! build, instead of leaving an address nothing can reach.
//!
//! `ram` regions are memory, not devices: the HAL has no opinion about them.

use hal::{Console, Hal, Platform, Timer};

use crate::spec::{Kind, Machine, Pocket};
use crate::validate::str_eq;

/// Bind every region the kernel needs to the device that needs it.
///
/// The table's name is the contract: `console` and `timer` are what the kernel's drivers ask
/// for, and a machine that calls its console `uart0` fails to build rather than booting blind.
pub const fn wire<M: Machine>(hal: &mut Hal) {
    let mut i = 0;
    while i < M::REGIONS.len() {
        let region = M::REGIONS[i];
        if matches!(region.kind, Kind::Mmio) {
            if str_eq(region.name, "console") {
                hal.region::<Console>(region.base);
            } else if str_eq(region.name, "timer") {
                hal.region::<Timer>(region.base);
                hal.irq::<Timer>(irq_code::<M>("timer"));
            } else {
                panic!("an mmio region has no driver wired to it");
            }
        }
        i += 1;
    }
}

/// Code of the interrupt called `name`.
const fn irq_code<M: Machine>(name: &str) -> u32 {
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
    pub const fn init(&self, hal: &mut Hal) {
        wire::<Self>(hal)
    }
}

/// The kernel's platform, wired and sealed at compile time.
///
/// Every device the kernel needs is bound here; `seal` refuses to produce a `Platform` with
/// a slot still empty, so a machine that forgets the console does not build.
pub const PLATFORM: Platform = {
    let mut hal = Hal::new();
    Pocket.init(&mut hal);
    hal.seal()
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{irq, region, Irq, Region};

    #[test]
    fn the_platform_matches_the_table() {
        assert_eq!(
            PLATFORM,
            Platform {
                console: 0x8000_0000,
                timer: 0x8004_0000,
                irq_timer: 7
            }
        );
    }

    /// A second machine, to prove the wiring is a function of the table and not of `Pocket`.
    struct Tiny;

    impl Machine for Tiny {
        const NAME: &'static str = "tiny";
        const DOC: &'static str = "";
        const REGIONS: &'static [Region] = &[
            region("console").at(0x1000).size(0x1000).kind(Kind::Mmio),
            region("timer").at(0x2000).size(0x1000).kind(Kind::Mmio),
        ];
        const IRQS: &'static [Irq] = &[irq("timer").code(2)];
    }

    #[test]
    fn another_machine_wires_the_same_way() {
        let mut hal = Hal::new();
        wire::<Tiny>(&mut hal);
        assert_eq!(
            hal.seal(),
            Platform {
                console: 0x1000,
                timer: 0x2000,
                irq_timer: 2
            }
        );
    }

    /// ...and a device the wiring has never heard of does not.
    struct Undriven;

    impl Machine for Undriven {
        const NAME: &'static str = "undriven";
        const DOC: &'static str = "";
        const REGIONS: &'static [Region] = &[
            region("console").at(0x1000).size(0x1000).kind(Kind::Mmio),
            region("timer").at(0x2000).size(0x1000).kind(Kind::Mmio),
            region("mailbox").at(0x3000).size(0x1000).kind(Kind::Mmio),
        ];
        const IRQS: &'static [Irq] = &[irq("timer").code(2)];
    }

    #[test]
    #[should_panic(expected = "no driver wired")]
    fn an_mmio_region_without_a_driver_is_an_error() {
        // At compile time for `Pocket` this is an E0080 on `PLATFORM`; the same const fn
        // panics at run time, which is what this can check.
        let mut hal = Hal::new();
        wire::<Undriven>(&mut hal);
    }
}
