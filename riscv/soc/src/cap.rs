//! Typed witnesses: what a platform proves, and what a driver may rely on.
//!
//! A purpose is a *type*, not a string in a match. A driver (or the kernel) asks for one with
//! [`require`] and gets a [`Granted`] back only if the table really has it, or asks with
//! [`want`] and gets an `Option` where absence is a case it must handle. The proof cannot be
//! forged: `Granted`'s field is private to this crate, and this crate is the one that reads the
//! table.
//!
//! Provenance is in the type. `require` mints [`Build`], from a `const` over `M::REGIONS`;
//! `want` mints [`Boot`], from a descriptor or a probe. A consumer that needs a build proof
//! cannot accept a boot one, so "the compiler proved it" is a type fact rather than a sentence
//! in a document. A captured descriptor becomes a `Build` proof only by regenerating the table
//! and rebuilding.

use core::marker::PhantomData;

use crate::purpose;
use crate::spec::Region;
use crate::validate::str_eq;

/// A kind of device, as a marker type. Third parties add one without touching this crate:
///
/// ```
/// use soc::purpose;
///
/// #[purpose(key = "rtc", name = "Real-time clock")]
/// pub struct Rtc;
/// ```
pub trait Purpose: 'static {
    /// The durable name the table stores (`"console"`).
    const KEY: &'static str;
    /// What a diagnostic prints (`"Console"`).
    const NAME: &'static str;
}

/// The data half of a purpose, so a table can carry a purpose by value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PurposeInfo {
    pub key: &'static str,
    pub name: &'static str,
}

impl PurposeInfo {
    pub const fn of<P: Purpose>() -> Self {
        Self {
            key: P::KEY,
            name: P::NAME,
        }
    }
}

// The core set. Everything else is a third-party declaration, which is the point.
#[purpose(key = "console", name = "Console")]
pub struct Console;

#[purpose(key = "timer", name = "Timer")]
pub struct Timer;

#[purpose(key = "uart", name = "UART")]
pub struct Uart;

#[purpose(key = "block", name = "Block device")]
pub struct Block;

/// One purpose in the host-side catalogue.
#[derive(Clone, Copy, Debug)]
pub struct PurposeRegistration {
    pub key: &'static str,
    pub name: &'static str,
    pub type_name: &'static str,
}

#[cfg(feature = "std")]
inventory::collect!(PurposeRegistration);

/// Every purpose linked into this build.
///
/// Host-only: the kernel has no allocator and no `.init_array` runner, so a catalogue would
/// never be read there — and `inventory` would not link.
#[cfg(feature = "std")]
pub fn all_purposes() -> impl Iterator<Item = &'static PurposeRegistration> {
    inventory::iter::<PurposeRegistration>.into_iter()
}

/// Register the core purposes. A third-party crate gets the same effect from
/// `#[purpose(.., catalogue)]`.
#[cfg(feature = "std")]
macro_rules! register_core {
    ($($t:ty),* $(,)?) => {
        $(
            inventory::submit! {
                PurposeRegistration {
                    key: <$t as Purpose>::KEY,
                    name: <$t as Purpose>::NAME,
                    type_name: stringify!($t),
                }
            }
        )*
    };
}

#[cfg(feature = "std")]
register_core!(Console, Timer, Uart, Block);

/// Where a proof came from.
pub trait Provenance: 'static {
    const NAME: &'static str;
}

/// Proved by the build, from the table's `const` data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Build;
impl Provenance for Build {
    const NAME: &'static str = "build";
}

/// Proved at boot, from a descriptor or a probe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Boot;
impl Provenance for Boot {
    const NAME: &'static str = "boot";
}

/// A witnessed capability: the named region exists, and the evidence says where.
///
/// The field is private and the only constructors are [`require`] and [`want`], so a value of
/// this type is the proof. `W` defaults to [`Build`], which is what a `Requires` consumer
/// accepts.
#[derive(Clone, Copy)]
pub struct Granted<P: Purpose, W: Provenance = Build> {
    base: u32,
    _witness: PhantomData<fn() -> (P, W)>,
}

impl<P: Purpose, W: Provenance> Granted<P, W> {
    /// Where the region is.
    pub const fn base(&self) -> u32 {
        self.base
    }

    pub const fn into_base(self) -> u32 {
        self.base
    }

    /// The one constructor. Not public: a capability the caller can mint proves nothing.
    const fn mint(base: u32) -> Self {
        Self {
            base,
            _witness: PhantomData,
        }
    }
}

impl<P: Purpose, W: Provenance> core::fmt::Debug for Granted<P, W> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Granted<{}>({:#010x})", P::KEY, self.base)
    }
}

/// The base of the region with purpose `P`, or a build error.
///
/// Called in a `const`, a missing region fails the build. Called at runtime, it panics — which
/// is only ever the fallback for a machine that was already checked.
pub const fn require<P: Purpose>(regions: &[Region]) -> Granted<P, Build> {
    let mut i = 0;
    while i < regions.len() {
        if let Some(purpose) = regions[i].purpose {
            if str_eq(purpose.key, P::KEY) {
                return Granted::mint(regions[i].base);
            }
        }
        i += 1;
    }
    panic!("the machine requires a device it does not have")
}

/// The base of the region with purpose `P`, if this platform has one.
pub const fn want<P: Purpose>(regions: &[Region]) -> Option<Granted<P, Boot>> {
    let mut i = 0;
    while i < regions.len() {
        if let Some(purpose) = regions[i].purpose {
            if str_eq(purpose.key, P::KEY) {
                return Some(Granted::mint(regions[i].base));
            }
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{Crawdad, Hifive, Layout};

    /// The proof works in a `const`, which is where the kernel's wiring lives.
    const CONSOLE: Granted<Console> = require::<Console>(Crawdad::REGIONS);
    const CONSOLE_BASE: u32 = CONSOLE.base();

    #[test]
    fn a_required_device_is_found_by_its_purpose() {
        assert_eq!(CONSOLE_BASE, 0x8000_0000);
        assert_eq!(require::<Timer>(Crawdad::REGIONS).base(), 0x8004_0000);
    }

    #[test]
    fn a_wanted_device_is_absent_where_the_platform_lacks_it() {
        assert!(want::<Uart>(Crawdad::REGIONS).is_none());
    }

    #[test]
    fn a_wanted_device_is_found_on_the_other_platform() {
        let uart = want::<Uart>(Hifive::REGIONS).expect("hifive has uart0");
        assert_eq!(uart.base(), 0x1001_0000);
    }

    #[test]
    #[should_panic(expected = "requires")]
    fn a_missing_requirement_does_not_quietly_succeed() {
        require::<Uart>(Crawdad::REGIONS);
    }

    #[cfg(feature = "std")]
    #[test]
    fn purpose_keys_are_unique_across_the_catalogue() {
        let mut keys = std::collections::HashSet::new();
        for p in all_purposes() {
            assert!(
                keys.insert(p.key),
                "duplicate Purpose::KEY {:?} on {}",
                p.key,
                p.type_name
            );
        }
        assert!(
            keys.contains("console"),
            "the core purposes are not in the catalogue"
        );
    }

    /// `want` hands back `Boot`; a `Requires` consumer only takes the default (`Build`). This
    /// is what stops a boot grant being laundered into a build proof.
    #[test]
    fn provenance_is_part_of_the_type() {
        fn build_only(_: Granted<Console>) {}
        fn boot_only(_: Granted<Uart, Boot>) {}
        build_only(CONSOLE);
        if let Some(uart) = want::<Uart>(Hifive::REGIONS) {
            boot_only(uart);
        }
        assert_ne!(
            core::any::type_name::<Granted<Console>>(),
            core::any::type_name::<Granted<Console, Boot>>()
        );
    }
}
