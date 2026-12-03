#![cfg_attr(all(not(test), not(feature = "std")), no_std)]
//! The machine, as data a kernel can compile against.
//!
//! [`Pocket`] implements [`Machine`] — what is cast — and [`Board`] — where it landed: the consts
//! the views turn into RTL, kernel constants and docs. [`Pocket::init`] wires those same consts
//! into the kernel's [`hal::Hal`], and [`READY`] is that wiring, evaluated and sealed at compile
//! time, so a machine that cannot fill the kernel's needs does not build.
//!
//! Text cannot be produced in a const context, so the views are a runtime step in the `machine`
//! binary: `make machine` writes them, `make verify` fails if they are stale.

extern crate self as soc;

pub mod cap;
pub mod consts;
#[cfg(feature = "std")]
pub mod facts;
#[cfg(feature = "std")]
pub mod image;
#[cfg(feature = "std")]
pub mod html;
#[cfg(feature = "std")]
#[path = "views/json.rs"]
pub mod json;
pub mod machine;
#[cfg(feature = "std")]
#[path = "views/page/mod.rs"]
pub mod page;
#[cfg(feature = "std")]
pub mod figures;
#[cfg(feature = "std")]
pub mod plot;
#[cfg(feature = "std")]
pub mod report;
#[cfg(feature = "std")]
pub mod silicon;
#[cfg(feature = "std")]
pub mod random;
#[cfg(feature = "std")]
pub mod fit;
#[cfg(feature = "std")]
pub mod map;
#[cfg(feature = "std")]
pub mod schematic;
#[cfg(feature = "std")]
pub mod interchange;
#[cfg(feature = "std")]
pub mod roles;
#[cfg(feature = "std")]
pub mod run;
pub mod rom;
pub mod validate;

mod wire;

pub use soc_macros::device;

pub use consts::*;
#[cfg(feature = "std")]
pub use report::{ClockRow, FieldRow, IrqRow, RegionRow, Report};
#[cfg(feature = "std")]
pub use roles::{Category, Role};
#[cfg(feature = "std")]
pub use rom::PROGRAM;
pub use rom::WORDS;
pub use machine::{
    addr_space, bus_bits, data_align, fetch, fetch_align, irq, lanes, port, region, register,
    shamt_bits, clock, pin, pll_output, shamt_mask, space, xlen, Access, Addr, Board, Clock, Ext,
    Field, Hifive, Irq, Isa, KiB, Kind, Machine, MiB, Mos, Pocket, Port, Region, Register, Repr,
    packed_bits, Rights, Riscv, Shape, Source, DEVICE_OUT, MACHINE_OUT, VIDEO_OUT,
};
pub use validate::{check, check_parts, Align, Invalid, Space};

/// The machine this repository builds.
///
/// `machine.rs` declares the Pocket and two sketches (`Hifive`, `Mos`) that the table can describe
/// but that have no RTL here. Everything that means "the machine" — the CLI's default, the editor's
/// model, the bytes the block RAM starts with — names it here, so a rename happens once.
pub type Built = Pocket;

/// The model the editor draws and `soc json` prints, for the built machine.
#[cfg(feature = "std")]
pub fn built_json(facts: &facts::Facts) -> String {
    json::render::<Built>(facts)
}
pub use wire::READY;
