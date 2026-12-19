//! The RTL view: one bit per region, and the bases the bus subtracts.

use std::fmt::Write as _;

use crate::views::{banner, hex32};
use soc::{Board, Clock, Machine, Region, BUS_OUT, DEVICE_OUT, PAD};

pub fn render<M: Board>() -> String {
    let mut out = String::new();
    banner::<M>(&mut out, "//");
    out.push('\n');

    let _ = writeln!(
        out,
        "// Every device answers in one shape, so the bus never has to know which"
    );
    let _ = writeln!(
        out,
        "// device it is talking to. `tx` is the console's side channel: a device"
    );
    let _ = writeln!(out, "// with nothing to say returns None.");
    // Emitted from the field table: a field added there appears here, and the word is spelled
    // the way this machine spells it.
    let w = crate::views::word::<M>();
    let _ = writeln!(out, "pub struct DeviceOut {{");
    for f in DEVICE_OUT {
        let _ = writeln!(out, "    {}: {},", f.name, f.repr.spade(&w));
    }
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(
        out,
        "// Every region the machine declares must have a device beside this"
    );
    let _ = writeln!(
        out,
        "// file: `src/soc/<module>.spade`. A missing one is a build error;"
    );
    let _ = writeln!(out, "// a region with no device contributes no module.");
    let mut modules: Vec<&str> = M::REGIONS
        .iter()
        .filter_map(|r| r.device)
        .map(|path| path.split("::").next().unwrap_or(path))
        .collect();
    modules.sort_unstable();
    modules.dedup();
    for module in modules {
        let _ = writeln!(out, "mod {module};");
    }
    // The datapath is `pub` so the core, which is a sibling of this module, can read it: the
    // bus and the core are two users of the same generated decode and arithmetic. `core_phase`
    // is the core's alphabet — rendered from `typestate::STATES`, read by `core.spade`.
    let _ = writeln!(out, "pub mod alu;");
    let _ = writeln!(out, "pub mod core_cause;");
    let _ = writeln!(out, "pub mod core_csr;");
    let _ = writeln!(out, "pub mod core_phase;");
    let _ = writeln!(out, "pub mod core_pmp;");
    let _ = writeln!(out, "pub mod decode;");
    let _ = writeln!(out, "pub mod exec;");
    out.push('\n');

    let _ = writeln!(
        out,
        "// One bit per region, plus a fall-through. Exactly one is true for any"
    );
    let _ = writeln!(out, "// address; the bus ANDs them with the CPU's request.");
    let _ = writeln!(out, "struct Decode {{");
    for r in M::REGIONS {
        let _ = writeln!(out, "    {}: bool,", r.name());
    }
    let _ = writeln!(out, "    unmapped: bool,");
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(out, "#[no_mangle]");
    let _ = writeln!(out, "entity bus_decode(addr: {}) -> Decode {{", crate::views::addr::<M>());
    for r in M::REGIONS {
        let _ = writeln!(out, "    let {}: bool = {};", r.name(), span::<M>(r.base.get(), r.size));
    }
    let mapped: Vec<String> = M::REGIONS.iter().map(|r| r.name()).collect();
    let _ = writeln!(out, "    let mapped: bool = {};", mapped.join(" || "));
    let _ = writeln!(out, "    Decode {{");
    for r in M::REGIONS {
        let _ = writeln!(out, "        {}: {},", r.name(), r.name());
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
        let _ = writeln!(out, "    {}: {},", r.name(), crate::views::addr::<M>());
    }
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(out, "fn region_bases() -> RegionBases {{");
    let _ = writeln!(out, "    RegionBases {{");
    for r in M::REGIONS {
        let _ = writeln!(out, "        {}: {},", r.name(), hex32(r.base.word()));
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    bus::<M>(&mut out);
    out
}

/// The clocks the bus has to carry: the machine's first, and every other domain a device actually
/// sits on.
///
/// A machine whose devices are all on one clock carries one clock — the generated RTL is byte for
/// byte what it was before a second domain entered the table. The day a region names another
/// domain, the bus grows a port for it and the Spade build fails until the top is given that edge:
/// the compiler names the file, which is the point.
fn carried(
    regions: &[Region],
    clocks: &[&'static Clock<'static>],
) -> Vec<&'static Clock<'static>> {
    let Some(first) = clocks.first() else {
        return Vec::new();
    };
    let mut out = vec![*first];
    for r in regions {
        for c in std::iter::once(r.clock)
            .chain(r.ports.iter().map(|p| p.clock))
            .flatten()
        {
            if !out.iter().any(|held| held.name == c.name) {
                out.push(c);
            }
        }
    }
    out
}

/// The name a domain's clock arrives on inside the generated bus: `clk` for the machine's first
/// clock, `clk_<domain>` for any other — the same name the carrier's top uses for the net.
fn clock_port(clock: Option<&'static Clock<'static>>, first: Option<&'static Clock<'static>>) -> String {
    match (clock, first) {
        (Some(c), Some(f)) if c.name != f.name => format!("clk_{}", c.name),
        _ => "clk".to_string(),
    }
}

/// The interconnect: the decode above, one instance per device, and a mux.
///
/// All of it is generated because all of it is glue — there is no logic here worth
/// hand-writing, and a region added to the table cannot be forgotten by it.
///
/// Each device is clocked by its *region's* domain, so the clock a device sees is a fact of the
/// table rather than of whoever wrote the instantiation.
fn bus<M: Board>(out: &mut String) {
    let live: Vec<&Region> = M::REGIONS.iter().filter(|r| r.device.is_some()).collect();
    let silent: Vec<&Region> = M::REGIONS.iter().filter(|r| r.device.is_none()).collect();
    let carried = carried(M::REGIONS, M::CLOCKS);
    let first = carried.first().copied();

    out.push('\n');
    let w = crate::views::word::<M>();
    let _ = writeln!(out, "pub struct BusOut {{");
    for f in BUS_OUT {
        let _ = writeln!(out, "    {}: {},", f.name, f.repr.spade(&w));
    }
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(
        out,
        "// The bus: decode, dispatch, mux. Each device sees its own offset,"
    );
    let _ = writeln!(
        out,
        "// not a global address, so a device never has to know where it lives."
    );
    let _ = writeln!(out, "#[no_mangle]");
    let _ = writeln!(out, "pub entity bus(");
    let _ = writeln!(out, "    clk: clock,");
    for clock in carried.iter().skip(1) {
        let _ = writeln!(out, "    {}: clock,", clock_port(Some(clock), first));
    }
    let _ = writeln!(out, "    rst: bool,");
    let _ = writeln!(out, "    valid: bool,");
    let _ = writeln!(out, "    write: bool,");
    let _ = writeln!(out, "    addr: {},", crate::views::addr::<M>());
    let _ = writeln!(out, "    wdata: {},", crate::views::word::<M>());
    let _ = writeln!(out, "    strb: uint<{}>,", M::LANES);
    // The carrier's pad: where a person is. Not part of the request — it is not addressed and it
    // does not answer — so it is a port beside `clk`, and only the device whose row says so sees it.
    let _ = writeln!(out, "    pad: uint<{PAD}>,");
    let _ = writeln!(out, ") -> BusOut {{");
    let _ = writeln!(out, "    let d = inst bus_decode(addr);");
    let _ = writeln!(out, "    let base = region_bases();");
    out.push('\n');

    for r in &live {
        let pad = if r.pad { ", pad" } else { "" };
        let _ = writeln!(
            out,
            "    let {}_out = inst {}({}, rst, valid && d.{}, write, addr -. base.{}, wdata, strb{pad});",
            r.name(),
            r.device.unwrap(),
            clock_port(r.clock, first),
            r.name(),
            r.name()
        );
    }

    out.push('\n');
    if !silent.is_empty() {
        let names: Vec<String> = silent.iter().map(|r| r.name()).collect();
        let _ = writeln!(
            out,
            "    // No device answers for {} yet: the decode still claims the range,",
            names.join(", ")
        );
        let _ = writeln!(
            out,
            "    // so an access there waits rather than landing somewhere else."
        );
    }
    // A machine may declare no devices at all — the tables that exist only to prove the scale
    // does. Nothing is ready and nothing interrupts, which is a true answer rather than an
    // empty expression.
    let terms: Vec<String> = live
        .iter()
        // Not gated by `d`: a device answers a cycle after it was addressed, and `d` is about the
        // address on the bus *now*, which is the next fetch. Each device's own `ready` is already
        // gated by its own decode-and-answer, so the bus ORs them and stops guessing.
        .map(|r| format!("{}_out.ready", r.name()))
        .collect();
    let ready = if terms.is_empty() {
        "false".to_string()
    } else {
        terms.join(" || ")
    };
    let _ = writeln!(out, "    let ready: bool = {ready};");

    // Interrupts are device levels, not responses to the current address on the bus. Each one goes
    // into the bit for the cause its device raises — the `mcause` code, which is what `mip` numbers
    // its bits by — so two devices that raise the same cause are one bit, and the core reads a mask
    // rather than a wire per interrupt.
    //
    // The pairing is the table's: an `Irq` row names a capability, and the region with that key is
    // the device whose line it describes. `validate` refuses a row that names no device, so a line
    // cannot be described and then dropped here.
    let mut terms: Vec<String> = Vec::new();
    for r in &live {
        let Some(row) = M::IRQS.iter().find(|i| i.name == r.capability.key) else {
            // A device with no `Irq` row: it can only ever answer the bus, never interrupt.
            continue;
        };
        let Some(cause) = row.cause else {
            // Routed through a controller, so the controller's line is the one on the bus. A board
            // with no controller has no way to say this, which `validate` is the place to catch.
            continue;
        };
        let Some(bit) = 1u32.checked_shl(cause.get()) else {
            continue;
        };
        terms.push(format!(
            "(if {}_out.irq {{ 0x{bit:08x}u32 }} else {{ 0u32 }})",
            r.name()
        ));
    }
    let irq = if terms.is_empty() {
        "0".to_string()
    } else {
        terms.join(" | ")
    };
    let _ = writeln!(out, "    let irq: uint<32> = {irq};");

    let mut tx_chain = String::new();
    for r in &live {
        tx_chain.push_str(&format!("if d.{} {{ {}_out.tx }} else ", r.name(), r.name()));
    }
    tx_chain.push_str("{ None }");
    let _ = writeln!(out, "    let tx: Option<uint<8>> = {tx_chain};");

    let mut halt_chain = String::new();
    for r in &live {
        halt_chain.push_str(&format!("if d.{} {{ {}_out.halt }} else ", r.name(), r.name()));
    }
    halt_chain.push_str("{ None }");
    let _ = writeln!(out, "    let halt: Option<uint<8>> = {halt_chain};");

    // One-hot OR, not a mux: only the addressed device drives, and each drives zero otherwise.
    let ors: Vec<String> = live
        .iter()
        .map(|r| format!("{}_out.rdata", r.name()))
        .collect();
    let rdata = if ors.is_empty() {
        "0".to_string()
    } else {
        ors.join(" | ")
    };
    let _ = writeln!(out, "    let rdata: {} = {rdata};", crate::views::word::<M>());
    out.push('\n');
    let _ = writeln!(
        out,
        "    BusOut {{ ready: ready, rdata: rdata, irq: irq, tx: tx, halt: halt }}"
    );
    let _ = writeln!(out, "}}");
}

/// The comparison that is true for an address inside `[base, base + size)`.
fn span<M: Machine>(base: u64, size: u32) -> String {
    let end = base + size as u64;
    match (base, end == M::ADDR_SPACE) {
        (0, true) => "true".to_string(),
        (0, false) => format!("addr < {}", hex_addr::<M>(end)),
        (lo, true) => format!("addr >= {}", hex_addr::<M>(lo)),
        (lo, false) => format!(
            "(addr >= {}) && (addr < {})",
            hex_addr::<M>(lo),
            hex_addr::<M>(end)
        ),
    }
}

/// An address constant, in as many hex digits as this machine's address space needs: eight for
/// the machine we build, sixteen once an address does not fit in eight.
fn hex_addr<M: Machine>(v: u64) -> String {
    if M::ADDR_BITS > 32 {
        format!("0x{v:016X}")
    } else {
        hex32(v as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soc::{clock, pin, Source};

    const CORE: Clock<'static> = clock("core", pin("clk", 74_250_000));
    const PIXEL: Clock<'static> = clock(
        "pixel",
        Source::Pll {
            from: &CORE,
            mult: 1,
            div: 6,
        },
    );
    const CLOCKS: &[&Clock<'static>] = &[&CORE, &PIXEL];

    fn device_on(name: &'static str, clock: Option<&'static Clock<'static>>) -> Region {
        let r = soc::region(name)
            .at(0x8000_0000)
            .size(0x1000)
            .kind(soc::Kind::Mmio)
            .device("console");
        match clock {
            Some(c) => r.clock(c),
            None => r,
        }
    }

    /// Every device on the machine's first clock: one clock port, and no port named for a domain
    /// that no device is on. That is what keeps today's generated RTL unchanged.
    #[test]
    fn a_machine_whose_devices_share_one_clock_carries_one_clock() {
        let regions = [device_on("console", None), device_on("timer", Some(&CORE))];
        let clocks = carried(&regions, CLOCKS);
        assert_eq!(clocks.len(), 1);
        assert_eq!(clocks[0].name, "core");
        assert_eq!(clock_port(regions[0].clock, clocks.first().copied()), "clk");
        assert_eq!(clock_port(regions[1].clock, clocks.first().copied()), "clk");
        let pocket = render::<soc::Pocket>();
        assert!(pocket.contains("    clk: clock,\n"), "the bus's one clock port");
        assert!(!pocket.contains("clk_pixel"), "nothing on this machine is on pixel");
    }

    /// A region on a second domain puts that clock on the bus and gives the device the port of its
    /// own domain — the tag, in the emitted RTL.
    #[test]
    fn a_region_on_a_second_domain_puts_that_clock_on_the_bus() {
        let regions = [device_on("console", None), device_on("framebuffer", Some(&PIXEL))];
        let clocks = carried(&regions, CLOCKS);
        assert_eq!(clocks.len(), 2);
        assert_eq!(clocks[1].name, "pixel");
        let first = clocks.first().copied();
        assert_eq!(clock_port(regions[0].clock, first), "clk");
        assert_eq!(clock_port(regions[1].clock, first), "clk_pixel");
    }
}
