//! The program image: what the block RAM starts with.
//!
//! Built by `make kernel` (os/kernel, no_std, our own `_start`) into `riscv/build/kernel.bin`.
//! If it has not been built, the hand-assembled [`machine::PROGRAM`] stands in, so `make machine`
//! works on a box without the riscv target — the image is just older.

use std::path::Path;

use machine::{PROGRAM, WORDS};

/// Bytes of the program image, padded to the RAM's size.
pub fn bytes() -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the crate lives two levels below the root")
        .join("riscv/build/kernel.bin");

    let mut image = vec![0u8; WORDS * 4];
    match std::fs::read(&path) {
        Ok(bytes) => {
            let n = bytes.len().min(image.len());
            image[..n].copy_from_slice(&bytes[..n]);
        }
        Err(_) => {
            for (i, word) in PROGRAM.iter().enumerate() {
                image[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
            }
        }
    }
    image
}

/// Where the image came from, for the report.
pub fn source() -> &'static str {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the crate lives two levels below the root")
        .join("riscv/build/kernel.bin");
    if path.exists() {
        "riscv/build/kernel.bin, built from os/kernel by rustc"
    } else {
        "riscv/machine/src/rom.rs, hand-assembled"
    }
}
