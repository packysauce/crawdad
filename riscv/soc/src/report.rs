//! The report, as data.
//!
//! One model, any number of renderers: `views/page` draws it as a tree for the published page
//! and the webview, and `sim/ui` draws the same value with gpui for the window. Neither invents its own facts, and
//! nothing here spells a region, a clock or a field by hand — it all comes from the [`Board`]
//! and from the repository the [`Facts`] were read out of.
//!
//! This module is host-only: it needs `std`, and the kernel never asks for it.

use crate::facts::Facts;
use crate::machine::{Board, Clock, Kind, Region, Rights, Source, DEVICE_OUT};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The SoC's own name, from its `Board`.
    pub name: &'static str,
    pub tagline: String,
    pub regions: Vec<RegionRow>,
    pub clocks: Vec<ClockRow>,
    pub interrupts: Vec<IrqRow>,
    pub fields: Vec<FieldRow>,
    /// Bits in the packed device interface, summed from `fields`.
    pub bus_bits: u32,
    /// The data bus it is packed from: a field's width is measured in these, so a picture that
    /// lays the word out needs the bus and not the sum.
    pub bus: u32,
    /// Spade files and lines under `riscv/src`.
    pub spade_files: usize,
    pub spade_lines: usize,
    /// Where the image the block RAM starts with came from. A debugger that cannot say which
    /// program it is running is the drift this exists to stop: the editor prints this line, the
    /// RAM view prints the same one, and both read it here.
    pub image: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionRow {
    pub name: String,
    pub kind: Kind,
    /// Requested policy, not a statement of installed protection.
    pub rights: Rights,
    pub base: crate::Addr,
    pub size: u32,
    /// `Some` when a device answers for the region on the bus.
    pub device: Option<&'static str>,
    pub doc: &'static str,
    pub registers: Vec<(&'static str, u32, u16)>,
}

impl RegionRow {
    pub fn end(&self) -> crate::Addr {
        crate::Addr(self.base.get() + (self.size as u64 - 1))
    }
}

/// Where a clock's edge comes from, as a kind.
///
/// The prose is one string either way; *which* sentence it is was being decided by comparing that
/// string with the clock's own name, which is true only for a clock that happens to be called what
/// its pin is called. A kind makes it a fact instead of a coincidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// A pin on the package.
    Pin,
    /// A clock derived from another: a ratio in the table, or a PLL output a wizard makes.
    Derived,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClockRow {
    pub name: &'static str,
    pub hz: u32,
    /// Which kind of source [`ClockRow::source`] names.
    pub origin: Origin,
    /// `clk_74a` for a pin, `core x2 / 1` for a PLL branch, `mf_pllbase::clk_core_12288` for a PLL
    /// output.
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

impl Report {
    /// Read the model out of the layout and the repository.
    pub fn of<M: Board>(facts: &Facts) -> Report {
        let fields: Vec<FieldRow> = DEVICE_OUT
            .iter()
            .map(|f| FieldRow {
                name: f.name,
                bits: f.repr.bits(M::BUS),
                note: f.repr.note(),
            })
            .collect();
        let bus_bits = fields.iter().map(|f| f.bits).sum();

        let spade = facts.count("riscv/src", &["spade"]);
let regions: Vec<RegionRow> = M::REGIONS.iter().map(region_row).collect();
        let clocks: Vec<ClockRow> = M::CLOCKS.iter().map(|c| clock_row(c)).collect();

        let devices = regions.iter().filter(|r| r.device.is_some()).count();
        let tagline = format!(
            "{} regions, {devices} of them answered by a device, on {} clock{}",
            regions.len(),
            clocks.len(),
            if clocks.len() == 1 { "" } else { "s" }
        );

        Report {
            name: M::NAME,
            tagline,
            interrupts: M::IRQS
                .iter()
                .map(|i| IrqRow {
                    name: i.name,
                    code: i.code(),
                })
                .collect(),
            regions,
            clocks,
            fields,
            bus_bits,
            bus: M::BUS,
            spade_files: spade.files,
            spade_lines: spade.lines,
            image: crate::image::source(),
        }
    }
}

fn region_row(r: &Region) -> RegionRow {
    RegionRow {
        name: r.name(),
        kind: r.kind,
        rights: r.rights.expect("region has no requested rights"),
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
    let (origin, source) = match c.source {
        Source::Pin { pin, .. } => (Origin::Pin, pin.to_string()),
        Source::Pll { from, mult, div } => (Origin::Derived, format!("{} ×{mult} ÷{div}", from.name)),
        Source::PllOutput {
            instance, output, ..
        } => (Origin::Derived, format!("{instance}::{output}")),
    };
    ClockRow {
        name: c.name,
        hz: c.hz(),
        origin,
        source,
        doc: c.doc,
    }
}

/// `7_425` for 74_250_000 at three decimals of a MHz.
impl Report {
    /// The same model as the page and the JSON, for a terminal.
    ///
    /// A page is for a reader who has already decided to look; this is for the one who ran a
    /// command and wants to know what the machine is. It is the third renderer of one value, and
    /// it is written here — beside the model — so it cannot format a fact it does not have.
    pub fn text(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("{}\n{}\n\n", self.name, self.tagline));

        out.push_str("regions\n");
        for region in &self.regions {
            let end = region.base.get() + region.size as u64 - 1;
            out.push_str(&format!(
                "  {:#012x}-{:#012x}  {:<5}  {:<12}  {}  {}\n",
                region.base.get(),
                end,
                size(region.size),
                region.kind.as_str(),
                region.name,
                region.device.unwrap_or("—"),
            ));
            for (name, offset, bits) in &region.registers {
                out.push_str(&format!(
                    "      +{offset:#06x}  {name}  {bits} bit{}\n",
                    if *bits == 1 { "" } else { "s" }
                ));
            }
        }

        out.push_str("\nclocks\n");
        for clock in &self.clocks {
            let verb = match clock.origin {
                Origin::Pin => "pin",
                Origin::Derived => "from",
            };
            out.push_str(&format!(
                "  {:<10} {:>12}  {verb} {}\n",
                clock.name,
                mhz(clock.hz),
                clock.source
            ));
        }

        if !self.interrupts.is_empty() {
            out.push_str("\ninterrupts\n");
            for irq in &self.interrupts {
                out.push_str(&format!("  {:<8} cause {}\n", irq.name, irq.code));
            }
        }

        out.push_str(&format!(
            "\nbus  {} bits, packed from {} field{}\n",
            self.bus_bits,
            self.fields.len(),
            if self.fields.len() == 1 { "" } else { "s" }
        ));
        for field in &self.fields {
            out.push_str(&format!(
                "  {:<10} {:>3} bit{}  {}\n",
                field.name,
                field.bits,
                if field.bits == 1 { "" } else { "s" },
                field.note
            ));
        }

        out.push_str(&format!(
            "\nsource  {} Spade files, {} lines\nimage   {}\n",
            self.spade_files, self.spade_lines, self.image
        ));
        out
    }
}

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
    use crate::machine::{Machine, Pocket};

    fn facts() -> Facts {
        Facts::collect(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(2)
                .unwrap(),
        )
    }

    #[test]
    fn the_model_agrees_with_the_board() {
        let report = Report::of::<Pocket>(&facts());
        assert_eq!(report.regions.len(), Pocket::REGIONS.len());
        assert_eq!(report.clocks.len(), Pocket::CLOCKS.len());
        assert_eq!(report.interrupts.len(), Pocket::IRQS.len());
        assert_eq!(report.name, Pocket::NAME);

        // Every byte of the bus interface is accounted for exactly once.
        assert_eq!(report.bus_bits, crate::machine::bus_bits(Pocket::BUS));
        assert_eq!(
            report.fields.iter().map(|f| f.bits).sum::<u32>(),
            report.bus_bits
        );

        // The tagline counts what the layout says, not a number typed beside it.
        let devices = Pocket::REGIONS
            .iter()
            .filter(|r| r.device.is_some())
            .count();
        assert!(report.tagline.contains(&format!("{devices} of them")));
    }

    #[test]
    fn a_region_ends_where_it_says() {
        let report = Report::of::<Pocket>(&facts());
        for (row, region) in report.regions.iter().zip(Pocket::REGIONS) {
            assert_eq!(row.end(), region.end());
            assert_eq!(row.device, region.device);
            assert_eq!(Some(row.rights), region.rights);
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
