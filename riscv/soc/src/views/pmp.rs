//! The PMP CSR bank wiring, from the ISA's CSR numbers and Pocket parameters.

use std::fmt::Write as _;

pub fn spade() -> String {
    assert_eq!(
        isa::pmp::GRAIN,
        0,
        "PMP CSR wiring supports grain zero only"
    );
    let mut out = String::from(
        "// Generated from riscv/isa/src/pmp.rs; do not edit.\n\
         use super::pmp::entry;\n\n\
         pub struct BankOut { known: bool, value: uint<32>, configs: [uint<8>; 16], addresses: [uint<32>; 16] }\n\n\
         pub entity bank(clk: clock, rst: bool, address: uint<12>, write: bool, value: uint<32>) -> BankOut {\n",
    );
    out.push_str("    let configs = port();\n");
    out.push_str("    let addresses = port();\n");
    for i in 0..isa::pmp::ENTRIES {
        let next = if i + 1 == isa::pmp::ENTRIES {
            "0u8".to_string()
        } else {
            format!("configs.0[{}]", i + 1)
        };
        let _ = writeln!(
            out,
            "    let e{i} = inst entry(clk, rst, write && address == 0x{:03x}, write && address == 0x{:03x}, trunc(value >> {}), value, 0x{:08x}u32, {next});",
            isa::pmp::CONFIG_BASE + (i / 4) as u32,
            isa::pmp::ADDRESS_BASE + i as u32,
            (i % 4) * 8,
            isa::pmp::ADDRESS_MASK,
        );
    }
    let cfgs = (0..isa::pmp::ENTRIES)
        .map(|i| format!("e{i}.0"))
        .collect::<Vec<_>>()
        .join(", ");
    let _ = writeln!(out, "    set configs.1 = [{cfgs}];");
    let addrs = (0..isa::pmp::ENTRIES)
        .map(|i| format!("e{i}.1"))
        .collect::<Vec<_>>()
        .join(", ");
    let _ = writeln!(out, "    set addresses.1 = [{addrs}];");
    let mut arms = Vec::new();
    for i in 0..isa::pmp::CONFIG_CSRS {
        let n = 4 * i;
        arms.push(format!(
            "address == 0x{:03x} {{ (zext(e{n}.0) | (zext(e{}.0) << 8) | (zext(e{}.0) << 16) | (zext(e{}.0) << 24)) }}",
            isa::pmp::CONFIG_BASE + i as u32, n + 1, n + 2, n + 3
        ));
    }
    for i in 0..isa::pmp::ENTRIES {
        arms.push(format!(
            "address == 0x{:03x} {{ e{i}.1 }}",
            isa::pmp::ADDRESS_BASE + i as u32
        ));
    }
    let _ = writeln!(
        out,
        "    let read: uint<32> = if {} else {{ 0 }};",
        arms.join("\n    else if ")
    );
    let _ = writeln!(
        out,
        "    let known: bool = (address >= 0x{:03x} && address < 0x{:03x}) || (address >= 0x{:03x} && address < 0x{:03x});",
        isa::pmp::CONFIG_BASE, isa::pmp::CONFIG_BASE + isa::pmp::CONFIG_CSRS as u32,
        isa::pmp::ADDRESS_BASE, isa::pmp::ADDRESS_BASE + isa::pmp::ENTRIES as u32,
    );
    out.push_str("    BankOut { known: known, value: read, configs: configs.0, addresses: addresses.0 }\n}\n");
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn address_width_matches_the_pocket_bus() {
        assert_eq!(
            isa::pmp::PHYSICAL_ADDRESS_BITS,
            <soc::Pocket as soc::Machine>::ADDR_BITS
        );
    }
}
