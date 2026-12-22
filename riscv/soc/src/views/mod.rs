//! The views of the machine: one table, several renderings, no hand-copied addresses.
//!
//! A view is generic over the machine type, so adding a machine does not touch them. Adding a
//! view is one entry in [`all`]. Views marked `stable` are byte-for-byte reproducible from the
//! table alone; `committed` says whether a copy lives in git, and that is what `machine --check`
//! compares. The docs are a published site now: they are stable, not committed.

use soc::{Board, Machine, Shape};

pub mod arch;

use soc::facts::Facts;
use soc::page;

pub mod alu;
pub mod bench;
pub mod core;
pub mod core_cause;
pub mod core_csr;
pub mod core_phase;
pub mod core_pmp;
pub mod core_top;
pub mod csr_file;
pub mod docs;
pub mod exec;
pub mod isa;
pub mod kernel;
pub mod lanes;
pub mod manual;
pub mod mstatus;
pub mod pmp;
pub mod ram;
pub mod gates;
pub mod spade;
pub mod traps;
pub mod zoom;

/// The vocabulary every fragment shares: the base typography of a doc page.
pub const DOC_CSS: &str = include_str!("doc.css");

/// A fragment's `<style>`: the palette, the picture rules, the shared type, then whatever this
/// view adds. One place decides what a fragment starts from, so four views cannot drift into four
/// fonts and four spellings of the same border.
pub fn head(own: &str) -> String {
    format!(
        "<style>\n{}{}{DOC_CSS}{own}\n</style>\n",
        soc::roles::variables(":root"),
        soc::plot::STYLE
    )
}

pub struct View {
    /// Path relative to the repository root.
    pub path: &'static str,
    pub render: fn(&Facts) -> String,
    /// Reproducible from the table alone, so drift is a bug.
    pub stable: bool,
    /// Checked into git, so `check` has something to compare. A published page is regenerated
    /// by the site build and never verified against a copy that is not there.
    pub committed: bool,
}

/// The one page that counts files on disk, so `report` can write it without touching the rest.
pub const PROGRESS: &str = "docs/generated/11-progress.html";

pub fn all<M: Board>() -> [View; 38] {
    [
        // The carrier's Verilog half: what `core_top.v` includes. A build input to Quartus, not
        // a committed file — it is generated from the table like the Spade it instantiates.
        View {
            path: "board/pocket/src/fpga/generated/machine.vh",
            committed: false,
            render: |_| core_top::render::<M>(),
            stable: true,
        },
        // The core's phase alphabet and transition, which `core.spade` reads instead of
        // declaring. Rendered because both are `typestate` — the same table `next` evaluates and
        // `map typestate` draws, so the hardware and the picture cannot disagree about an edge.
        // The `mcause` values, which `Trap::cause` already computes.
        View {
            path: "riscv/build/generated/soc/core_cause.spade",
            committed: true,
            render: |_| core_cause::render::<M>(),
            stable: true,
        },
        // The PMP decision's vocabulary, which `isa::pmp::{code, permission_bit}` already own.
        View {
            path: "riscv/build/generated/soc/core_pmp.spade",
            committed: true,
            render: |_| core_pmp::render::<M>(),
            stable: true,
        },
        // The CSR addresses, which `isa::Csr::address` already owns.
        View {
            path: "riscv/build/generated/soc/core_csr.spade",
            committed: true,
            render: |_| core_csr::render::<M>(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/soc/core_phase.spade",
            committed: true,
            render: |_| core_phase::render::<M>(),
            stable: true,
        },
        View {
            // `mstatus` across a trap, printed from `Mstatus::enter_trap`/`leave_trap` — the
            // model the simulator's own trap entry calls, so the RTL cannot drift from it.
            path: "riscv/build/generated/soc/core_mstatus.spade",
            committed: true,
            render: |_| mstatus::spade(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/soc/main.spade",
            committed: true,
            render: |_| spade::render::<M>(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/soc/bram.spade",
            committed: true,
            render: |_| ram::bram::<M>(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/soc/dataram.spade",
            committed: true,
            render: |_| ram::dataram::<M>(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/soc/framebuffer.spade",
            committed: true,
            render: |_| ram::framebuffer::<M>(),
            stable: true,
        },
        View {
            path: "riscv/soc/gen/consts.rs",
            committed: true,
            render: |_| kernel::render::<M>(),
            stable: true,
        },
        View {
            path: "docs/generated/09-machine.html",
            committed: false,
            render: |_| docs::render::<M>(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/bench/core_io.vh",
            committed: true,
            render: |_| bench::core_io(),
            stable: true,
        },
        View {
            // The register file unit's output, for its own bench. A unit the sequencer
            // instantiates gets its offsets the same way the whole core does.
            path: "riscv/build/generated/bench/regfile_io.vh",
            committed: true,
            render: |_| bench::regfile_io(),
            stable: true,
        },
        View {
            // The lane unit's vectors: the simulator's own memory is the oracle, so a store's
            // expected word and a load's expected value are answered by `Ram`, not re-derived.
            path: "riscv/build/generated/bench/lanes_vectors.vh",
            committed: true,
            render: |_| lanes::vectors(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/bench/lanes_io.vh",
            committed: true,
            render: |_| bench::lanes_io(),
            stable: true,
        },
        View {
            // The CSR file's vectors: the `isa` crate's own `Csrs` model answers every row —
            // the read mux, the combine, the write masks and the trap entry.
            path: "riscv/build/generated/bench/csr_vectors.vh",
            committed: true,
            render: |_| csr_file::vectors(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/bench/csr_io.vh",
            committed: true,
            render: |_| bench::csr_io(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/bench/rvfi_io.vh",
            committed: true,
            render: |_| bench::rvfi_io(),
            stable: true,
        },
        View {
            // The architectural properties, checked every cycle by `tb_arch.v`. Rendered rather
            // than hand-written because the list is data: a property added to `arch.rs` appears
            // here, and a property naming a `CoreOut` field that does not exist fails generation.
            path: "riscv/build/generated/bench/arch_props.vh",
            committed: true,
            render: |_| arch::render(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/bench/kernel_memory.vh",
            committed: true,
            render: |_| bench::kernel_memory::<M>(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/bench/region_decode.vh",
            committed: true,
            render: |_| bench::region_decode::<M>(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/bench/soc_io.vh",
            committed: true,
            render: |_| bench::soc_io(),
            stable: true,
        },
        View {
            // The bus's own output shape, which is not a device's: its `irq` is a mask rather than
            // a wire, and a bench that slices it with the device offsets reads every field shifted.
            path: "riscv/build/generated/bench/bus_io.vh",
            committed: true,
            render: |_| bench::bus_io::<M>(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/bench/core_vectors.vh",
            committed: true,
            render: |_| core::vectors(),
            stable: true,
        },
        View {
            path: "docs/generated/12-gates.html",
            committed: false,
            render: |_| gates::render::<M>(),
            stable: true,
        },
        View {
            path: "docs/generated/13-traps.html",
            committed: false,
            render: |_| traps::render(),
            stable: true,
        },
        View {
            path: "docs/generated/14-zoom.html",
            committed: false,
            render: |_| zoom::render::<M>(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/bench/device_io.vh",
            committed: true,
            render: |_| bench::render::<M>(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/soc/decode.spade",
            committed: true,
            render: |_| isa::spade(),
            stable: true,
        },
        View {
            path: "riscv/src/pmp_bank.spade",
            committed: true,
            render: |_| pmp::spade(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/bench/isa_vectors.vh",
            committed: true,
            render: |_| isa::vectors(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/soc/alu.spade",
            committed: true,
            render: |_| alu::spade::<M>(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/bench/alu_vectors.vh",
            committed: true,
            render: |_| alu::vectors(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/soc/exec.spade",
            committed: true,
            render: |_| exec::spade::<M>(),
            stable: true,
        },
        View {
            path: "riscv/build/generated/bench/exec_vectors.vh",
            committed: true,
            render: |_| exec::vectors(),
            stable: true,
        },
        View {
            path: "docs/generated/CPU.md",
            committed: false,
            render: |_| manual::render::<M>(),
            stable: true,
        },
        View {
            path: "docs/generated/11-progress.html",
            committed: false,
            render: page::render::<M>,
            stable: false,
        },
    ]
}

/// How this machine spells its word in Spade: `uint<32>` here, `uint<64>` the day the table
/// says so. Asked of the type, so the width the RTL is built at and the width the table states
/// cannot drift apart.
pub fn word<M: Machine>() -> String {
    format!("uint<{}>", M::Shape::WORD)
}

/// How this machine spells an address in Spade.
pub fn addr<M: Machine>() -> String {
    format!("uint<{}>", M::Shape::ADDR)
}

pub fn hex32(v: u32) -> String {
    soc::html::hex32(v)
}

/// Rust's version of the same number, in the 0x0000_0000 shape rustfmt leaves alone.
pub fn rust_hex(v: u32) -> String {
    format!("0x{:04X}_{:04X}", v >> 16, v & 0xffff)
}

pub fn upper(name: &str) -> String {
    name.to_ascii_uppercase().replace('-', "_")
}

/// The "generated, do not edit" banner, with the machine's own description wrapped.
pub fn banner<M: Board>(out: &mut String, comment: &str) {
    use std::fmt::Write as _;
    let _ = writeln!(
        out,
        "{comment} Generated from riscv/soc/src/machine.rs by the `machine` crate — do not edit."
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

#[cfg(test)]
mod tests {
    use super::*;
    use soc::facts::Facts;

    /// Every view renders for every board.
    ///
    /// This is the whole claim of the table being generic: a second board is a second impl,
    /// not a second generator. What it does *not* prove is that the rendering is *right* for
    /// that board — the hifive page is a sketch — only that nothing assumed `Pocket`'s shape.
    fn render_all<M: Board>() -> Vec<(&'static str, usize)> {
        all::<M>()
            .iter()
            .map(|view| (view.path, (view.render)(&Facts::empty()).len()))
            .collect()
    }

    #[test]
    fn every_board_renders_every_view() {
        let ours = render_all::<soc::machine::Pocket>();
        let theirs = render_all::<soc::machine::Hifive>();
        assert_eq!(
            ours.len(),
            theirs.len(),
            "the same views, whatever the machine"
        );
        for ((path, ours), (path2, theirs)) in ours.iter().zip(theirs.iter()) {
            assert_eq!(path, path2);
            assert!(*ours > 0, "{path} rendered nothing for our machine");
            assert!(*theirs > 0, "{path} rendered nothing for hifive");
        }
    }
}

#[cfg(test)]
mod parse {
    //! The generated Spade, parsed by Spade's own parser.
    //!
    //! Every other check here compares text to text: the drift check asks whether the file on disk
    //! still matches what the table renders. None of them ask whether what it renders is *Spade*.
    //! A missing brace is a valid string and an invalid program, and the only thing that used to
    //! notice was `swim build` — a minute later, with a span pointing into a generated file.
    //!
    //! So: render, then parse. The parser is pinned to the revision `riscv/swim.lock` records,
    //! which is the compiler the bitstream is built with.

    use super::*;

    /// The revision the hardware is built with, which is the only place it is written down.
    fn swim_revision() -> String {
        let lock = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../swim.lock"))
            .expect("riscv/swim.lock");
        for line in lock.lines() {
            if let Some(rest) = line.trim().strip_prefix("commit") {
                return rest
                    .trim_start_matches([' ', '='])
                    .trim_matches('"')
                    .to_string();
            }
        }
        panic!("no commit in swim.lock");
    }

    #[test]
    fn every_generated_spade_file_parses() {
        let mut parsed = 0;
        for view in all::<soc::Pocket>() {
            if !view.path.ends_with(".spade") {
                continue;
            }
            let source = (view.render)(&Facts::empty());
            let mut parser = spade_parser::Parser::new(&source, 0, None);
            // `top_level_module_body` returns `Ok` even when it recovered from a hard error — it
            // hands back an empty module body and files the diagnostic. The diagnostics are the
            // result; the return value only says the parser ran.
            let _ = parser.top_level_module_body();
            assert!(
                parser.diags.errors.is_empty(),
                "{} does not parse: {:?}\n{source}",
                view.path,
                parser.diags.errors
            );
            parsed += 1;
        }
        assert!(parsed > 0, "no Spade views to check");
    }

    /// The dependency and the lock file have to name the same revision, or the parse check is a
    /// check against a grammar nobody compiles with.
    #[test]
    fn the_revision_matches_swim_lock() {
        let manifest = include_str!("../../Cargo.toml");
        let dep = manifest
            .lines()
            .find_map(|l| l.trim().strip_prefix("spade-parser"))
            .expect("spade-parser dependency");
        let want = swim_revision();
        assert!(
            dep.contains(&want),
            "Cargo.toml pins `{dep}`, swim.lock builds {want}"
        );
    }
}
