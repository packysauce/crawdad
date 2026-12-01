//! The report, as data.
//!
//! One model, any number of renderers: `views/page` draws it as a tree for the published page
//! and the webview, and `sim/ui` draws the same value with gpui for the window. Neither invents its own facts, and
//! nothing here spells a region, a clock or a field by hand — it all comes from the [`Layout`]
//! and from the repository the [`Facts`] were read out of.
//!
//! This module is host-only: it needs `std`, and the kernel never asks for it.

use crate::facts::Facts;
use crate::spec::{Clock, Kind, Layout, Region, Source, DEVICE_OUT};

/// How many finished slices the plan lists before the ones still ahead.
const RECENT_BUILT: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The SoC's own name, from its `Layout`.
    pub name: &'static str,
    pub tagline: String,
    pub regions: Vec<RegionRow>,
    pub clocks: Vec<ClockRow>,
    pub interrupts: Vec<IrqRow>,
    pub fields: Vec<FieldRow>,
    /// Bits in the packed device interface, summed from `fields`.
    pub bus_bits: u32,
    /// The plan, oldest first: finished slices then the ones still ahead.
    pub plan: Vec<PlanRow>,
    /// Spade files and lines under `riscv/src`.
    pub spade_files: usize,
    pub spade_lines: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionRow {
    pub name: &'static str,
    pub kind: Kind,
    pub base: u32,
    pub size: u32,
    /// `Some` when a device answers for the region on the bus.
    pub device: Option<&'static str>,
    pub doc: &'static str,
    pub registers: Vec<(&'static str, u32, u16)>,
}

impl RegionRow {
    pub fn end(&self) -> u32 {
        self.base + (self.size - 1)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClockRow {
    pub name: &'static str,
    pub hz: u32,
    /// `clk_74a` for a pin, `core x2 / 1` for a PLL branch.
    pub source: String,
    pub doc: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IrqRow {
    pub name: &'static str,
    pub code: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldRow {
    pub name: &'static str,
    pub bits: u32,
    pub note: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanRow {
    pub title: String,
    pub change: String,
    /// False for a slice that is described but not built.
    pub built: bool,
    pub files: usize,
    pub added: usize,
    pub removed: usize,
}

impl Report {
    /// Read the model out of the layout and the repository.
    pub fn of<M: Layout>(facts: &Facts) -> Report {
        let fields: Vec<FieldRow> = DEVICE_OUT
            .iter()
            .map(|f| FieldRow {
                name: f.name,
                bits: f.repr.bits(),
                note: f.repr.note(),
            })
            .collect();
        let bus_bits = fields.iter().map(|f| f.bits).sum();

        let spade = facts.count("riscv/src", &["spade"]);
        let regions: Vec<RegionRow> = M::REGIONS.iter().map(region_row).collect();
        let clocks: Vec<ClockRow> = M::CLOCKS.iter().map(clock_row).collect();

        let devices = regions.iter().filter(|r| r.device.is_some()).count();
        let tagline = format!(
            "{} regions, {devices} of them answered by a device, on {} clock{}",
            regions.len(),
            clocks.len(),
            if clocks.len() == 1 { "" } else { "s" }
        );

        // What is built first, then what is planned: a journey rather than a log. Within each,
        // the order jj reports it, which is the order the stack was written in.
        let rows: Vec<PlanRow> = facts
            .stack
            .iter()
            .filter(|c| !c.title.starts_with("(no description)"))
            .map(|c| PlanRow {
                title: c.title.clone(),
                change: c.change.clone(),
                built: !c.empty,
                files: c.files,
                added: c.added,
                removed: c.removed,
            })
            .collect();
        // A page, not an archive: the recent built slices, then everything ahead.
        let mut built: Vec<PlanRow> = rows.iter().filter(|p| p.built).cloned().collect();
        built.reverse();
        let recent = built.len().saturating_sub(RECENT_BUILT);
        let mut plan: Vec<PlanRow> = built.split_off(recent);
        plan.extend(rows.into_iter().filter(|p| !p.built));

        Report {
            name: M::NAME,
            tagline,
            interrupts: M::IRQS
                .iter()
                .map(|i| IrqRow {
                    name: i.name,
                    code: i.code,
                })
                .collect(),
            regions,
            clocks,
            fields,
            bus_bits,
            plan,
            spade_files: spade.files,
            spade_lines: spade.lines,
        }
    }

    pub fn built(&self) -> usize {
        self.plan.iter().filter(|p| p.built).count()
    }

    pub fn ahead(&self) -> usize {
        self.plan.iter().filter(|p| !p.built).count()
    }
}

fn region_row(r: &Region) -> RegionRow {
    RegionRow {
        name: r.name,
        kind: r.kind,
        base: r.base,
        size: r.size,
        device: r.device,
        doc: r.doc,
        registers: r
            .registers
            .iter()
            .map(|g| (g.name, g.offset, g.width))
            .collect(),
    }
}

fn clock_row(c: &Clock) -> ClockRow {
    let source = match c.source {
        Source::Pin(pin) => pin.to_string(),
        Source::Pll { from, mult, div } => format!("{from} ×{mult} ÷{div}"),
    };
    ClockRow {
        name: c.name,
        hz: c.hz,
        source,
        doc: c.doc,
    }
}

/// `7_425` for 74_250_000 at three decimals of a MHz.
pub fn mhz(hz: u32) -> String {
    let whole = hz / 1_000_000;
    let frac = (hz % 1_000_000) / 1_000;
    if frac == 0 {
        format!("{whole} MHz")
    } else {
        format!("{whole}.{frac:03} MHz")
    }
}

/// `16 KiB` from a byte count.
pub fn size(bytes: u32) -> String {
    for (unit, div) in [("GiB", 1 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10)] {
        if bytes >= div && bytes.is_multiple_of(div) {
            return format!("{} {unit}", bytes / div);
        }
    }
    format!("{bytes} B")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::Crawdad;

    fn facts() -> Facts {
        Facts::collect(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(2)
                .unwrap(),
        )
    }

    #[test]
    fn the_model_agrees_with_the_layout() {
        let report = Report::of::<Crawdad>(&facts());
        assert_eq!(report.regions.len(), Crawdad::REGIONS.len());
        assert_eq!(report.clocks.len(), Crawdad::CLOCKS.len());
        assert_eq!(report.interrupts.len(), Crawdad::IRQS.len());
        assert_eq!(report.name, Crawdad::NAME);

        // Every byte of the bus interface is accounted for exactly once.
        assert_eq!(report.bus_bits, crate::spec::bus_bits());
        assert_eq!(
            report.fields.iter().map(|f| f.bits).sum::<u32>(),
            report.bus_bits
        );

        // The tagline counts what the layout says, not a number typed beside it.
        let devices = Crawdad::REGIONS
            .iter()
            .filter(|r| r.device.is_some())
            .count();
        assert!(report.tagline.contains(&format!("{devices} of them")));
    }

    #[test]
    fn a_region_ends_where_it_says() {
        let report = Report::of::<Crawdad>(&facts());
        for (row, region) in report.regions.iter().zip(Crawdad::REGIONS) {
            assert_eq!(row.end(), region.base + region.size - 1);
            assert_eq!(row.device, region.device);
        }
    }

    #[test]
    fn sizes_and_frequencies_read_like_units() {
        assert_eq!(size(0x4000), "16 KiB");
        assert_eq!(size(0x0400_0000), "64 MiB");
        assert_eq!(mhz(74_250_000), "74.250 MHz");
        assert_eq!(mhz(12_288_000), "12.288 MHz");
        assert_eq!(mhz(1_000_000), "1 MHz");
    }
}
