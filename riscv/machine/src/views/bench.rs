//! The testbench view: where a packed struct's fields actually sit.
//!
//! Benches used to slice `out[50:19]` by hand, and broke twice when a field was added. The
//! offsets are computed here from the same `DEVICE_OUT` list the Spade view emits, so a
//! bench cannot describe a wire it does not have.

use std::fmt::Write as _;

use machine::{bus_bits, Field, DEVICE_OUT};

pub fn render() -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/machine/src/spec.rs by the `machine` crate — do not edit."
    );
    let _ = writeln!(out, "//");
    let _ = writeln!(
        out,
        "// Where each field of the device interface sits, and how to say it out loud."
    );
    let _ = writeln!(
        out,
        "// Include from a bench: `include \"../bench/device_io.vh\""
    );
    out.push('\n');

    let total = bus_bits();
    let _ = writeln!(out, "localparam DEVICE_BITS = {total};");
    out.push('\n');

    let mut offset = total;
    for f in DEVICE_OUT {
        let hi = offset - 1;
        let lo = offset - f.repr.bits();
        let _ = writeln!(out, "localparam DEVOUT_{}_MSB = {hi};", upper(f.name));
        let _ = writeln!(out, "localparam DEVOUT_{}_LSB = {lo};", upper(f.name));
        offset = lo;
    }

    out.push('\n');
    let _ = writeln!(
        out,
        "// One line per transaction, in names rather than bits."
    );
    let _ = writeln!(out, "task automatic describe_out;");
    let _ = writeln!(out, "    input [DEVICE_BITS-1:0] v;");
    let _ = writeln!(out, "    input [31:0] addr;");
    let _ = writeln!(out, "    begin");
    let mut args = Vec::new();
    for f in DEVICE_OUT {
        args.push(label(f));
    }
    let _ = writeln!(
        out,
        "        $display(\"%08x  {}\", addr, {});",
        fmt_specs(),
        args.join(", ")
    );
    let _ = writeln!(out, "    end");
    let _ = writeln!(out, "endtask");
    out
}

fn upper(name: &str) -> String {
    name.to_ascii_uppercase()
}

/// The format string's placeholders, in field order.
fn fmt_specs() -> String {
    let mut parts = Vec::new();
    for f in DEVICE_OUT {
        parts.push(match f.repr {
            machine::Repr::Bool => format!("{} %0d", f.name),
            machine::Repr::Word => format!("{} %08x", f.name),
            machine::Repr::Byte => format!("{} %s", f.name),
        });
    }
    parts.join(" ")
}

/// The value for one field: a slice, or `Option`'s tag and payload turned into text.
fn label(f: &Field) -> String {
    let up = upper(f.name);
    match f.repr {
        machine::Repr::Bool | machine::Repr::Word => format!("v[DEVOUT_{up}_MSB:DEVOUT_{up}_LSB]"),
        machine::Repr::Byte => format!(
            "v[DEVOUT_{up}_MSB] ? $sformatf(\"%02x\", v[DEVOUT_{up}_LSB+7:DEVOUT_{up}_LSB]) : \"none\""
        ),
    }
}
