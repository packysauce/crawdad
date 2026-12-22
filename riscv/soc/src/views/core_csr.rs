//! The core's CSR addresses, rendered from the instruction set's own table.
//!
//! `core.spade` wrote eight addresses out by hand — `let CSR_MSTATUS: uint<12> = 0x300;` and
//! seven more, plus `0x344` twice as a bare number — while `isa::Csr::address` had all eight. Two
//! spellings of an address is the shape of bug this repository keeps paying for: one of them gets
//! edited.
//!
//! The addresses are the only part of a CSR that is data. What each one *does* is behaviour, and
//! stays in the core.

use std::fmt::Write as _;

use isa::{Csr, CSRS};
use soc::Board;

use crate::views::banner;

/// The field's name in the generated struct: `Csr::Mstatus` is `mstatus`.
///
/// The PMP file is a range rather than a list, so it is not here — the bank addresses it by
/// arithmetic on `pmp::CONFIG_BASE`, which is the table's answer, not a number to copy.
fn field(csr: Csr) -> String {
    format!("{csr:?}").to_ascii_lowercase()
}

pub fn render<M: Board>() -> String {
    let mut out = String::new();
    banner::<M>(&mut out, "//");
    out.push('\n');

    let _ = writeln!(
        out,
        "// The CSRs this machine has, by the address the encoding carries. One field per entry"
    );
    let _ = writeln!(
        out,
        "// of `isa::CSRS`, so a register added there arrives here and an address cannot be"
    );
    let _ = writeln!(out, "// written down twice.");
    let _ = writeln!(out, "pub struct CsrAddrs {{");
    for csr in CSRS {
        let _ = writeln!(out, "    {}: uint<12>,", field(*csr));
    }
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(out, "pub fn csr_addresses() -> CsrAddrs {{");
    let _ = writeln!(out, "    CsrAddrs {{");
    for csr in CSRS {
        let _ = writeln!(
            out,
            "        {}: 0x{:03x},",
            field(*csr),
            csr.address()
        );
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_field_per_csr_with_the_table_s_address() {
        let out = render::<soc::machine::Pocket>();
        for csr in CSRS {
            assert!(
                out.contains(&format!("    {}: uint<12>,", field(*csr))),
                "no field for {csr:?}:\n{out}"
            );
            assert!(
                out.contains(&format!("        {}: 0x{:03x},", field(*csr), csr.address())),
                "wrong address for {csr:?} ({:#x}):\n{out}",
                csr.address()
            );
        }
        // and nothing else: the struct is exactly the table, not the table plus a favourite
        assert_eq!(out.matches(": uint<12>,").count(), CSRS.len(), "{out}");
    }

    /// The field name is what the CSR file unit reads, and the two must agree. The unit is the
    /// only consumer, so this is the join.
    #[test]
    fn the_core_reads_the_rendered_names() {
        let unit = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../src/csr_file.spade"
        ))
        .expect("the CSR file unit's Spade");
        for csr in CSRS {
            assert!(
                unit.contains(&format!("csr.{}", field(*csr))),
                "csr_file.spade never reads `csr.{}` ({csr:?})",
                field(*csr)
            );
        }
    }
}
