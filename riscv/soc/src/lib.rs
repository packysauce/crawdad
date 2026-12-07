#![cfg_attr(all(not(test), not(feature = "std")), no_std)]
//! The machine, as data a kernel can compile against.
//!
//! [`Crawdad`] implements [`Layout`] — the consts the views turn into RTL, kernel constants
//! and docs — and [`Crawdad::init`] wires those same consts into the kernel's [`hal::Hal`].
//! [`READY`] is that wiring, evaluated and sealed at compile time, so a machine that
//! cannot fill the kernel's needs does not build.
//!
//! Text cannot be produced in a const context, so the views are a runtime step in the `machine`
//! binary: `make machine` writes them, `make verify` fails if they are stale.

// `#[purpose]` expands to `::soc::cap::Purpose`, and the core markers below use it in this
// crate; this alias is what makes that path resolve here as it does in a driver.
extern crate self as soc;

pub mod cap;
pub mod consts;
#[cfg(feature = "std")]
pub mod facts;
#[cfg(feature = "std")]
pub mod report;
#[cfg(feature = "std")]
pub mod roles;
pub mod rom;
pub mod spec;
pub mod validate;

mod wire;

pub use soc_macros::purpose;

/// What generated code reaches for. Nothing here is API: a driver writes `#[purpose(..)]`
/// and never this module by hand.
#[doc(hidden)]
pub mod __private {
    #[cfg(feature = "std")]
    pub use inventory;
}

pub use consts::*;
#[cfg(feature = "std")]
pub use report::{ClockRow, FieldRow, IrqRow, PlanRow, RegionRow, Report};
#[cfg(feature = "std")]
pub use roles::{Category, Role};
#[cfg(feature = "std")]
pub use rom::PROGRAM;
pub use rom::WORDS;
pub use spec::{
    bus_bits, irq, region, register, Access, Crawdad, Field, Hifive, Irq, KiB, Kind, Layout, MiB,
    Region, Register, Repr, ADDR_SPACE, DEVICE_OUT,
};
pub use validate::{check, Invalid};
pub use wire::READY;
