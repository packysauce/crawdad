//! The build script's readers of the specifications, where `cargo test` can reach them.
//!
//! `build.rs` is compiled and run, never tested: a `#[cfg(test)]` inside it, or inside any module it
//! declares, is dead code. Both of these readers turn prose into numbers — a bytefield drawing's
//! columns, a memory map's sentences — so they are exactly the kind of thing that has to fail a test
//! rather than a build, with a message that says which sentence moved.

#[path = "../build/bytefield.rs"]
#[allow(dead_code)]
mod bytefield;
#[path = "../build/plic.rs"]
#[allow(dead_code)]
mod plic;
