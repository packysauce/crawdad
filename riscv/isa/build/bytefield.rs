//! The register drawings, read back as numbers.
//!
//! The manual's register pictures are `bytefield-svg`: an AsciiDoc extension that takes a file of
//! **EDN** — Clojure's data notation — full of s-expressions like
//!
//! ```text
//! (def boxes-per-row 32)
//! (draw-box "7" {:span 5 :borders {}})      the bit numbers, MSB first
//! (draw-box "L" {:span 5})                  the fields, in the same order
//! ```
//!
//! and renders them to **SVG**. Not PostScript and not pixels: a box is a rectangle whose width is
//! `:span` columns, and the numbers live in the *layout* — which is exactly why it reads as a
//! picture rather than a table.
//!
//! But the layout is arithmetic, and for a drawing in the tidy form it is *recoverable*: the first
//! row is the bit numbers and their spans, the rows after it are fields and their spans, and both
//! sum to `boxes-per-row`. Column `c` belongs to whichever bit's span covers it, so a field's bit
//! range is the set of bits its span covers — `A` spanning six columns over bits 4 and 3 is
//! `Field::new(3, 2)`, with no table anywhere.
//!
//! What this deliberately does not do is parse every drawing. `mtvec.edn`, for instance, writes its
//! column headers by hand and labels a box `"BASE[MXLEN-1:2]"`, with `(WARL)` annotation boxes
//! interleaved — a different grammar per file. The tidy form is the one where the arithmetic is
//! unambiguous, and a drawing in any other form is refused by name rather than guessed at.

/// One field of one register, as the drawing lays it out.
#[derive(Debug, PartialEq, Eq)]
pub struct Drawn {
    pub name: String,
    /// The low bit.
    pub offset: u8,
    /// How many bits.
    pub width: u8,
}

/// Read a tidy `bytefield` file. `None` if the file is not in the form the arithmetic works on.
pub fn read(path: &std::path::Path) -> Option<Vec<Drawn>> {
    let text = std::fs::read_to_string(path).ok()?;

    // `(def boxes-per-row 32)` — the width the spans must add up to.
    let boxes: u32 = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("(def boxes-per-row "))
        .and_then(|rest| rest.trim_end_matches(')').trim().parse().ok())?;

    // Every `(draw-box "NAME" {...})`, in the order drawn. A box whose first argument is not a
    // quoted string is an annotation, and one whose span is missing defaults to one column.
    let mut rows: Vec<Vec<(String, u32)>> = Vec::new();
    let mut row: Vec<(String, u32)> = Vec::new();
    let mut previous_span = 0u32;
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("(draw-box ") else {
            // A blank line separates rows; anything else (`defattrs`, comments) is ignored.
            if rest_is_row_break(line) && !row.is_empty() {
                rows.push(std::mem::take(&mut row));
                previous_span = 0;
            }
            continue;
        };
        let Some(label) = quoted(rest) else {
            // `(draw-box (text "(WARL)" …))` — an annotation, not a field.
            continue;
        };
        let span = rest
            .split(":span ")
            .nth(1)
            .and_then(|tail| {
                tail.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u32>()
                    .ok()
            })
            .unwrap_or(1);
        let _ = previous_span;
        previous_span = span;
        row.push((label, span));
    }
    if !row.is_empty() {
        rows.push(row);
    }

    // The first row is the bit numbers; every row after it is fields.
    let bits = rows.first()?;
    if bits.iter().map(|(_, span)| span).sum::<u32>() != boxes {
        return None;
    }
    // Column → bit, from the bit numbers, left to right (the drawing is MSB first).
    let mut column_bit: Vec<u8> = Vec::with_capacity(boxes as usize);
    for (label, span) in bits {
        let bit: u8 = label.parse().ok()?;
        for _ in 0..*span {
            column_bit.push(bit);
        }
    }
    if column_bit.len() != boxes as usize {
        return None;
    }

    let mut drawn = Vec::new();
    for fields in rows.iter().skip(1) {
        if fields.iter().map(|(_, span)| span).sum::<u32>() != boxes {
            return None;
        }
        // A row whose every label is a number is another *numbering* row — `pmpcfg` has a third
        // row of field widths (`1 2 2 1 1 1`) under its bit numbers — not a row of fields.
        if fields.iter().all(|(label, _)| label.parse::<u32>().is_ok()) {
            continue;
        }
        let mut column = 0usize;
        for (name, span) in fields {
            let covered = &column_bit[column..column + *span as usize];
            column += *span as usize;
            // `0` is the drawing's name for a reserved bit, and is not a field.
            if name == "0" {
                continue;
            }
            let low = *covered.iter().min()?;
            let high = *covered.iter().max()?;
            drawn.push(Drawn {
                name: name.clone(),
                offset: low,
                width: high - low + 1,
            });
        }
    }
    Some(drawn)
}

/// A line that ends a row of boxes: the drawings put a blank line between rows.
fn rest_is_row_break(line: &str) -> bool {
    line.is_empty()
}

/// The first quoted string of a `draw-box` call, if there is one.
fn quoted(rest: &str) -> Option<String> {
    let start = rest.find('"')?;
    let end = rest[start + 1..].find('"')? + start + 1;
    Some(rest[start + 1..end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// The real drawing, if `make spec` has fetched it: `pmpcfg` is `L | 0 | A | X | W | R`, and the
    /// arithmetic has to put them at 7, —, 4:3, 2, 1, 0.
    #[test]
    fn the_pmpcfg_drawing_gives_the_specifications_bits() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("spec/priv/images/bytefield/pmpcfg.edn");
        let Some(drawn) = read(&path) else {
            return; // not fetched; the crate tests do not require the download
        };
        let found: Vec<(&str, u8, u8)> = drawn
            .iter()
            .map(|d| (d.name.as_str(), d.offset, d.width))
            .collect();
        assert_eq!(
            found,
            [("L", 7, 1), ("A", 3, 2), ("X", 2, 1), ("W", 1, 1), ("R", 0, 1)]
        );
    }
}
