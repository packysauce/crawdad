//! The testbench view: where a packed struct's fields actually sit.
//!
//! Benches used to slice `out[50:19]` by hand, and broke twice when a field was added. The
//! offsets are computed here from the same `DEVICE_OUT` list the Spade view emits, so a
//! bench cannot describe a wire it does not have.

use std::fmt::Write as _;

use soc::{bus_bits, Board, Field, BUS_OUT, DEVICE_OUT};

/// Decode bit positions and bounds from the machine's region table.
pub fn region_decode<M: Board>() -> String {
    let mut out = String::from("// Generated from the machine table — do not edit.\n");
    let _ = writeln!(out, "localparam DECODE_BITS = {};", M::REGIONS.len() + 1);
    for (index, region) in M::REGIONS.iter().enumerate() {
        let name = upper(&region.name());
        let bit = M::REGIONS.len() - index;
        let _ = writeln!(out, "localparam [DECODE_BITS-1:0] DECODE_{name} = 1 << {bit};");
        let _ = writeln!(out, "localparam [31:0] REGION_{name}_BASE = 32'h{:08x};", region.base.word());
        let _ = writeln!(out, "localparam [31:0] REGION_{name}_SIZE = 32'h{:08x};", region.size);
    }
    let _ = writeln!(out, "localparam [DECODE_BITS-1:0] DECODE_UNMAPPED = 1;");
    out
}

/// Machine-derived code/data PMP entries for the hardware matcher bench.
pub fn kernel_memory<M: Board>() -> String {
    use hal::protection::{pmp, PolicyRequest, Region};
    let Some(code) = M::REGIONS.iter().find(|r| r.capability.key == "memory" && r.device == Some("bram::bram")) else {
        return "// This machine has no kernel memory layout.\n".to_string();
    };
    let Some(data) = M::REGIONS.iter().find(|r| r.capability.key == "dataram") else {
        return "// This machine has no kernel memory layout.\n".to_string();
    };
    let policy = [code, data].map(|r| PolicyRequest {
        region: Region::new(r.base.get(), r.size as u64).expect("kernel region"),
        rights: r.rights.expect("kernel region rights"),
        context: pmp::Context::MachineLocked,
    });
    let encoded = pmp::encode(&policy, isa::pmp::ENTRIES, true)
        .expect("kernel regions must be representable by Pocket PMP");
    assert_eq!(encoded.len, 2, "each kernel region needs one PMP entry");
    let mut out = String::from("// Generated from the machine table and PMP encoder — do not edit.\n");
    for (name, region, entry) in [
        ("CODE", code, encoded.entries[0]),
        ("DATA", data, encoded.entries[1]),
    ] {
        let _ = writeln!(out, "localparam [31:0] KERNEL_{name}_BASE = 32'h{:08x};", region.base.word());
        let _ = writeln!(out, "localparam [31:0] KERNEL_{name}_SIZE = 32'h{:08x};", region.size);
        let _ = writeln!(out, "localparam [7:0] KERNEL_{name}_CFG = 8'h{:02x};", entry.cfg);
        let _ = writeln!(out, "localparam [31:0] KERNEL_{name}_PMPADDR = 32'h{:08x};", entry.addr);
    }
    out
}

pub fn render<M: Board>() -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/soc/src/machine.rs by the `machine` crate — do not edit."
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

    let total = bus_bits(M::BUS);
    let _ = writeln!(out, "localparam DEVICE_BITS = {total};");
    out.push('\n');

    let mut offset = total;
    for f in DEVICE_OUT {
        let hi = offset - 1;
        let lo = offset - f.repr.bits(M::BUS);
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
        args.push(label("DEVOUT", f));
    }
    let _ = writeln!(
        out,
        "        $display(\"%08x  {}\", addr, {});",
        fmt_specs(DEVICE_OUT),
        args.join(", ")
    );
    let _ = writeln!(out, "    end");
    let _ = writeln!(out, "endtask");
    out
}

/// The core's output struct, in packing order, most significant first: `CoreOut` in
/// `riscv/src/core.spade`. Data, because a bench that slices `output__` by hand is the bug this
/// repo keeps re-learning.
pub const CORE_OUT: &[(&str, u32)] = &[
    ("valid", 1),
    ("write", 1),
    ("addr", 32),
    ("wdata", 32),
    ("strb", 4),
    ("trap", 1),
    ("halted", 1),
    ("pc", 32),
    ("dbg", 32),
    // The RVFI port, in the order `Rvfi` declares it. `riscv-formal` reads these; the benches
    // here only need them to keep the offsets honest.
    ("rvfi_valid", 1),
    ("rvfi_order", 32),
    ("rvfi_insn", 32),
    ("rvfi_trap", 1),
    ("rvfi_halt", 1),
    ("rvfi_intr", 1),
    ("rvfi_pc_rdata", 32),
    ("rvfi_pc_wdata", 32),
    ("rvfi_rs1_addr", 5),
    ("rvfi_rs2_addr", 5),
    ("rvfi_rs1_rdata", 32),
    ("rvfi_rs2_rdata", 32),
    ("rvfi_rd_addr", 5),
    ("rvfi_rd_wdata", 32),
    ("rvfi_mem_addr", 32),
    ("rvfi_rmask", 4),
    ("rvfi_wmask", 4),
    ("rvfi_mem_rdata", 32),
    ("rvfi_mem_wdata", 32),
];

/// The top-level machine output, in packing order, most significant first: `SocOut` in
/// `riscv/src/machine.spade`. The option tags and payloads are separate fields in the packed port.
pub const SOC_OUT: &[(&str, u32)] = &[
    ("tx_tag", 1),
    ("tx_byte", 8),
    ("halt_tag", 1),
    ("halt_code", 8),
    ("trap", 1),
];

/// Where the core's fields sit, for the bench that drives it.
pub fn core_io() -> String {
    flat_io(
        &[
            "",
            "Where each field of the core's output sits. The struct it describes is `CoreOut` in",
            "`riscv/src/core.spade`; a field added there is a field added here and to the bench.",
        ],
        "CORE",
        CORE_OUT,
    )
}

/// Where the register file's output fields sit, for the bench that drives it.
pub fn regfile_io() -> String {
    flat_io(
        &[
            "",
            "Where each field of the register file's output sits. The struct it describes is",
            "`RegfileOut` in `riscv/src/regfile.spade`; a field added there is a field added",
            "here and to the bench.",
        ],
        "REGFILE",
        &[("r1", 32), ("r2", 32), ("dbg", 32)],
    )
}

/// Where the lane unit's output fields sit, for the bench that drives it.
pub fn lanes_io() -> String {
    let access = flat_io(
        &[
            "",
            "Where each field of the lane unit's `Access` sits. The struct it describes is",
            "`Access` in `riscv/src/lanes.spade`.",
        ],
        "LANES_ACCESS",
        &[("bits", 32), ("lanes", 4), ("misaligned", 1), ("size", 3), ("store", 1)],
    );
    let store = flat_io(
        &[
            "",
            "Where each field of the lane unit's `StoreData` sits, in the same include.",
        ],
        "LANES_STORE",
        &[("data", 32), ("strb", 4)],
    );
    format!("{access}\n{store}")
}

/// Where the CSR file's ports sit, for the bench that drives it. The input is one packed
/// struct (`CsrIn`) and the output another (`CsrOut`, whose first field is the nested `Csrs`),
/// so both are flattened in declaration order — the order Spade packs them.
pub fn csr_io() -> String {
    let input = flat_io(
        &[
            "",
            "Where each field of the CSR file's ask sits. The struct it describes is `CsrIn` in",
            "`riscv/src/csr_file.spade`.",
        ],
        "CSRIN",
        &[
            ("op", 7),
            ("addr", 12),
            ("src", 32),
            ("we", 1),
            ("trap_now", 1),
            ("cause", 32),
            ("tval", 32),
            ("epc", 32),
            ("mret", 1),
            ("mip", 32),
            ("pmp_known", 1),
            ("pmp_value", 32),
        ],
    );
    let output = flat_io(
        &[
            "",
            "Where each field of the CSR file's answer sits: the seven registers first (the",
            "nested `Csrs` struct, in declaration order), then the read, the flag and the combine.",
        ],
        "CSRFILE",
        &[
            ("mstatus", 32),
            ("mie", 32),
            ("mtvec", 32),
            ("mscratch", 32),
            ("mepc", 32),
            ("mcause", 32),
            ("mtval", 32),
            ("old", 32),
            ("known", 1),
            ("new", 32),
        ],
    );
    format!("{input}\n{output}")
}

/// Where the RVFI unit's ports sit, for the bench that drives it. The input is one packed
/// struct (`RvfiIn`) and the output the retirement record (`Rvfi`), both flattened in
/// declaration order.
pub fn rvfi_io() -> String {
    let input = flat_io(
        &[
            "",
            "Where each field of the RVFI unit's ask sits. The struct it describes is `RvfiIn` in",
            "`riscv/src/rvfi.spade`.",
        ],
        "RVFIIN",
        &[
            ("valid", 1),
            ("insn", 32),
            ("pc_rdata", 32),
            ("pc_wdata", 32),
            ("rs1_addr", 5),
            ("rs2_addr", 5),
            ("rs1_rdata", 32),
            ("rs2_rdata", 32),
            ("rd_addr", 5),
            ("rd_wdata", 32),
            ("mem_addr", 32),
            ("mem_rmask", 4),
            ("mem_wmask", 4),
            ("mem_rdata", 32),
            ("mem_wdata", 32),
        ],
    );
    let output = flat_io(
        &[
            "",
            "Where each field of the retirement record sits, in the same include.",
        ],
        "RVFI",
        &[
            ("valid", 1),
            ("order", 32),
            ("insn", 32),
            ("trap", 1),
            ("halt", 1),
            ("intr", 1),
            ("pc_rdata", 32),
            ("pc_wdata", 32),
            ("rs1_addr", 5),
            ("rs2_addr", 5),
            ("rs1_rdata", 32),
            ("rs2_rdata", 32),
            ("rd_addr", 5),
            ("rd_wdata", 32),
            ("mem_addr", 32),
            ("mem_rmask", 4),
            ("mem_wmask", 4),
            ("mem_rdata", 32),
            ("mem_wdata", 32),
        ],
    );
    format!("{input}\n{output}")
}

/// Where the bus's output fields sit, for the bus bench.
///
/// A separate set of offsets from `device_io.vh` on purpose: `BusOut` and `DeviceOut` looked
/// alike until the bus's `irq` became a mask, and a bench that used one struct's offsets for the
/// other read every field shifted by 31 bits. The two lists are the two structs.
pub fn bus_io<M: Board>() -> String {
    let fields: Vec<(&str, u32)> = BUS_OUT
        .iter()
        .map(|f| (f.name, f.repr.bits(M::BUS)))
        .collect();
    let mut out = flat_io(
        &[
            "",
            "Where each field of the bus's output sits. The struct it describes is `BusOut` in",
            "`src/soc/main.spade`, which is `/the bus/` and not `/a device/`: its `irq` is a",
            "mask, one bit per `mcause`, because that is how `mip` numbers its bits.",
        ],
        "BUSOUT",
        &fields,
    );

    out.push('\n');
    let _ = writeln!(
        out,
        "// One line per transaction, in names rather than bits."
    );
    let _ = writeln!(out, "task automatic describe_bus_out;");
    let _ = writeln!(out, "    input [BUSOUT_BITS-1:0] v;");
    let _ = writeln!(out, "    input [31:0] addr;");
    let _ = writeln!(out, "    begin");
    let args: Vec<String> = BUS_OUT.iter().map(|f| label("BUSOUT", f)).collect();
    let _ = writeln!(
        out,
        "        $display(\"%08x  {}\", addr, {});",
        fmt_specs(BUS_OUT),
        args.join(", ")
    );
    let _ = writeln!(out, "    end");
    let _ = writeln!(out, "endtask");
    out
}

/// Where the whole machine's output fields sit, for the integration bench.
pub fn soc_io() -> String {
    flat_io(
        &[
            "",
            "Where each field of the machine's output sits. The struct it describes is `SocOut`",
            "in `riscv/src/machine.spade`; option tags and payloads each have their own offset.",
        ],
        "SOC",
        SOC_OUT,
    )
}

fn flat_io(header: &[&str], prefix: &str, fields: &[(&str, u32)]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/soc/src/views/bench.rs by the `machine` crate — do not edit."
    );
    for line in header {
        if line.is_empty() {
            let _ = writeln!(out, "//");
        } else {
            let _ = writeln!(out, "// {line}");
        }
    }
    out.push('\n');

    let total: u32 = fields.iter().map(|(_, bits)| *bits).sum();
    let _ = writeln!(out, "localparam {prefix}_BITS = {total};");
    let _ = writeln!(out);

    let mut offset = total;
    for (name, bits) in fields {
        let hi = offset - 1;
        let lo = offset - *bits;
        let _ = writeln!(out, "localparam {prefix}_{}_MSB = {hi};", upper(name));
        let _ = writeln!(out, "localparam {prefix}_{}_LSB = {lo};", upper(name));
        offset = lo;
    }
    out
}

fn upper(name: &str) -> String {
    name.to_ascii_uppercase()
}

/// The format string's placeholders, in field order.
fn fmt_specs(fields: &[Field]) -> String {
    let mut parts = Vec::new();
    for f in fields {
        parts.push(match f.repr {
            soc::Repr::Bool => format!("{} %0d", f.name),
            soc::Repr::Word => format!("{} %08x", f.name),
            soc::Repr::Octet => format!("{} %02x", f.name),
            soc::Repr::Byte => format!("{} %s", f.name),
        });
    }
    parts.join(" ")
}

/// The value for one field: a slice, or `Option`'s tag and payload turned into text.
fn label(prefix: &str, f: &Field) -> String {
    let up = upper(f.name);
    match f.repr {
        soc::Repr::Bool | soc::Repr::Word | soc::Repr::Octet => {
            format!("v[{prefix}_{up}_MSB:{prefix}_{up}_LSB]")
        }
        soc::Repr::Byte => format!(
            "v[{prefix}_{up}_MSB] ? $sformatf(\"%02x\", v[{prefix}_{up}_LSB+7:{prefix}_{up}_LSB]) : \"none\""
        ),
    }
}
