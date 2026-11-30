//! The three views of the machine: one table, three renderings, no hand-copied addresses.
//!
//! A view is generic over the machine type, so adding a machine does not touch them, and
//! [`all`] monomorphises them for the one being generated. Adding a view is one entry in
//! [`all`]. Adding a field to the table is one line in each view that needs it — and the
//! compiler points at every view that does not.

use machine::Machine;

pub mod docs;
pub mod kernel;
pub mod spade;

pub struct View {
    /// Path relative to the repository root.
    pub path: &'static str,
    pub render: fn() -> String,
}

pub fn all<M: Machine>() -> [View; 3] {
    [
        View {
            path: "riscv/src/machine.spade",
            render: spade::render::<M>,
        },
        View {
            path: "os/src/machine.rs",
            render: kernel::render::<M>,
        },
        View {
            path: "docs/09-machine.html",
            render: docs::render::<M>,
        },
    ]
}

pub fn hex32(v: u32) -> String {
    format!("0x{v:08X}")
}

/// Rust's version of the same number, in the 0x0000_0000 shape rustfmt leaves alone.
pub fn rust_hex(v: u32) -> String {
    format!("0x{:04X}_{:04X}", v >> 16, v & 0xffff)
}

pub fn upper(name: &str) -> String {
    name.to_ascii_uppercase().replace('-', "_")
}

/// The "generated, do not edit" banner, with the machine's own description wrapped.
pub fn banner<M: Machine>(out: &mut String, comment: &str) {
    use std::fmt::Write as _;
    let _ = writeln!(
        out,
        "{comment} Generated from riscv/machine/src/spec.rs by the `machine` crate — do not edit."
    );
    let _ = writeln!(out, "{comment}");
    for line in wrap(M::DOC, 88) {
        let _ = writeln!(out, "{comment} {line}");
    }
}

pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}
