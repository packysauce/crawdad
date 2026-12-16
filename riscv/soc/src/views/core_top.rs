//! The carrier's top, the half that is ours: two Spade entities and the wires that unpack them.
//!
//! `board/pocket/src/fpga/core/core_top.v` is Analogue's file — the APF pins, the I2S silence
//! generator, the bridge and the PLL wizard are theirs, and transcribing them would be a copy that
//! goes stale. What is *ours* is two module instances and the slices that read their outputs, and
//! every number in them is a fact the table already states: `VIDEO_OUT` and `MACHINE_OUT` are the
//! packing, and each entity is clocked by a **domain type** — `domains::crawdad::Pixel` for the
//! video generator, `domains::crawdad::Core` for the machine — so the net that clocks an instance
//! comes from the domain's own `CLOCK` and not from a string looked up in the table at render time.
//!
//! So this renders a `.vh` that `core_top.v` includes inside its module. The widths are computed,
//! which is the point: a port that changes in Spade changes here, and a fragment whose width no
//! longer matches the compiled module is caught by [`tests`] rather than by Quartus silently
//! truncating a bus.

use std::fmt::Write as _;

use soc::machine::domains::crawdad;
use soc::{packed_bits, Board, Clock, Domain, Field, Source, MACHINE_OUT, VIDEO_OUT};

/// The Verilog net the carrier drives for a clock domain: the pin it is on, the PLL output that
/// makes it, or — for a clock derived from another — the parent's name.
fn net(clock: Clock<'static>) -> String {
    match clock.source {
        Source::Pin { pin, .. } => pin.to_string(),
        Source::PllOutput { output, .. } => output.to_string(),
        Source::Pll { from, .. } => from.name.to_string(),
    }
}

/// One field's slice of a packed port: `(msb, lsb)`.
fn slice(field: &Field, high: u32, bus: u32) -> (u32, u32) {
    let bits = field.repr.bits(bus);
    (high - 1, high - bits)
}

pub fn render<M: Board>() -> String {
    // Only the Pocket has a carrier to sit in. Every other board is a table that exists to prove
    // the description generalises, and a fragment for a device it never lands on is noise. The
    // probe is the video domain's own clock, so there is no second spelling of its name here.
    if !M::CLOCKS
        .iter()
        .any(|clock| clock.name == <crawdad::Pixel as Domain>::CLOCK.name)
    {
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
    let _ = writeln!(
        out,
        "    .clk_i    ( {} ),",
        net(<crawdad::Pixel as Domain>::CLOCK)
    );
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

    // ------------------------------------------------------------ the machine
    //
    // The whole thing, not just the datapath: `pocket` is the core and the bus, and the bus holds
    // the block RAM the program is already loaded into, so this is the design that *runs*.
    //
    // Its packed output goes to the bridge window at `0x1000_0000`, where the host reads `tx`,
    // `halt` and `trap` out of it. That read is what keeps the machine in the fit: an output
    // nothing reads is an output Quartus deletes, and a deleted machine reports 0 ALMs.
    let machine_bits = packed_bits(MACHINE_OUT, M::BUS);
    let _ = writeln!(out, "// the machine: machine.spade's `pocket`, {machine_bits} bits packed");
    let _ = writeln!(out, "wire [{}:0] spade_machine;", machine_bits - 1);
    let _ = writeln!(out, "pocket spade_machine_inst (");
    let _ = writeln!(
        out,
        "    .clk_i    ( {} ),",
        net(<crawdad::Core as Domain>::CLOCK)
    );
    let _ = writeln!(out, "    .rst_i    ( ~reset_n ),");
    // Where a person is: the APF's button word, the low `PAD` bits of it. `core_top.v` already has
    // `cont1_key` as a port — the carrier collects it from the built-in buttons or from whatever the
    // dock translated into them — and this is the wire that had nowhere to go.
    let _ = writeln!(
        out,
        "    .keys_i   ( cont1_key[{}:0] ),",
        soc::PAD - 1
    );
    let _ = writeln!(out, "    .output__ ( spade_machine )");
    let _ = writeln!(out, ");");
    out.push('\n');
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
        assert!(
            text.contains(&format!(".keys_i   ( cont1_key[{}:0] )", soc::PAD - 1)),
            "the pad is wired at the carrier's width:\n{text}"
        );
        for (module, width) in [
            ("video", packed_bits(VIDEO_OUT, Pocket::BUS)),
            // The machine, whole: core and bus. The carrier instantiates `pocket`, so `pocket`'s
            // packed port is the number that has to agree.
            ("pocket", packed_bits(MACHINE_OUT, Pocket::BUS)),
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
