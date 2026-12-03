//! The carrier's top, the half that is ours: two Spade entities and the wires that unpack them.
//!
//! `board/pocket/src/fpga/core/core_top.v` is Analogue's file — the APF pins, the I2S silence
//! generator, the bridge and the PLL wizard are theirs, and transcribing them would be a copy that
//! goes stale. What is *ours* is two module instances and the slices that read their outputs, and
//! every number in them is a fact the table already states: `VIDEO_OUT` and `MACHINE_OUT` are the
//! packing, and `M::CLOCKS` names the nets.
//!
//! So this renders a `.vh` that `core_top.v` includes inside its module. The widths are computed,
//! which is the point: a port that changes in Spade changes here, and a fragment whose width no
//! longer matches the compiled module is caught by
//! [`super::core_top::tests`] rather than by Quartus silently truncating a bus.

use std::fmt::Write as _;

use soc::{packed_bits, Board, Field, Source, VIDEO_OUT};

/// The Verilog net the carrier drives for a clock domain, as the table names it.
fn net<M: Board>(domain: &str) -> String {
    M::CLOCKS
        .iter()
        .find(|clock| clock.name == domain)
        .map(|clock| match clock.source {
            Source::Pin { pin, .. } => pin.to_string(),
            Source::PllOutput { output, .. } => output.to_string(),
            Source::Pll { from, .. } => from.name.to_string(),
        })
        .unwrap_or_else(|| panic!("{domain}: no such clock in the table"))
}

/// One field's slice of a packed port: `(msb, lsb)`.
fn slice(field: &Field, high: u32, bus: u32) -> (u32, u32) {
    let bits = field.repr.bits(bus);
    (high - 1, high - bits)
}

/// Bits in `core.spade`'s reply: the RVFI port and the trap flag, as `swim build` emits it.
pub const CORE_BITS: u32 = 483;

pub fn render<M: Board>() -> String {
    // Only the Pocket has a carrier to sit in. Every other board is a table that exists to prove
    // the description generalises, and a fragment for a device it never lands on is noise.
    if !M::CLOCKS.iter().any(|clock| clock.name == "pixel") {
        return format!(
            "// {} has no carrier: this file is the Pocket's Spade half, and is empty elsewhere.\n",
            M::NAME
        );
    }
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/soc/src/machine.rs by the `soc` generator — do not edit."
    );
    let _ = writeln!(out, "//");
    let _ = writeln!(out, "// The Spade half of `core_top`: the video generator and the core, and the wires");
    let _ = writeln!(out, "// that read their outputs. Included inside `module core_top`; the APF pins");
    let _ = writeln!(out, "// around it are the carrier's and stay in its own file.");
    out.push('\n');

    // ---------------------------------------------------------------- video
    let video_bits = packed_bits(VIDEO_OUT, M::BUS);
    let _ = writeln!(out, "// video: {{{}}} = {video_bits} bits", names(VIDEO_OUT));
    let _ = writeln!(out, "wire [{}:0] spade_video;", video_bits - 1);
    let _ = writeln!(out, "video spade_video_inst (");
    let _ = writeln!(out, "    .clk_i    ( {} ),", net::<M>("pixel"));
    let _ = writeln!(out, "    .rst_i    ( ~reset_n ),");
    let _ = writeln!(out, "    .output__ ( spade_video )");
    let _ = writeln!(out, ");");
    out.push('\n');

    let mut colour = Vec::new();
    let mut singles = String::new();
    let mut high = video_bits;
    for field in VIDEO_OUT {
        let (msb, lsb) = slice(field, high, M::BUS);
        match field.name {
            "r" | "g" | "b" => colour.push(format!("spade_video[{msb}:{lsb}]")),
            name => {
                let _ = writeln!(singles, "wire vidout_{name} = spade_video[{lsb}];");
            }
        }
        high = lsb;
    }
    let _ = writeln!(out, "wire [23:0] vidout_rgb = {{ {} }};", colour.join(", "));
    out.push_str(&singles);
    let _ = writeln!(out, "wire        vidout_skip = 1'b0;");
    out.push('\n');

    // -------------------------------------------------------------- the core
    //
    // `pocket` is the whole machine — core and bus — but the bus instantiates three preloaded
    // block-RAM windows as byte-lane arrays, and Quartus cannot infer them as M10K yet, so it
    // tries to build ~100k registers and the fit fails. The core alone has no memory: it is the
    // datapath, the register file, the CSRs and the PMP, which is the number this measures.
    let core_bits = CORE_BITS;
    let _ = writeln!(out, "// the core: core.spade, {core_bits} bits of reply and RVFI");
    let _ = writeln!(out, "wire [{}:0] spade_core;", core_bits - 1);
    let _ = writeln!(
        out,
        "// Read by `core_top`'s bridge window at 0x1000_0000, which is what keeps the logic: an"
    );
    let _ = writeln!(
        out,
        "// output nothing reads is an output Quartus deletes, and a deleted core reports 0 ALMs."
    );
    let _ = writeln!(out, "core spade_core_inst (");
    let _ = writeln!(out, "    .clk_i    ( {} ),", net::<M>("core"));
    let _ = writeln!(out, "    .rst_i    ( ~reset_n ),");
    let _ = writeln!(out, "    .ready_i  ( 1'b1 ),");
    let _ = writeln!(out, "    .rdata_i  ( 32'b0 ),");
    let _ = writeln!(out, "    .irq_i    ( 1'b0 ),");
    let _ = writeln!(out, "    .dbg_sel_i( 5'b0 ),");
    let _ = writeln!(out, "    .output__ ( spade_core )");
    let _ = writeln!(out, ");");
    out.push('\n');
    let _ = writeln!(out, "wire soc_trap = spade_core[{}];", 0);
    out
}

fn names(fields: &[Field]) -> String {
    fields
        .iter()
        .map(|field| field.name)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use soc::{Machine, Pocket};

    /// The widths the fragment declares are the widths `swim build` produced, when the generated
    /// Verilog is on disk. That is the check that matters: a Spade port that grows and a fragment
    /// that does not is a bus Quartus truncates without a word.
    #[test]
    fn the_instances_match_the_modules_they_instantiate() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(verilog) = std::fs::read_to_string(root.join("riscv/build/spade.sv")) else {
            return; // no build yet; `make verify` has one
        };

        let text = render::<Pocket>();
        for (module, width) in [
            ("video", packed_bits(VIDEO_OUT, Pocket::BUS)),
            // The fragment instantiates the core, not the whole machine: the bus brings
            // preloaded memories that Quartus cannot infer as M10K yet, and a fit that tries is
            // a register explosion rather than a number.
            ("core", CORE_BITS),
        ] {
            let declared =
                port_width(&verilog, module).unwrap_or_else(|| panic!("{module}: not in spade.sv"));
            assert_eq!(declared, width, "{module}: the fragment says {width} bits");
            assert!(
                text.contains(&format!("wire [{}:0] spade_", width - 1)),
                "{module}: the fragment declares the same width"
            );
        }
    }

    /// `module <name> (… output[N:0] output__ …)`, from the generated Verilog.
    fn port_width(verilog: &str, module: &str) -> Option<u32> {
        let start = verilog.find(&format!("module {module} ("))?;
        let end = start + verilog[start..].find(");")?;
        let body = &verilog[start..end];
        let at = body.find("output[")?;
        let rest = &body[at + "output[".len()..];
        let colon = rest.find(':')?;
        let msb: u32 = rest[..colon].parse().ok()?;
        Some(msb + 1)
    }
}
