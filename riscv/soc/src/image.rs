//! The program image: what the block RAM starts with.
//!
//! Built by `make kernel` (os/kernel, no_std, our own `_start`) into `riscv/build/kernel.bin`.
//! If it has not been built, the built-in [`soc::PROGRAM`] stands in, so `make machine`
//! works on a box without the riscv target — the image is just older.

use std::path::Path;

use soc::{Board, Built, PROGRAM};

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

    let regions = Built::REGIONS;
    let code = regions.iter().find(|r| r.capability.key == "memory")
        .expect("program RAM missing");
    let data = regions.iter().find(|r| r.capability.key == "dataram")
        .expect("kernel data RAM missing");
    let end = (data.base.word() + data.size) as usize;
    assert_eq!(code.base.word(), 0, "image must begin at reset address");
    assert!(code.base.word() + code.size <= data.base.word(), "kernel RAM windows overlap");
    let mut image = vec![0u8; (end / 4) * stride];
    match std::fs::read(&path) {
        Ok(bytes) => {
            assert!(bytes.len() <= end, "kernel image exceeds writable RAM");
            let gap_start = code.size as usize;
            let gap_end = (data.base.word() as usize).min(bytes.len());
            if gap_start < gap_end {
                assert!(bytes[gap_start..gap_end].iter().all(|&b| b == 0),
                    "kernel image occupies memory outside its code and data windows");
            }
            for (i, chunk) in bytes.chunks(4).enumerate() {
                let at = i * stride;
                image[at..at + chunk.len()].copy_from_slice(chunk);
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            for (i, word) in PROGRAM.iter().enumerate() {
                image[i * stride..i * stride + 4].copy_from_slice(&word.to_le_bytes());
            }
        }
        Err(e) => panic!("{}: {e}", path.display()),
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
