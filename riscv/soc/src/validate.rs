//! What a machine has to satisfy before anything is generated from it.
//!
//! [`check`] is a `const fn`, so the table in `spec.rs` is verified by the compiler: a
//! machine that cannot exist does not build. The same function backs `machine --check`,
//! which can name the offending region — something the const evaluator cannot do, because
//! it cannot format.
//!
//! The numbers a check measures against are the machine's own, read through [`Space`], so a
//! check and the machine it checks cannot disagree about how wide a word is.

use crate::spec::{fetch, lanes, space, Clock, Irq, Kind, Layout, Region, Source};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Invalid {
    pub what: &'static str,
    pub region: Option<usize>,
    pub irq: Option<usize>,
}

impl Invalid {
    const fn at_region(what: &'static str, region: usize) -> Invalid {
        Invalid {
            what,
            region: Some(region),
            irq: None,
        }
    }

    const fn at_irq(what: &'static str, irq: usize) -> Invalid {
        Invalid {
            what,
            region: None,
            irq: Some(irq),
        }
    }

    const fn whole(what: &'static str) -> Invalid {
        Invalid {
            what,
            region: None,
            irq: None,
        }
    }
}

/// The numbers a check needs, derived from a machine so the two cannot disagree about them.
#[derive(Clone, Copy)]
pub struct Space {
    /// Bits in a word, which is the width a register is aligned by.
    pub xlen: u32,
    /// Bytes in a word: the alignment of a word access.
    pub lanes: u32,
    /// Bytes in an instruction: the alignment of a fetch.
    pub fetch: u32,
    /// The highest address plus one.
    pub addr_space: u64,
}

impl Space {
    /// The numbers a machine derives, read from the machine.
    pub const fn of<M: Layout>() -> Space {
        Space {
            xlen: M::XLEN,
            lanes: lanes::<M>(),
            fetch: fetch::<M>(),
            addr_space: space::<M>(),
        }
    }
}

/// Check the machine this crate ships.
pub const fn check<M: Layout>() -> Result<(), Invalid> {
    check_parts(M::REGIONS, M::IRQS, M::CLOCKS, Space::of::<M>())
}

pub const fn check_parts(
    regions: &[Region],
    irqs: &[Irq],
    clocks: &[Clock],
    space: Space,
) -> Result<(), Invalid> {
    if regions.is_empty() {
        return Err(Invalid::whole("no regions"));
    }

    let mut i = 0;
    while i < regions.len() {
        let r = regions[i];

        if r.size == 0 || !r.size.is_power_of_two() {
            return Err(Invalid::at_region("size is not a power of two", i));
        }
        if !r.base.is_multiple_of(r.size) {
            return Err(Invalid::at_region("base is not aligned to its size", i));
        }
        // Unreachable while bases are aligned to sizes (the sum can only reach 2^32);
        // kept as a guard for the day that rule is relaxed.
        if r.base as u64 + r.size as u64 > space.addr_space {
            return Err(Invalid::at_region("ends past the 32-bit address space", i));
        }
        if !is_ident(r.name) {
            return Err(Invalid::at_region("name is not a lowercase identifier", i));
        }
        if matches!(r.kind, Kind::Mmio) && r.device.is_none() {
            return Err(Invalid::at_region("an mmio region has no device", i));
        }
        if let Some(path) = r.device {
            if !is_device_path(path) {
                return Err(Invalid::at_region("device is not a module path", i));
            }
        }

        let mut j = 0;
        while j < r.registers.len() {
            let reg = r.registers[j];
            if !is_ident(reg.name) {
                return Err(Invalid::at_region(
                    "register name is not a lowercase identifier",
                    i,
                ));
            }
            if !is_width(reg.width) {
                return Err(Invalid::at_region(
                    "register width is not 8, 16, 32 or 64",
                    i,
                ));
            }
            let bytes = reg.width as u32 / 8;
            if reg.offset + bytes > r.size {
                return Err(Invalid::at_region("register falls outside the region", i));
            }
            if !reg.offset.is_multiple_of(bytes) {
                return Err(Invalid::at_region(
                    "register is not aligned to its width",
                    i,
                ));
            }
            let mut k = 0;
            while k < j {
                let other = r.registers[k];
                if other.offset == reg.offset {
                    return Err(Invalid::at_region("two registers share an offset", i));
                }
                if str_eq(other.name, reg.name) {
                    return Err(Invalid::at_region("two registers share a name", i));
                }
                k += 1;
            }
            j += 1;
        }

        let mut k = 0;
        while k < i {
            let other = regions[k];
            if str_eq(other.name, r.name) {
                return Err(Invalid::at_region("two regions share a name", i));
            }
            let (a0, a1) = (other.base as u64, other.base as u64 + other.size as u64);
            let (b0, b1) = (r.base as u64, r.base as u64 + r.size as u64);
            if a0 < b1 && b0 < a1 {
                return Err(Invalid::at_region("region overlaps another", i));
            }
            k += 1;
        }

        i += 1;
    }

    let mut i = 0;
    while i < irqs.len() {
        let a = irqs[i];
        if !is_ident(a.name) {
            return Err(Invalid::at_irq(
                "interrupt name is not a lowercase identifier",
                i,
            ));
        }
        let mut j = 0;
        while j < i {
            let b = irqs[j];
            if b.code == a.code {
                return Err(Invalid::at_irq("two interrupts share a code", i));
            }
            if str_eq(b.name, a.name) {
                return Err(Invalid::at_irq("two interrupts share a name", i));
            }
            j += 1;
        }
        i += 1;
    }

    if clocks.is_empty() {
        return Err(Invalid::whole("no clocks"));
    }
    let mut i = 0;
    while i < clocks.len() {
        let c = clocks[i];
        if !is_ident(c.name) || c.hz == 0 {
            return Err(Invalid::whole("a clock has a bad name or no frequency"));
        }
        if let Source::Pll { from, .. } = c.source {
            let mut found = false;
            let mut k = 0;
            while k < clocks.len() {
                if str_eq(clocks[k].name, from) {
                    found = true;
                }
                k += 1;
            }
            if !found {
                return Err(Invalid::whole(
                    "a PLL is fed by a clock that does not exist",
                ));
            }
        }
        let mut j = 0;
        while j < i {
            if str_eq(clocks[j].name, c.name) {
                return Err(Invalid::whole("two clocks share a name"));
            }
            j += 1;
        }
        i += 1;
    }

    // Every region runs on a clock that exists; silence means the first one.
    let mut i = 0;
    while i < regions.len() {
        if let Some(name) = regions[i].clock {
            let mut found = false;
            let mut k = 0;
            while k < clocks.len() {
                if str_eq(clocks[k].name, name) {
                    found = true;
                }
                k += 1;
            }
            if !found {
                return Err(Invalid::at_region(
                    "region names a clock that does not exist",
                    i,
                ));
            }
        }
        i += 1;
    }

    Ok(())
}

/// Names are generated as identifiers in Spade and Rust, so they have to be identifiers.
const fn is_ident(name: &str) -> bool {
    ident_from(name.as_bytes(), 0, name.len())
}

/// `console::console` — the module path the generated bus calls.
const fn is_device_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b':' {
            if i + 1 >= bytes.len() || bytes[i + 1] != b':' {
                return false;
            }
            if !ident_from(bytes, start, i) {
                return false;
            }
            i += 2;
            start = i;
        } else {
            i += 1;
        }
    }
    ident_from(bytes, start, bytes.len())
}

const fn ident_from(bytes: &[u8], start: usize, end: usize) -> bool {
    if start >= end || !bytes[start].is_ascii_lowercase() {
        return false;
    }
    let mut i = start + 1;
    while i < end {
        let b = bytes[i];
        if !(b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
            return false;
        }
        i += 1;
    }
    true
}

/// `str::eq` is not a const fn; this is.
pub(crate) const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

const fn is_width(width: u16) -> bool {
    matches!(width, 8 | 16 | 32 | 64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{clock, irq, region, register, Crawdad, KiB, Layout, Register};

    const CLOCKS: &[Clock] = &[clock("core", 1, Source::Pin("pin"))];

    /// The friendly spelling lives in the `machine` binary (the lib is `no_std`), so the
    /// tests build their own here.
    fn describe(bad: Invalid, regions: &[Region], irqs: &[Irq]) -> String {
        let mut out = String::from(bad.what);
        if let Some(i) = bad.region {
            let r = regions[i];
            out.push_str(&format!(" in region {} at {:#010x}", r.name, r.base));
        }
        if let Some(i) = bad.irq {
            out.push_str(&format!(" in interrupt {}", irqs[i].name));
        }
        out
    }

    fn why(regions: &[Region], irqs: &[Irq]) -> String {
        let bad = check_parts(regions, irqs, CLOCKS, Space::of::<Crawdad>()).unwrap_err();
        describe(bad, regions, irqs)
    }

    #[test]
    fn the_real_machine_is_valid() {
        check::<Crawdad>().unwrap_or_else(|bad| {
            panic!(
                "the shipped machine is invalid: {}",
                describe(bad, Crawdad::REGIONS, Crawdad::IRQS)
            )
        });
        let names: Vec<&str> = Crawdad::REGIONS.iter().map(|r| r.name).collect();
        assert_eq!(
            names,
            ["bram", "console", "timer", "exit", "mailbox", "sdram"]
        );
        assert_eq!(Crawdad::REGIONS[2].registers.len(), 2);
        // every mmio region names a device; the ram ones may not
        for r in Crawdad::REGIONS {
            if matches!(r.kind, Kind::Mmio) {
                assert!(r.device.is_some(), "{} has no device", r.name);
            }
        }
    }

    #[test]
    fn rejects_overlapping_regions() {
        let regions = [
            region("a").at(0x0000_0000).size(0x2000),
            region("b").at(0x0000_1000).size(0x1000),
        ];
        assert!(why(&regions, &[]).contains("overlaps"));
    }

    #[test]
    fn accepts_adjacent_regions() {
        let regions = [
            region("a").at(0x0000_0000).size(0x1000),
            region("b").at(0x0000_1000).size(0x1000),
        ];
        assert!(check_parts(&regions, &[], CLOCKS, Space::of::<Crawdad>()).is_ok());
    }

    #[test]
    fn rejects_a_misaligned_base() {
        let regions = [region("a").at(0x1000).size(0x4000)];
        assert!(why(&regions, &[]).contains("not aligned"));
    }

    #[test]
    fn rejects_a_size_that_is_not_a_power_of_two() {
        let regions = [region("a").at(0x0000_0000).size(3 * KiB)];
        assert!(why(&regions, &[]).contains("power of two"));
    }

    #[test]
    fn accepts_a_region_that_ends_at_the_top() {
        // base + size == 2^32: the last byte of the address space is inside the region.
        let regions = [region("a").at(0xe000_0000).size(0x2000_0000)];
        assert!(
            check_parts(&regions, &[], CLOCKS, Space::of::<Crawdad>()).is_ok(),
            "{}",
            why(&regions, &[])
        );
        assert_eq!(regions[0].end(), u32::MAX);
    }

    #[test]
    fn rejects_a_register_outside_its_region() {
        const REGS: &[Register] = &[register("r").at(0xffc).width(64)];
        let regions = [region("a").at(0x0000_0000).size(0x1000).registers(REGS)];
        assert!(why(&regions, &[]).contains("outside"));
    }

    #[test]
    fn rejects_two_registers_on_one_offset() {
        const REGS: &[Register] = &[
            register("r").at(0x0).width(32),
            register("s").at(0x0).width(32),
        ];
        let regions = [region("a").at(0x0000_0000).size(0x1000).registers(REGS)];
        assert!(why(&regions, &[]).contains("share an offset"));
    }

    #[test]
    fn accepts_regions_of_different_shapes() {
        // Nothing caps the number of registers per region any more: this is the reason
        // the table is a trait instead of a fixed-capacity builder.
        const REGS: &[Register] = &[
            register("r0").at(0x00).width(32),
            register("r1").at(0x04).width(32),
            register("r2").at(0x08).width(32),
            register("r3").at(0x0c).width(32),
            register("r4").at(0x10).width(32),
            register("r5").at(0x14).width(32),
            register("r6").at(0x18).width(32),
            register("r7").at(0x1c).width(32),
            register("r8").at(0x20).width(32),
            register("r9").at(0x24).width(32),
        ];
        let regions = [region("a").at(0x0000_0000).size(0x1000).registers(REGS)];
        assert!(
            check_parts(&regions, &[], CLOCKS, Space::of::<Crawdad>()).is_ok(),
            "{}",
            why(&regions, &[])
        );
    }

    #[test]
    fn rejects_two_regions_with_one_name() {
        let regions = [
            region("a").at(0x0000_0000).size(0x1000),
            region("a").at(0x0000_2000).size(0x1000),
        ];
        assert!(why(&regions, &[]).contains("share a name"));
    }

    #[test]
    fn rejects_a_name_that_is_not_an_identifier() {
        let regions = [region("not-a-name").at(0x0000_0000).size(0x1000)];
        assert!(why(&regions, &[]).contains("identifier"));
    }

    #[test]
    fn rejects_an_mmio_region_without_a_device() {
        let regions = [region("console")
            .at(0x0000_0000)
            .size(0x1000)
            .kind(Kind::Mmio)];
        assert!(why(&regions, &[]).contains("no device"));
    }

    #[test]
    fn rejects_a_device_that_is_not_a_path() {
        let regions = [region("console")
            .at(0x0000_0000)
            .size(0x1000)
            .kind(Kind::Mmio)
            .device("console")];
        assert!(
            check_parts(&regions, &[], CLOCKS, Space::of::<Crawdad>()).is_ok(),
            "a bare name is a path of one"
        );

        let bad = [region("console")
            .at(0x0000_0000)
            .size(0x1000)
            .kind(Kind::Mmio)
            .device("Console::console")];
        assert!(why(&bad, &[]).contains("module path"));
    }

    #[test]
    fn rejects_a_region_on_a_clock_that_does_not_exist() {
        let regions = [region("a").at(0x0000_0000).size(0x1000).clock("bogus")];
        assert!(why(&regions, &[]).contains("clock that does not exist"));
    }

    #[test]
    fn accepts_a_region_on_a_declared_clock() {
        let regions = [region("a").at(0x0000_0000).size(0x1000).clock("core")];
        assert!(check_parts(&regions, &[], CLOCKS, Space::of::<Crawdad>()).is_ok());
    }

    #[test]
    fn rejects_a_pll_fed_by_nothing() {
        let clocks = [
            clock("core", 1, Source::Pin("pin")),
            clock(
                "fast",
                2,
                Source::Pll {
                    from: "nope",
                    mult: 2,
                    div: 1,
                },
            ),
        ];
        let regions = [region("a").at(0x0000_0000).size(0x1000)];
        assert!(check_parts(&regions, &[], &clocks, Space::of::<Crawdad>())
            .unwrap_err()
            .what
            .contains("PLL"));
    }

    #[test]
    fn rejects_two_interrupts_with_one_code() {
        let regions = [region("a").at(0x0000_0000).size(0x1000)];
        let irqs = [irq("a").code(7), irq("b").code(7)];
        assert!(why(&regions, &irqs).contains("share a code"));
    }

    #[test]
    fn names_the_region_in_the_message() {
        let regions = [region("bram").at(0x0000_1000).size(0x4000)];
        assert!(why(&regions, &[]).contains("bram"));
    }
}
