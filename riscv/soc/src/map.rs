//! Maps a table cannot be: the address space, the encoding space, and the gap in the ISA.
//!
//! A table of regions is a list; what a hardware engineer reads it for is *what the decoder has to
//! tell apart*, and that question is about the holes. A 2 GiB unclaimed stretch between the block
//! RAM and the first device is a comparator that costs nothing and a fact a column of addresses
//! hides. So these are drawn, in text, from the same table the page and the JSON are.
//!
//! They are text because text is the surface that is always there: a terminal over ssh, a CI log, a
//! commit message. The page has SVG; this has a character cell, and the character cell is enough
//! for a map whose whole content is "here, and not here".

use std::fmt::Write as _;

use crate::{Board, Kind};

/// The address space, region by region, with the unclaimed stretches named.
///
/// Addresses in 32-bit hex under `0x`, because that is how the manual and the disassembly spell
/// them, and an end address because "eight kilobytes at 0x2000" is read as "up to 0x3fff" by
/// everybody who has debugged a decoder.
pub fn address<M: Board>() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{} address space\n", M::NAME);

    let mut regions: Vec<_> = M::REGIONS.iter().collect();
    regions.sort_by_key(|region| region.base.get());

    let mut cursor: u64 = 0;
    for region in &regions {
        let start = region.base.get();
        let end = start + region.size as u64 - 1;
        if start > cursor {
            let _ = writeln!(out, "  ·  {:>10} unclaimed", bytes(start - cursor));
        }
        let _ = writeln!(
            out,
            "  {:#010x}-{:#010x}  {:>9}  {:<4}  {:<16} {}",
            start,
            end,
            bytes(region.size as u64),
            region.kind.as_str(),
            region.capability.key,
            region.device.unwrap_or("—"),
        );
        cursor = end + 1;
    }

    let _ = writeln!(
        out,
        "\n  {} region{} — {} ram, {} mmio, {} with a device on the bus",
        regions.len(),
        if regions.len() == 1 { "" } else { "s" },
        regions.iter().filter(|r| r.kind == Kind::Ram).count(),
        regions.iter().filter(|r| r.kind == Kind::Mmio).count(),
        regions.iter().filter(|r| r.device.is_some()).count(),
    );
    out
}

/// The seven-bit opcode space: thirty-two slots, twenty-three of them taken.
///
/// This is the occupancy question that has an answer without a fitter. A class is one decoder row
/// and one comparator, so "which opcodes are free" is what a new extension costs — and the shape
/// of the table is the shape of the decode.
pub fn opcodes() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "opcode space (bits 6:0, all of it)\n");

    // Bits 1:0 are `11` for every thirty-two-bit instruction, so the space is bits 6:2.
    let mut slots: [(Option<&str>, usize); 32] = [(None, 0); 32];
    for class in isa::RV32IM {
        let slot = (class.opcode >> 2) as usize & 0x1f;
        slots[slot] = (Some(class_name(class)), class.rows.len());
    }

    for (index, (name, rows)) in slots.iter().enumerate() {
        let opcode = ((index as u32) << 2) | 0b11;
        match name {
            Some(name) => {
                let _ = writeln!(out, "  0b{opcode:07b}  ■ {name:<10} {rows:>3} row{}", plural(*rows));
            }
            None => {
                let _ = writeln!(out, "  0b{opcode:07b}  · free");
            }
        }
    }

    let used = slots.iter().filter(|(name, _)| name.is_some()).count();
    let _ = writeln!(
        out,
        "\n  {used} of 32 opcodes decode; {} rows across them",
        isa::count()
    );
    out
}

/// The ISA, as a bar per extension: what the database defines, and what the machine executes.
///
/// The same subtraction `soc roadmap` prints as numbers, drawn — because the question is not the
/// count, it is where the mass is. Six hundred vector rows and nine Zbb rows are the same "0" in a
/// table and nothing like each other in a bar.
pub fn isa_coverage() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "instruction coverage\n");

    let width = 24usize;
    let mut extensions: Vec<_> = isa::EXTENSIONS.iter().collect();
    // Sorted by what is missing, so the top of the list is the next thing worth doing.
    extensions.sort_by_key(|(_, defined, executed)| std::cmp::Reverse(defined - executed));

    for (name, defined, executed) in extensions {
        let defined = *defined as usize;
        let executed = *executed as usize;
        let filled = if defined == 0 { 0 } else { executed * width / defined };
        let bar: String = (0..width)
            .map(|i| if i < filled { '█' } else { '░' })
            .collect();
        let _ = writeln!(out, "  {name:<8} {bar} {executed:>4}/{defined:<4}");
    }

    let _ = writeln!(
        out,
        "\n  {} of {} rows execute; {} mnemonics assemble",
        isa::IMPLEMENTED,
        isa::DEFINED,
        isa::ASSEMBLABLE.len()
    );
    out
}

/// A count of bytes, in the unit a person reads it in.
///
/// Rounded, not exact: the gaps in an address space are rarely round numbers — the 2 GiB between
/// the block RAM and the first device is 2 GiB minus the 24 KiB the RAM already took — and a map
/// that answers "2097128 KiB" has told the reader nothing they can hold in their head.
fn bytes(n: u64) -> String {
    for (unit, div) in [("GiB", 1u64 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10)] {
        if n >= div {
            let scaled = (n as f64 / div as f64 * 10.0).round() / 10.0;
            return if (scaled - scaled.trunc()).abs() < 0.05 {
                format!("{} {unit}", scaled.trunc() as u64)
            } else {
                format!("{scaled} {unit}")
            };
        }
    }
    format!("{n} B")
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

/// A class's name, for a map: the format and the first mnemonic say what it is.
fn class_name(class: &isa::Class) -> &'static str {
    class
        .rows
        .first()
        .map(|row| row.op.name())
        .unwrap_or("?")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pocket;

    #[test]
    fn the_address_map_names_the_hole() {
        let text = address::<Pocket>();
        assert!(text.contains("unclaimed"), "{text}");
        assert!(text.contains("console::console"), "{text}");
        // The 2 GiB between the block RAM and the first device is the point of the picture.
        assert!(text.contains("2 GiB unclaimed"), "{text}");
    }

    #[test]
    fn the_opcode_map_is_the_whole_space() {
        let text = opcodes();
        let lines: Vec<&str> = text.lines().filter(|l| l.starts_with("  0b")).collect();
        assert_eq!(lines.len(), 32, "thirty-two slots, taken or free");
        assert!(text.contains("free"), "{text}");
        assert!(text.contains("■"), "{text}");
    }

    #[test]
    fn the_coverage_map_is_sorted_by_what_is_missing() {
        let text = isa_coverage();
        let first = text.lines().nth(2).expect("a first row");
        // The biggest gap is the vector extension; it is not a number anyone remembers.
        assert!(first.contains('V'), "{text}");
        assert!(text.contains('█') && text.contains('░'), "{text}");
    }
}
