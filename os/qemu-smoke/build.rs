//! Points the link at this crate's linker script, by absolute path.
//!
//! `-T` has to name a real file from whatever directory Cargo happens to run in, so the manifest
//! directory is the only stable way to spell it. The same for `-nostartfiles`, which is what stops
//! rustc looking for a `crt0` a bare target does not have.

fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    // No `-nostartfiles`: that is a gcc-driver flag and rust-lld rejects it. A bare target has no
    // `crt0` to link in the first place, which is the thing the flag would have suppressed.
    println!("cargo:rustc-link-arg-tests=-T{dir}/link.ld");
    println!("cargo:rerun-if-changed=link.ld");
    println!("cargo:rerun-if-changed=build.rs");
}
