#![cfg_attr(not(test), no_std)]
//! The machine, as data a kernel can compile against.
//!
//! [`Crawdad`] implements [`Layout`] — the consts the views turn into RTL, kernel constants
//! and docs — and [`Crawdad::init`] wires those same consts into the kernel's [`hal::Hal`].
//! [`READY`] is that wiring, evaluated and sealed at compile time, so a machine that
//! cannot fill the kernel's needs does not build.
//!
//! Text cannot be produced in a const context, so the views are a runtime step in the `machine`
//! binary: `make machine` writes them, `make verify` fails if they are stale.

pub mod consts;
pub mod rom;
pub mod spec;
pub mod validate;

mod wire;

pub use consts::*;
pub use rom::{PROGRAM, WORDS};
pub use spec::{
    bus_bits, irq, region, register, Access, Crawdad, Field, Irq, KiB, Kind, Layout, MiB, Region,
    Register, Repr, ADDR_SPACE, DEVICE_OUT,
};
pub use validate::{check, Invalid};
pub use wire::READY;
