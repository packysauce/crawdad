//! The RTL view: one bit per region, and the bases the bus subtracts.

use std::fmt::Write as _;

use crate::views::{banner, hex32};
use machine::{Machine, ADDR_SPACE};

pub fn render<M: Machine>() -> String {
    let mut out = String::new();
    banner::<M>(&mut out, "//");
    out.push('\n');

    let _ = writeln!(
        out,
        "// One bit per region, plus a fall-through. Exactly one is true for any"
    );
    let _ = writeln!(out, "// address; the bus ANDs them with the CPU's request.");
    let _ = writeln!(out, "struct Decode {{");
    for r in M::REGIONS {
        let _ = writeln!(out, "    {}: bool,", r.name);
    }
    let _ = writeln!(out, "    unmapped: bool,");
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(out, "#[no_mangle]");
    let _ = writeln!(out, "entity bus_decode(addr: uint<32>) -> Decode {{");
    for r in M::REGIONS {
        let _ = writeln!(out, "    let {}: bool = {};", r.name, span(r.base, r.size));
    }
    let mapped: Vec<&str> = M::REGIONS.iter().map(|r| r.name).collect();
    let _ = writeln!(out, "    let mapped: bool = {};", mapped.join(" || "));
    let _ = writeln!(out, "    Decode {{");
    for r in M::REGIONS {
        let _ = writeln!(out, "        {}: {},", r.name, r.name);
    }
    let _ = writeln!(out, "        unmapped: !mapped,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(
        out,
        "// Region bases, so the bus turns an address into a device-local offset"
    );
    let _ = writeln!(
        out,
        "// with a subtraction instead of a second copy of the map."
    );
    let _ = writeln!(out, "struct RegionBases {{");
    for r in M::REGIONS {
        let _ = writeln!(out, "    {}: uint<32>,", r.name);
    }
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(out, "fn region_bases() -> RegionBases {{");
    let _ = writeln!(out, "    RegionBases {{");
    for r in M::REGIONS {
        let _ = writeln!(out, "        {}: {},", r.name, hex32(r.base));
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out
}

/// The comparison that is true for an address inside `[base, base + size)`.
fn span(base: u32, size: u32) -> String {
    let end = base as u64 + size as u64;
    match (base, end == ADDR_SPACE) {
        (0, true) => "true".to_string(),
        (0, false) => format!("addr < {}", hex32(end as u32)),
        (lo, true) => format!("addr >= {}", hex32(lo)),
        (lo, false) => format!("(addr >= {}) && (addr < {})", hex32(lo), hex32(end as u32)),
    }
}
