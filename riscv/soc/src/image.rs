//! The program image: what the block RAM starts with.
//!
//! Built by `make kernel` (os/kernel, no_std, our own `_start`) into `riscv/build/kernel.bin`.
//! If it has not been built, the built-in [`soc::PROGRAM`] stands in, so `make machine`
//! works on a box without the riscv target — the image is just older.

use std::path::Path;

use soc::{PROGRAM, WORDS};

/// Bytes of the program image, padded to the RAM's size.
///
/// `lanes` is how many bytes a machine word is. The program is RV32, so it fills the low four
/// bytes of a word and the rest read as zero — which is also what the memory does when nothing
/// wrote there. A machine narrower than four bytes reads the low lanes of the same image.
pub fn bytes(lanes: usize) -> Vec<u8> {
    let stride = lanes.max(4);
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the crate lives two levels below the root")
        .join("riscv/build/kernel.bin");

    let mut image = vec![0u8; WORDS * stride];
    match std::fs::read(&path) {
        Ok(bytes) if stride == 4 => {
            let n = bytes.len().min(image.len());
            image[..n].copy_from_slice(&bytes[..n]);
        }
        Ok(bytes) => {
            for (i, chunk) in bytes.chunks(4).enumerate() {
                let at = i * stride;
                if at + chunk.len() > image.len() {
                    break;
                }
                image[at..at + chunk.len()].copy_from_slice(chunk);
            }
        }
        Err(_) => {
            for (i, word) in PROGRAM.iter().enumerate() {
                image[i * stride..i * stride + 4].copy_from_slice(&word.to_le_bytes());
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
        "riscv/soc/src/rom.rs, the built-in program"
    }
}
