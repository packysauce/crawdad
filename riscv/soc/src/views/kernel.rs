//! The kernel view: the same numbers as `pub const`, so the kernel never spells an
//! address out by hand.

use std::fmt::Write as _;

use crate::views::{banner, rust_hex, upper};
use soc::Board;

pub fn render<M: Board>() -> String {
    let mut out = String::new();
    banner::<M>(&mut out, "//");
    out.push('\n');

    for r in M::REGIONS {
        let name = upper(&r.name());
        let _ = writeln!(out, "/// {}", r.doc);
        let _ = writeln!(out, "pub const {name}_BASE: u32 = {};", rust_hex(r.base.word()));
        let _ = writeln!(out, "pub const {name}_SIZE: u32 = {};", rust_hex(r.size));
        let rights = r.rights.expect("region has no requested rights");
        let _ = writeln!(out, "/// Requested policy; not evidence of hardware enforcement.");
        let _ = writeln!(
            out,
            "pub const {name}_RIGHTS: crate::machine::Rights = crate::machine::Rights::new({}, {}, {});",
            rights.read, rights.write, rights.execute
        );
        for reg in r.registers {
            out.push('\n');
            let _ = writeln!(out, "/// {}", reg.doc);
            let _ = writeln!(
                out,
                "pub const {name}_{}: u32 = {};",
                upper(reg.name),
                rust_hex(reg.offset)
            );
        }
        out.push('\n');
    }

    // Frequencies, for anyone who has to turn a cycle count into a duration.
    for c in M::CLOCKS {
        let _ = writeln!(out, "/// {}", c.doc);
        let _ = writeln!(out, "pub const CLK_{}_HZ: u32 = {};", upper(c.name), c.hz());
        out.push('\n');
    }

    for irq in M::IRQS {
        let _ = writeln!(out, "/// {}", irq.doc);
        let _ = writeln!(
            out,
            "pub const IRQ_{}: u32 = {};",
            upper(irq.name),
            irq.code()
        );
        out.push('\n');
    }

    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_rights_follow_every_region() {
        let output = render::<soc::Pocket>();
        for region in soc::Pocket::REGIONS {
            let rights = region.rights.unwrap();
            assert!(output.contains(&format!(
                "pub const {}_RIGHTS: crate::machine::Rights = crate::machine::Rights::new({}, {}, {});",
                upper(&region.name()), rights.read, rights.write, rights.execute
            )));
        }
        assert!(output.contains("Requested policy; not evidence of hardware enforcement."));
        assert!(output.contains(
            "FRAMEBUFFER0_RIGHTS: crate::machine::Rights = crate::machine::Rights::new(false, true, false)"
        ));
        assert!(output.contains(
            "MEMORY1_RIGHTS: crate::machine::Rights = crate::machine::Rights::new(true, true, false)"
        ));
    }
}
