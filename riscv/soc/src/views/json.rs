//! The report as JSON, for a renderer that is not Rust.
//!
//! The page and the gpui window both read [`Report`]; a webview cannot, so this view hands the
//! same value across the process boundary. Every string that a reader would call a fact — a
//! hex address, a size, a frequency — is formatted here, in the crate that owns the table. The
//! renderer decides what a region *looks* like, never what it *is*.
//!
//! Written by hand rather than derived: the crate builds for `riscv32i` without `std`, and a
//! serializer is a smaller thing to own than a dependency to keep.

use std::fmt::Write as _;

use crate::facts::Facts;
use crate::report::{mhz, size};
use crate::roles::variables;
use crate::{ClockRow, Layout, RegionRow, Report};

use crate::html::{json_string as quote, to_json};
use crate::page;

/// `0x8000_0FFF` in the shape the page prints: eight digits, lower case.
fn hex(v: u32) -> String {
    format!("0x{v:08x}")
}

/// The document a webview renderer reads.
pub fn render<M: Layout>(facts: &Facts) -> String {
    let report = Report::of::<M>(facts);
    let mut out = String::with_capacity(8 * 1024);

    out.push_str("{\n");
    field(&mut out, "name", &quote(report.name));
    field(&mut out, "tagline", &quote(&report.tagline));
    // The palette and the rules travel together, so a webview draws the same page the
    // published document does instead of reading a second stylesheet from somewhere else.
    field(
        &mut out,
        "css",
        &quote(&format!("{}\n{}", variables(":root"), page::STYLE)),
    );
    field(&mut out, "space", &(crate::ADDR_SPACE - 1).to_string());
    field(&mut out, "busBits", &report.bus_bits.to_string());

    field(
        &mut out,
        "counts",
        &object(&[
            ("regions", report.regions.len().to_string()),
            (
                "devices",
                report
                    .regions
                    .iter()
                    .filter(|r| r.device.is_some())
                    .count()
                    .to_string(),
            ),
            ("clocks", report.clocks.len().to_string()),
            ("interrupts", report.interrupts.len().to_string()),
            ("built", report.built().to_string()),
            ("ahead", report.ahead().to_string()),
            ("spadeFiles", report.spade_files.to_string()),
            ("spadeLines", report.spade_lines.to_string()),
            (
                "drift",
                facts.stack.iter().filter(|c| !c.empty).count().to_string(),
            ),
        ]),
    );

    let regions: Vec<String> = report.regions.iter().map(region).collect();
    field(&mut out, "regions", &array(&regions));

    let clocks: Vec<String> = report.clocks.iter().map(clock).collect();
    field(&mut out, "clocks", &array(&clocks));

    let irqs: Vec<String> = report
        .interrupts
        .iter()
        .map(|i| object(&[("name", quote(i.name)), ("code", i.code.to_string())]))
        .collect();
    field(&mut out, "interrupts", &array(&irqs));

    let fields: Vec<String> = report
        .fields
        .iter()
        .map(|f| {
            object(&[
                ("name", quote(f.name)),
                ("bits", f.bits.to_string()),
                ("note", quote(f.note)),
            ])
        })
        .collect();
    field(&mut out, "fields", &array(&fields));

    let plan: Vec<String> = report
        .plan
        .iter()
        .map(|p| {
            object(&[
                ("title", quote(&p.title)),
                ("change", quote(&p.change)),
                ("built", p.built.to_string()),
                ("files", p.files.to_string()),
                ("added", p.added.to_string()),
                ("removed", p.removed.to_string()),
            ])
        })
        .collect();
    field(&mut out, "plan", &array(&plan));

    // The page as a tree. Every fact in it is already a string, formatted by this crate, and
    // every target — the document, the webview, the window — walks the same nodes.
    field(&mut out, "ir", &to_json(&page::tree(&report)));

    out.push_str("  \"note\": \"generated from the table by the soc crate; do not edit\"\n");
    out.push_str("}\n");
    out
}

fn region(r: &RegionRow) -> String {
    let registers: Vec<String> = r
        .registers
        .iter()
        .map(|(name, offset, width)| {
            object(&[
                ("name", quote(name)),
                ("offset", quote(&hex(*offset))),
                // A register is at `base + offset`; both numbers are the table's, so the
                // renderer never adds two strings to address a device.
                ("address", (r.base + *offset).to_string()),
                ("addressHex", quote(&hex(r.base + *offset))),
                ("width", width.to_string()),
            ])
        })
        .collect();
    object(&[
        ("name", quote(r.name)),
        ("kind", quote(r.kind.as_str())),
        ("base", r.base.to_string()),
        ("end", r.end().to_string()),
        ("baseHex", quote(&hex(r.base))),
        ("endHex", quote(&hex(r.end()))),
        ("size", quote(&size(r.size))),
        ("live", r.device.is_some().to_string()),
        (
            "device",
            r.device.map(quote).unwrap_or_else(|| "null".into()),
        ),
        ("doc", quote(r.doc)),
        ("registers", array(&registers)),
    ])
}

fn clock(c: &ClockRow) -> String {
    object(&[
        ("name", quote(c.name)),
        ("mhz", quote(&mhz(c.hz))),
        ("source", quote(&c.source)),
        ("doc", quote(c.doc)),
        // A PLL branch reads `clk_74a ×2 ÷1`; a pin is its own source.
        ("pll", (c.source != c.name).to_string()),
    ])
}

fn field(out: &mut String, name: &str, value: &str) {
    let _ = writeln!(out, "  {}: {value},", quote(name));
}

fn object(pairs: &[(&str, String)]) -> String {
    let mut out = String::from("{");
    for (i, (name, value)) in pairs.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "{}: {value}", quote(name));
    }
    out.push('}');
    out
}

fn array(items: &[String]) -> String {
    if items.is_empty() {
        return "[]".into();
    }
    format!("[{}]", items.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Crawdad;

    fn facts() -> Facts {
        Facts::collect(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(2)
                .unwrap(),
        )
    }

    /// No serde here, so the gate is structural: balanced braces outside strings, and the
    /// punctuation a parser trips over first.
    #[test]
    fn the_document_is_shaped_like_json() {
        let json = render::<Crawdad>(&facts());
        assert!(json.starts_with('{') && json.trim_end().ends_with('}'));
        let mut depth: i64 = 0;
        let mut in_string = false;
        let mut escaped = false;
        for ch in json.chars() {
            match (in_string, escaped, ch) {
                (true, true, _) => escaped = false,
                (true, false, '\\') => escaped = true,
                (true, false, '"') => in_string = false,
                (true, false, _) => {}
                (false, _, '"') => in_string = true,
                (false, _, '{') | (false, _, '[') => depth += 1,
                (false, _, '}') | (false, _, ']') => depth -= 1,
                _ => {}
            }
            assert!(depth >= 0, "closed more than opened");
        }
        assert_eq!(depth, 0, "unbalanced braces");
        assert!(!in_string, "unterminated string");
        // A formatted fact belongs in a string; a bare `0x…` is invalid JSON and a silent bug.
        assert!(
            !json.contains("\": 0x"),
            "an address leaked out of its string"
        );
    }

    #[test]
    fn the_facts_are_formatted_in_rust() {
        let json = render::<Crawdad>(&facts());
        // Addresses, sizes and frequencies arrive as strings: the renderer never formats a fact.
        assert!(json.contains("\"baseHex\": \"0x00000000\""));
        assert!(json.contains("\"size\": \"16 KiB\""));
        assert!(json.contains("\"mhz\": \"74.250 MHz\""));
        // A register carries its own address, so `base + offset` is not left to the renderer.
        assert!(json.contains("\"addressHex\": \"0x80040008\""));
        // And the palette travels with it, so the renderer cannot invent one.
        assert!(
            json.contains("--text:"),
            "the role block is part of the document"
        );
    }

    #[test]
    fn every_region_is_a_window_with_two_ends() {
        let json = render::<Crawdad>(&facts());
        for region in Crawdad::REGIONS {
            assert!(
                json.contains(&format!("\"baseHex\": \"{}\"", hex(region.base))),
                "{} has no base in the document",
                region.name
            );
            assert!(json.contains(&format!(
                "\"endHex\": \"{}\"",
                hex(region.base + region.size - 1)
            )));
        }
    }
}
