//! The HiFive side of the smoke test: the board's two devices and the trap entry, as the kernel
//! will need them.
//!
//! This is deliberately *not* in `hal` yet. `hal` is the seam the Pocket kernel is built against
//! and its shape is still settling; this is the smallest thing that makes a 64-bit trap work on
//! the FU540, proved by `tests/smoke.rs` on QEMU's `sifive_u`. When the kernel ports, these two
//! modules are what it portable over — they are already written against the board rather than
//! against the test.

#![cfg_attr(not(test), no_std)]

pub mod board;
pub mod trap;
