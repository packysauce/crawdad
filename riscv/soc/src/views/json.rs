//! The model, as JSON, for a renderer that is not Rust.
//!
//! The page and the gpui window both read [`Report`]; a webview cannot, so this view hands the
//! same value across the process boundary. Every string a reader would call a fact — a hex
//! address, a size, a frequency — is formatted here, in the crate that owns the table. A renderer
//! decides what a region *looks* like, never what it *is*.
//!
//! The document is a [`Json`] value, not a run of `push_str`: one writer, next to the one escaper,
//! shared with the page tree. That is the difference between "the JSON is right" and "the JSON is
//! right until somebody adds a field".

use crate::facts::Facts;
use crate::html::{hex32, tree_to_json, Json};
use crate::page;
use crate::report::{mhz, size, Origin};
use crate::{Board, ClockRow, RegionRow, Report};

/// The document a webview renderer reads.
pub fn render<M: Board>(facts: &Facts) -> String {
    let report = Report::of::<M>(facts);

    Json::object(vec![
        ("name", Json::text(report.name)),
        ("tagline", Json::text(report.tagline.clone())),
        // The palette and the rules travel together, so a webview draws the same page the
        // published document does instead of reading a second stylesheet from somewhere else.
        ("css", Json::text(page::stylesheet())),
        ("space", Json::Number(M::ADDR_SPACE - 1)),
        ("busBits", Json::Number(u64::from(report.bus_bits))),
        ("counts", counts(&report)),
        // Which program is in the RAM. The editor prints it when a session starts, so "am I
        // debugging the kernel I just built?" is answered by the model, not by a comment.
        ("image", Json::text(report.image)),
        (
            "regions",
            Json::Array(report.regions.iter().map(region).collect()),
        ),
        (
            "clocks",
            Json::Array(report.clocks.iter().map(clock).collect()),
        ),
        (
            "interrupts",
            Json::Array(
                report
                    .interrupts
                    .iter()
                    .map(|irq| {
                        Json::object(vec![
                            ("name", Json::text(irq.name)),
                            ("code", Json::Number(u64::from(irq.code))),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "fields",
            Json::Array(
                report
                    .fields
                    .iter()
                    .map(|field| {
                        Json::object(vec![
                            ("name", Json::text(field.name)),
                            ("bits", Json::Number(u64::from(field.bits))),
                            ("note", Json::text(field.note)),
                        ])
                    })
                    .collect(),
            ),
        ),
        // The page as a tree: the same nodes the document renders, with every fact already
        // spelled by this crate.
        ("ir", tree_to_json(&page::tree(&report))),
        (
            "note",
            Json::text("generated from the table by the soc crate; do not edit"),
        ),
    ])
    .render()
}

fn counts(report: &Report) -> Json {
    let devices = report.regions.iter().filter(|r| r.device.is_some()).count();
    Json::object(vec![
        ("regions", Json::Number(report.regions.len() as u64)),
        ("devices", Json::Number(devices as u64)),
        ("clocks", Json::Number(report.clocks.len() as u64)),
        ("interrupts", Json::Number(report.interrupts.len() as u64)),
        ("spadeFiles", Json::Number(report.spade_files as u64)),
        ("spadeLines", Json::Number(report.spade_lines as u64)),
    ])
}

fn region(row: &RegionRow) -> Json {
    Json::object(vec![
        ("name", Json::text(row.name.clone())),
        ("kind", Json::text(row.kind.as_str())),
        ("requestedRights", Json::text(row.rights.as_str())),
        ("base", Json::Number(u64::from(row.base))),
        ("end", Json::Number(u64::from(row.end()))),
        ("baseHex", Json::text(hex32(row.base))),
        ("endHex", Json::text(hex32(row.end()))),
        ("size", Json::text(size(row.size))),
        ("live", Json::Bool(row.device.is_some())),
        (
            "device",
            row.device.map_or(Json::Null, Json::text),
        ),
        ("doc", Json::text(row.doc)),
        (
            "registers",
            Json::Array(
                row.registers
                    .iter()
                    .map(|(name, offset, width)| {
                        Json::object(vec![
                            ("name", Json::text(*name)),
                            ("offset", Json::text(hex32(*offset))),
                            // A register is at `base + offset`; both numbers are the table's, so
                            // no renderer adds two strings to address a device.
                            ("address", Json::Number(u64::from(row.base + *offset))),
                            ("addressHex", Json::text(hex32(row.base + *offset))),
                            ("width", Json::Number(u64::from(*width))),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

fn clock(row: &ClockRow) -> Json {
    Json::object(vec![
        ("name", Json::text(row.name)),
        ("mhz", Json::text(mhz(row.hz))),
        ("source", Json::text(row.source.clone())),
        ("doc", Json::text(row.doc)),
        // A PLL branch reads `clk_74a ×2 ÷1`; a pin is a pin. The key is `pll` because the editor's
        // clocks tree reads it, so the answer comes from the kind and not from a string guess.
        ("pll", Json::Bool(row.origin == Origin::Derived)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pocket;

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
        let json = render::<Pocket>(&facts());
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
        assert!(!json.contains(":0x"), "an address leaked out of its string");
    }

    #[test]
    fn the_facts_are_formatted_in_rust() {
        let json = render::<Pocket>(&facts());
        // Addresses, sizes and frequencies arrive as strings: the renderer never formats a fact.
        assert!(json.contains("\"baseHex\":\"0x00000000\""));
        assert!(json.contains("\"size\":\"8 KiB\""));
        assert!(json.contains("\"mhz\":\"74.250 MHz\""));
        // A register carries its own address, so `base + offset` is not left to the renderer.
        assert!(json.contains("\"addressHex\":\"0x80040008\""));
        assert!(json.contains("\"requestedRights\":\"r-x\""));
        assert!(json.contains("\"requestedRights\":\"rw-\""));
        assert!(json.contains("\"requestedRights\":\"-w-\""));
        assert!(json.contains("not evidence of enforcement"));
        // And the palette travels with it, so the renderer cannot invent one.
        assert!(json.contains("--text:"), "the role block is part of the document");
    }

    /// `pll` is the kind, not `source != name`: the core's clock is called `core` and its pin
    /// `clk_74a`, so the string comparison called a pin a PLL. The editor's clocks tree reads this
    /// key, so the answer has to be the origin's and not a guess.
    #[test]
    fn a_pin_clock_is_not_a_pll() {
        let json = render::<Pocket>(&facts());
        let report = Report::of::<Pocket>(&facts());
        for clock in &report.clocks {
            let want = if clock.origin == Origin::Derived {
                "true"
            } else {
                "false"
            };
            // The entry for this clock, by its name, and its `pll` value inside that entry.
            let at = json
                .find(&format!("\"name\":\"{}\"", clock.name))
                .unwrap_or_else(|| panic!("{} has no row in the document", clock.name));
            let row = &json[at..at + 400.min(json.len() - at)];
            assert!(
                row.contains(&format!("\"pll\":{want}")),
                "{}: expected `pll` {want} in {row}",
                clock.name
            );
        }
        let pins = report.clocks.iter().filter(|c| c.origin == Origin::Pin).count();
        assert!(pins > 0, "this machine has a pin clock for the check to bite on");
    }

    #[test]
    fn every_region_is_a_window_with_two_ends() {
        let json = render::<Pocket>(&facts());
        for region in Pocket::REGIONS {
            assert!(
                json.contains(&format!("\"baseHex\":\"{}\"", hex32(region.base))),
                "{} has no base in the document",
                region.name()
            );
            assert!(json.contains(&format!(
                "\"endHex\":\"{}\"",
                hex32(region.end())
            )));
        }
    }

    #[test]
    fn each_region_reports_its_requested_rights() {
        let report = Report::of::<Pocket>(&facts());
        for (row, source) in report.regions.iter().zip(Pocket::REGIONS) {
            let json = region(row).render();
            assert!(json.contains(&format!(
                "\"requestedRights\":\"{}\"",
                source.rights.unwrap().as_str()
            )));
        }
    }
}
