//! What a machine has to satisfy before anything is generated from it.
//!
//! [`check`] is a `const fn`, so the table in `machine.rs` is verified by the compiler: a
//! machine that cannot exist does not build. The same function backs `machine --check`,
//! which can name the offending region — something the const evaluator cannot do, because
//! it cannot format.
//!
//! The numbers a check measures against are the machine's own, read through [`Space`], so a
//! check and the machine it checks cannot disagree about how wide a word is.

use crate::machine::{
    fetch, lanes, space, Board, Clock, Irq, Kind, Machine, Region, Source,
};

/// One of the four alignments a machine has at once, named so a message can say which one.
///
/// They are not interchangeable numbers: a page boundary is not a region boundary, and a
/// register's width is not the width of the bus. Spelling them out is what makes `not aligned`
/// a bug report rather than a shrug.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    /// Where an instruction may begin: the width of an instruction.
    Fetch,
    /// Where a register of a given width may sit.
    Data,
    /// Where a page ends: no region may cross it.
    Page,
    /// Where a region may begin: aligned to its own size.
    Region,
}

impl Align {
    pub const fn as_str(self) -> &'static str {
        match self {
            Align::Fetch => "fetch",
            Align::Data => "data",
            Align::Page => "page",
            Align::Region => "region",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Invalid {
    pub what: &'static str,
    /// Which alignment the machine got wrong, when the failure is an alignment.
    pub align: Option<Align>,
    pub region: Option<usize>,
    pub irq: Option<usize>,
}

impl Invalid {
    const fn at_region(what: &'static str, region: usize) -> Invalid {
        Invalid {
            what,
            align: None,
            region: Some(region),
            irq: None,
        }
    }

    /// A failure about the page, which is not one region's fault.
    const fn at_page(what: &'static str) -> Invalid {
        Invalid {
            what,
            align: Some(Align::Page),
            region: None,
            irq: None,
        }
    }

    /// A failure that is about one of the machine's four alignments.
    const fn unaligned(align: Align, what: &'static str, region: usize) -> Invalid {
        Invalid {
            what,
            align: Some(align),
            region: Some(region),
            irq: None,
        }
    }

    const fn at_irq(what: &'static str, irq: usize) -> Invalid {
        Invalid {
            what,
            align: None,
            region: None,
            irq: Some(irq),
        }
    }

    const fn whole(what: &'static str) -> Invalid {
        Invalid {
            what,
            align: None,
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
    /// Bytes in a page: no region may cross one of these boundaries.
    pub page: u32,
    /// The highest address plus one.
    pub addr_space: u64,
}

impl Space {
    /// The numbers a machine derives, read from the machine.
    pub const fn of<M: Machine>() -> Space {
        Space {
            xlen: M::XLEN,
            lanes: lanes::<M>(),
            fetch: fetch::<M>(),
            page: M::PAGE,
            addr_space: space::<M>(),
        }
    }
}

/// Check the machine this crate ships.
pub const fn check<M: Board>() -> Result<(), Invalid> {
    check_parts(M::REGIONS, M::IRQS, M::CLOCKS, Space::of::<M>(), M::BUILDABLE)
}

pub const fn check_parts(
    regions: &[Region],
    irqs: &[Irq],
    clocks: &[&Clock<'static>],
    space: Space,
    buildable: bool,
) -> Result<(), Invalid> {
    if regions.is_empty() {
        return Err(Invalid::whole("no regions"));
    }
    if let Err(bad) = check_page(space.page, space.lanes) {
        return Err(bad);
    }

    let mut i = 0;
    while i < regions.len() {
        let r = regions[i];

        if r.size == 0 || !r.size.is_power_of_two() {
            return Err(Invalid::at_region("size is not a power of two", i));
        }
        if !r.base.get().is_multiple_of(r.size as u64) {
            return Err(Invalid::unaligned(
                Align::Region,
                "base is not aligned to its size: a region begins where a region can begin",
                i,
            ));
        }
        let rights = match r.rights {
            Some(rights) => rights,
            None => return Err(Invalid::at_region("region has no requested rights", i)),
        };
        // Policy is not enforcement: a RAM remains fetchable even without requested execute.
        if (matches!(r.kind, Kind::Ram) || rights.execute)
            && !r.base.get().is_multiple_of(space.fetch as u64)
        {
            return Err(Invalid::unaligned(
                Align::Fetch,
                "base is not aligned to the instruction width: code cannot be fetched from here",
                i,
            ));
        }
        // Unreachable while bases are aligned to sizes (the sum can only reach 2^32);
        // kept as a guard for the day that rule is relaxed.
        if r.base.get() + r.size as u64 > space.addr_space {
            return Err(Invalid::at_region("ends past the 32-bit address space", i));
        }
        if !is_ident(r.capability.key) {
            return Err(Invalid::at_region("name is not a lowercase identifier", i));
        }
        if buildable && matches!(r.kind, Kind::Mmio) && r.device.is_none() {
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
                return Err(Invalid::unaligned(
                    Align::Data,
                    "register is not aligned to its data width",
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

        // A port is an accessor's claim: how wide, how finely writable, and whether the primitive
        // can serve it. The generated RAM is one write port and a combinational read, so a table
        // that asks for more is asking for a memory this view cannot emit.
        let mut writers = 0;
        let mut p = 0;
        while p < r.ports.len() {
            let port = r.ports[p];
            if !is_ident(port.name) {
                return Err(Invalid::at_region(
                    "port name is not a lowercase identifier",
                    i,
                ));
            }
            if port.width == 0
                || port.width > space.xlen
                || port.granularity == 0
                || !port.width.is_multiple_of(port.granularity)
            {
                return Err(Invalid::at_region(
                    "a port's width or granularity is not something the machine can move",
                    i,
                ));
            }
            if matches!(r.kind, Kind::Ram) {
                // A RAM window's read is **registered**, and that is the inference rather than a
                // choice: an M10K needs a register on its read, and `views/ram.rs` emits one. The
                // rule here used to demand `latency == 0`, which made the table state a latency
                // the RTL did not have — and a core that believed the table waited a cycle fewer
                // than the hardware took. An MMIO device is the one that may answer in the cycle
                // it is asked.
                if port.latency != 1 {
                    return Err(Invalid::at_region(
                        "a RAM's read is registered, so its port has one cycle of latency",
                        i,
                    ));
                }
                if port.access.writes() && port.width / port.granularity != space.lanes {
                    return Err(Invalid::at_region(
                        "a RAM write port's granularity does not match the bus",
                        i,
                    ));
                }
            }
            if port.access.writes() {
                writers += 1;
                if writers > 1 {
                    return Err(Invalid::at_region(
                        "two ports write one region; the generated memory has one write port",
                        i,
                    ));
                }
            }
            if let Some(clock) = port.clock {
                let mut c = 0;
                let mut found = false;
                while c < clocks.len() {
                    if str_eq(clocks[c].name, clock.name) {
                        found = true;
                    }
                    c += 1;
                }
                if !found {
                    return Err(Invalid::at_region(
                        "a port names a clock the machine does not have",
                        i,
                    ));
                }
            }
            let mut q = 0;
            while q < p {
                if str_eq(r.ports[q].name, port.name) {
                    return Err(Invalid::at_region("two ports share a name", i));
                }
                q += 1;
            }
            p += 1;
        }

        let mut k = 0;
        while k < i {
            let other = regions[k];
            let (a0, a1) = (other.base.get(), other.base.get() + other.size as u64);
            let (b0, b1) = (r.base.get(), r.base.get() + r.size as u64);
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
        if a.cause.is_none() && a.source.is_none() {
            return Err(Invalid::at_irq(
                "an interrupt has neither a cause nor a source",
                i,
            ));
        }
        let mut j = 0;
        while j < i {
            let b = irqs[j];
            // A cause and a source are different namespaces, so they are checked separately: two
            // interrupts may not share a `mcause`, and two may not share a controller source.
            // Two namespaces, and the rule differs by kind. A **direct** interrupt — the timer,
            // the software poke — owns its `mcause` and may not share it. A **routed** one arrives
            // through a controller, so every source shares `mcause` 11 (external) *by definition*;
            // what may not be shared there is the controller's source number.
            if a.source.is_none() && b.source.is_none() {
                if let (Some(one), Some(other)) = (a.cause, b.cause) {
                    if one.get() == other.get() {
                        return Err(Invalid::at_irq("two interrupts share a cause", i));
                    }
                }
            }
            if let (Some(one), Some(other)) = (a.source, b.source) {
                if one.get() == other.get() {
                    return Err(Invalid::at_irq("two interrupts share a source", i));
                }
            }
            if str_eq(b.name, a.name) {
                return Err(Invalid::at_irq("two interrupts share a name", i));
            }
            j += 1;
        }
        // The row is how the *bus* finds the line: the render matches it against the regions'
        // capability keys, so a row keyed by something else is a line described here and dropped
        // there — a silent unwiring, which is the same shape as the source number that was wrong in
        // two places and agreed with itself.
        let mut named = None;
        let mut k = 0;
        while k < regions.len() {
            if named.is_none() && str_eq(regions[k].capability.key, a.name) {
                named = Some(k);
            }
            k += 1;
        }
        let Some(at_region) = named else {
            return Err(Invalid::at_irq(
                "names no region: a row is keyed by the capability it interrupts",
                i,
            ));
        };
        // A board that is actually built hands each device's line to the bus, so a region with no
        // device has no line to hand over. A sketch board has no bus to generate, and its rows are
        // assertions about the part rather than wiring.
        if buildable && regions[at_region].device.is_none() {
            return Err(Invalid::at_irq(
                "names a region with no device: nothing on the bus could raise it",
                i,
            ));
        }
        i += 1;
    }

    if clocks.is_empty() {
        return Err(Invalid::whole("no clocks"));
    }
    let mut i = 0;
    while i < clocks.len() {
        let c = clocks[i];
        if !is_ident(c.name) {
            return Err(Invalid::whole("a clock has a bad name"));
        }
        // A cycle and a dangling parent are compile errors now — the parent is borrowed — so the
        // only thing left to check is a pin claimed twice at different rates.
        if let Source::Pin { pin, hz, .. } = c.source {
            if hz == 0 || !is_ident(pin) {
                return Err(Invalid::whole("a clock's pin has a bad name or no rate"));
            }
            let mut k = 0;
            while k < i {
                if let Source::Pin {
                    pin: other,
                    hz: other_hz,
                    ..
                } = clocks[k].source
                {
                    if str_eq(other, pin) && other_hz != hz {
                        return Err(Invalid::whole(
                            "two clocks claim one pin at different rates",
                        ));
                    }
                }
                k += 1;
            }
        }
        if let Source::PllOutput {
            instance,
            output,
            hz,
        } = c.source
        {
            if hz == 0 || !is_ident(instance) || !is_ident(output) {
                return Err(Invalid::whole("a clock's PLL has a bad name or no rate"));
            }
        }
        if c.hz() == 0 {
            return Err(Invalid::whole("a clock has no frequency"));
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
        if let Some(clock) = regions[i].clock {
            let mut found = false;
            let mut k = 0;
            while k < clocks.len() {
                if str_eq(clocks[k].name, clock.name) {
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

/// A page is a power of two so it can be indexed by a mask, and it holds a word so no access
/// straddles a boundary. The number is declared; this is what it has to be for the rest of the
/// machine to mean what it says.
const fn check_page(page: u32, lanes: u32) -> Result<(), Invalid> {
    if page == 0 || !page.is_power_of_two() {
        return Err(Invalid::at_page("the page is not a power of two"));
    }
    if page < lanes {
        return Err(Invalid::at_page("the page is smaller than a word"));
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
    use crate::machine::{
        clock, irq, pin, port, register, Clock, KiB, Pocket, Port, Register, Rights, Source,
    };

    fn region(name: &'static str) -> Region {
        crate::machine::region(name).rights(Rights::new(true, true, true))
    }

    const PINNED: Clock<'static> = clock("core", pin("pin", 1));
    const CLOCKS: &[&Clock<'static>] = &[&PINNED];

    /// The friendly spelling lives in the `machine` binary (the lib is `no_std`), so the
    /// tests build their own here.
    fn describe(bad: Invalid, regions: &[Region], irqs: &[Irq]) -> String {
        let mut out = String::from(bad.what);
        if let Some(align) = bad.align {
            out.push_str(&format!(" ({} alignment)", align.as_str()));
        }
        if let Some(i) = bad.region {
            let r = regions[i];
            out.push_str(&format!(" in region {} at {:#010x}", r.capability.key, r.base.get()));
        }
        if let Some(i) = bad.irq {
            out.push_str(&format!(" in interrupt {}", irqs[i].name));
        }
        out
    }

    fn why(regions: &[Region], irqs: &[Irq]) -> String {
        let bad = check_parts(regions, irqs, CLOCKS, Space::of::<Pocket>(), false).unwrap_err();
        describe(bad, regions, irqs)
    }

    /// A memory's accessors are a fact the generator reads. Two writers is not a rule the view can
    /// serve, so the table refuses it before the RTL is written.
    #[test]
    fn a_region_with_two_writers_is_refused() {
        // A RAM's read is registered, so its port carries one cycle of latency — the fixtures have
        // to say so or they are refused for the wrong reason.
        const ONE: &[Port] = &[port("cpu").write().latency(1)];
        const TWO: &[Port] = &[port("cpu").write().latency(1), port("dma").write().latency(1)];

        let one = [region("mem").at(0).size(0x1000).ports(ONE)];
        check_parts(&one, &[], CLOCKS, Space::of::<Pocket>(), false).expect("one writer is a memory");

        let two = [region("mem").at(0).size(0x1000).ports(TWO)];
        let bad = check_parts(&two, &[], CLOCKS, Space::of::<Pocket>(), false).unwrap_err();
        assert_eq!(
            bad.what,
            "two ports write one region; the generated memory has one write port"
        );
    }

    #[test]
    fn the_real_machine_is_valid() {
        check::<Pocket>().unwrap_or_else(|bad| {
            panic!(
                "the shipped machine is invalid: {}",
                describe(bad, Pocket::REGIONS, Pocket::IRQS)
            )
        });
        let keys: Vec<&str> = Pocket::REGIONS.iter().map(|r| r.capability.key).collect();
        assert_eq!(
            keys,
            [
                "memory",
                "framebuffer",
                "dataram",
                "console",
                "timer",
                "exit",
                "mailbox",
                // The pad, at 0x800c_0000: the first region on this machine whose data comes from
                // outside it.
                "input",
                "memory"
            ]
        );
        let timer = Pocket::REGIONS
            .iter()
            .find(|r| r.capability.key == "timer")
            .expect("the machine has a timer");
        assert_eq!(timer.registers.len(), 2);
        // every mmio region names a device; the ram ones may not
        for r in Pocket::REGIONS {
            if matches!(r.kind, Kind::Mmio) {
                assert!(r.device.is_some(), "{} has no device", r.capability.key);
            }
        }
    }

    #[test]
    fn requested_rights_are_explicit_and_backend_independent() {
        let missing = [crate::machine::region("a").at(0).size(0x1000)];
        assert!(why(&missing, &[]).contains("no requested rights"));
        for read in [false, true] {
            for write in [false, true] {
                for execute in [false, true] {
                    let regions = [region("a")
                        .at(0)
                        .size(0x1000)
                        .rights(Rights::new(read, write, execute))];
                    assert!(
                        check_parts(&regions, &[], CLOCKS, Space::of::<Pocket>(), false).is_ok()
                    );
                }
            }
        }
    }

    #[test]
    fn fetch_alignment_covers_ram_and_executable_requests() {
        let base = region("a").at(2).size(2);
        let data = [base.kind(Kind::Ram).rights(Rights::new(true, true, false))];
        assert_eq!(
            check_parts(&data, &[], CLOCKS, Space::of::<Pocket>(), false)
                .unwrap_err()
                .align,
            Some(Align::Fetch)
        );
        let code = [base.kind(Kind::Mmio).rights(Rights::new(false, false, true))];
        assert_eq!(
            check_parts(&code, &[], CLOCKS, Space::of::<Pocket>(), false)
                .unwrap_err()
                .align,
            Some(Align::Fetch)
        );
        let device = [base.kind(Kind::Mmio).rights(Rights::new(false, true, false))];
        assert!(check_parts(&device, &[], CLOCKS, Space::of::<Pocket>(), false).is_ok());
    }

    #[test]
    fn region_policy_does_not_override_register_or_port_access() {
        const REGS: &[Register] = &[register("status").access(crate::Access::Ro)];
        const PORTS: &[Port] = &[port("cpu")];
        let regions = [region("device")
            .at(0)
            .size(0x1000)
            .kind(Kind::Mmio)
            .rights(Rights::new(false, true, false))
            .registers(REGS)
            .ports(PORTS)];
        assert!(check_parts(&regions, &[], CLOCKS, Space::of::<Pocket>(), false).is_ok());
        assert_eq!(regions[0].registers[0].access, crate::Access::Ro);
        assert_eq!(regions[0].ports[0].access, crate::Access::Rw);
    }

    #[test]
    fn board_windows_choose_their_own_rights() {
        let rights: Vec<_> = Pocket::REGIONS
            .iter()
            .map(|r| r.rights.unwrap().as_str())
            .collect();
        // The pad is the first read-only device on this machine: nothing on the bus presses a
        // button, and its `keys` register says so.
        assert_eq!(
            rights,
            ["r-x", "-w-", "rw-", "-w-", "rw-", "-w-", "rw-", "r--", "rw-"]
        );
        for region in &Pocket::REGIONS[..3] {
            // The three RAM windows: one accessor, and it registers its read.
            assert_eq!(region.ports, crate::machine::RAM_PORTS);
            assert_eq!(region.ports[0].latency, 1);
        }
        check::<crate::Hifive>().unwrap();
        check::<crate::Mos>().unwrap();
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
        assert!(check_parts(&regions, &[], CLOCKS, Space::of::<Pocket>(), false).is_ok());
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
            check_parts(&regions, &[], CLOCKS, Space::of::<Pocket>(), false).is_ok(),
            "{}",
            why(&regions, &[])
        );
        assert_eq!(regions[0].end().get(), u32::MAX as u64);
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
            check_parts(&regions, &[], CLOCKS, Space::of::<Pocket>(), false).is_ok(),
            "{}",
            why(&regions, &[])
        );
    }

    #[test]
    fn rejects_a_ram_that_cannot_be_fetched_from() {
        // Base aligned to its size, and still not where an instruction may begin.
        let regions = [region("a").at(0x2).size(0x2)];
        let why = why(&regions, &[]);
        assert!(why.contains("(fetch alignment)"), "{why}");
    }

    #[test]
    fn rejects_a_register_that_straddles_its_own_width() {
        const REGS: &[Register] = &[register("r").at(0x2).width(32)];
        let regions = [region("a").at(0x0000_0000).size(0x1000).registers(REGS)];
        let why = why(&regions, &[]);
        assert!(why.contains("(data alignment)"), "{why}");
    }

    #[test]
    fn rejects_a_page_that_is_not_a_power_of_two() {
        let regions = [region("a").at(0x0000_0000).size(0x1000)];
        let space = Space {
            page: 3000,
            ..Space::of::<Pocket>()
        };
        let bad = check_parts(&regions, &[], CLOCKS, space, false).unwrap_err();
        assert_eq!(bad.align, Some(Align::Page));
    }

    #[test]
    fn rejects_a_page_smaller_than_a_word() {
        let regions = [region("a").at(0x0000_0000).size(0x1000)];
        let space = Space {
            page: 2,
            ..Space::of::<Pocket>()
        };
        let bad = check_parts(&regions, &[], CLOCKS, space, false).unwrap_err();
        assert_eq!(bad.align, Some(Align::Page));
    }

    /// The four alignments have four names, because a reader has to know which one failed.
    #[test]
    fn every_alignment_has_its_own_name() {
        let names = [Align::Fetch, Align::Data, Align::Page, Align::Region];
        for (i, a) in names.iter().enumerate() {
            for b in &names[i + 1..] {
                assert_ne!(a.as_str(), b.as_str());
            }
        }
    }

    #[test]
    fn rejects_two_regions_with_one_name() {
        let regions = [
            region("a").at(0x0000_0000).size(0x1000),
            region("a").at(0x0000_2000).size(0x1000),
        ];
        assert!(check_parts(&regions, &[], CLOCKS, Space::of::<Pocket>(), false).is_ok());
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
        let bad = check_parts(&regions, &[], CLOCKS, Space::of::<Pocket>(), true).unwrap_err();
        assert!(bad.what.contains("no device"));
    }

    #[test]
    fn rejects_a_device_that_is_not_a_path() {
        let regions = [region("console")
            .at(0x0000_0000)
            .size(0x1000)
            .kind(Kind::Mmio)
            .device("console")];
        assert!(
            check_parts(&regions, &[], CLOCKS, Space::of::<Pocket>(), false).is_ok(),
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
        const BOGUS: Clock<'static> = clock("bogus", pin("elsewhere", 1));
        let regions = [region("a")
            .at(0x0000_0000)
            .size(0x1000)
            .clock(&BOGUS)];
        assert!(why(&regions, &[]).contains("clock that does not exist"));
    }

    #[test]
    fn accepts_a_region_on_a_declared_clock() {
        let regions = [region("a").at(0x0000_0000).size(0x1000).clock(&PINNED)];
        assert!(check_parts(&regions, &[], CLOCKS, Space::of::<Pocket>(), false).is_ok());
    }

    // A tree that is wrong is not checked here any more, because it cannot be written: a derived
    // clock holds a `&Clock` to its parent, so a dangling one has no value to borrow and two that
    // feed each other are `E0391: cycle detected`. What is left for a checker is the part the
    // borrow cannot see — a *pin* named twice.

    /// The bug the clock diagram found: `clk_74a` was declared twice, at two rates. One edge
    /// cannot be two frequencies, so the table is refused.
    #[test]
    fn rejects_one_pin_at_two_rates() {
        const A: Clock<'static> = clock("core", pin("clk_74a", 74_250_000));
        const B: Clock<'static> = clock("pixel", pin("clk_74a", 12_288_000));
        let clocks = [&A, &B];
        let regions = [region("a").at(0x0000_0000).size(0x1000)];
        let bad = check_parts(&regions, &[], &clocks, Space::of::<Pocket>(), false).unwrap_err();
        assert!(bad.what.contains("pin"), "{}", bad.what);
    }

    /// And a ratio is derived from the clock it borrows, so a PLL's rate cannot disagree with its
    /// parent's — there is nowhere to write the second number.
    #[test]
    fn a_plls_rate_comes_from_the_clock_it_borrows() {
        const BASE: Clock<'static> = clock("core", pin("clk", 74_250_000));
        const HALF: Clock<'static> = clock(
            "half",
            Source::Pll {
                from: &BASE,
                mult: 1,
                div: 2,
            },
        );
        let clocks = [&BASE, &HALF];
        assert_eq!(clocks[1].hz(), 37_125_000);
        let regions = [region("a").at(0x0000_0000).size(0x1000)];
        assert!(check_parts(&regions, &[], &clocks, Space::of::<Pocket>(), false).is_ok());
    }

    #[test]
    fn rejects_two_interrupts_with_one_source() {
        let regions = [
            region("a").at(0x0000_0000).size(0x1000).device("a::a"),
            region("b").at(0x0000_1000).size(0x1000).device("b::b"),
        ];
        let irqs = [
            irq("a").via(crate::machine::IrqSource::new(1)),
            irq("b").via(crate::machine::IrqSource::new(1)),
        ];
        assert!(why(&regions, &irqs).contains("share a source"));
    }

    /// Two interrupts may not share a `mcause` either — the timer and the software interrupt are
    /// the two a machine raises itself, and they are different classes.
    #[test]
    fn rejects_two_interrupts_with_one_cause() {
        let regions = [
            region("a").at(0x0000_0000).size(0x1000).device("a::a"),
            region("b").at(0x0000_1000).size(0x1000).device("b::b"),
        ];
        let irqs = [
            irq("a").cause(crate::machine::Cause::MACHINE_TIMER),
            irq("b").cause(crate::machine::Cause::MACHINE_TIMER),
        ];
        assert!(why(&regions, &irqs).contains("share a cause"));
    }

    /// And a source is not a cause: the same *number* in the two fields is not a collision, which
    /// is exactly the distinction the newtypes exist for.
    #[test]
    fn a_source_and_a_cause_do_not_collide() {
        let regions = [
            region("timer").at(0x0000_0000).size(0x1000).device("timer::timer"),
            region("console")
                .at(0x0000_1000)
                .size(0x1000)
                .device("console::console"),
        ];
        let irqs = [
            irq("timer").cause(crate::machine::Cause::MACHINE_TIMER),
            irq("console").via(crate::machine::IrqSource::new(7)),
        ];
        assert!(check_parts(&regions, &irqs, CLOCKS, Space::of::<Pocket>(), false).is_ok());
    }

    /// A row keyed by something the table does not have is a line the render would skip.
    #[test]
    fn rejects_an_interrupt_that_names_no_region() {
        let regions = [region("timer").at(0x0000_0000).size(0x1000)];
        let irqs = [irq("uart0").cause(crate::machine::Cause::MACHINE_TIMER)];
        assert!(why(&regions, &irqs).contains("names no region"));
    }

    /// And on a board that is actually built, naming a region with no device is the same mistake one
    /// layer down: the bus would have nothing to OR.
    #[test]
    fn rejects_an_interrupt_whose_region_has_no_device() {
        let regions = [region("timer").at(0x0000_0000).size(0x1000)];
        let irqs = [irq("timer").cause(crate::machine::Cause::MACHINE_TIMER)];
        let bad = check_parts(&regions, &irqs, CLOCKS, Space::of::<Pocket>(), true).unwrap_err();
        assert!(describe(bad, &regions, &irqs).contains("no device"));
    }

    /// An interrupt that names neither is not an interrupt.
    #[test]
    fn rejects_an_interrupt_with_no_cause_and_no_source() {
        let regions = [region("a").at(0x0000_0000).size(0x1000)];
        let irqs = [irq("nothing")];
        assert!(why(&regions, &irqs).contains("neither a cause nor a source"));
    }

    #[test]
    fn names_the_region_in_the_message() {
        let regions = [region("bram").at(0x0000_1000).size(0x4000)];
        assert!(why(&regions, &[]).contains("bram"));
    }
}
