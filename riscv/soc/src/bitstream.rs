//! What changes between two bitstreams, at the bit.
//!
//! The bitstream is opaque: 21 Mbit for this device, 4.68% of them ones, and the positions of the ones
//! are uniform inside every candidate frame length — so nothing about the *layout* can be read off one
//! file. What can be read is a **difference**: fit the same design twice and nothing changes, fit two
//! designs one operator apart and a handful of bits move, in a handful of places.
//!
//! That is the whole method, and it is why the control matters more than the experiment. Before any diff
//! means anything you have to know that the fitter is deterministic on this design at this effort; if it
//! is not, every number below is noise with a story attached.
//!
//! # The numbers this was written against
//!
//! Two one-LUT designs, `a & b` and `a | b`, on a 5CEBA4F23C8:
//!
//! ```text
//!   same design, refitted          0 bits differ
//!   `&` -> `|`                    64 bits differ, in 3 clusters
//!     cluster 1    12 bits   1479..2367      metadata -- a checksum or a design hash
//!     cluster 2    26 bits   5897560..5898974   one logic cell and its routing
//!     cluster 3    26 bits   5939416..5940894   the second cell, 41,856 bits later
//! ```
//!
//! Twelve of those sixty-four are not about the logic at all. A tool that reported "64 bits changed"
//! would send you looking for sixty-four causes; the clusters are what make the diff readable, and the
//! gap is what turns a diff into a stride.

use std::path::Path;

/// How far apart two changed bits can be and still belong to one cluster, in bits.
///
/// 2,048 is a guess with a reason: the largest single-cell change seen so far spans 1,478 bits, and the
/// smallest gap between two cells is 41,856. Anything in between separates them.
const GAP: usize = 2048;

/// Every bit position where the two differ, least significant bit of each byte first — the order the
/// bytes are written in, so a printed offset can be found in a hex dump without arithmetic.
fn differing(left: &[u8], right: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    for (index, (a, b)) in left.iter().zip(right.iter()).enumerate() {
        let mut difference = a ^ b;
        while difference != 0 {
            let bit = difference.trailing_zeros() as usize;
            out.push(index * 8 + (7 - bit));
            difference &= difference - 1;
        }
    }
    // `trailing_zeros` walks a byte low bit first, so the positions inside one byte arrive descending.
    // Sorting is what makes "gap to the previous bit" mean what the clustering thinks it means.
    out.sort_unstable();
    out
}

/// The runs of changed bits, split wherever the gap exceeds [`GAP`].
fn clusters(bits: &[usize]) -> Vec<&[usize]> {
    let mut out = Vec::new();
    if bits.is_empty() {
        return out;
    }
    let mut start = 0usize;
    for index in 1..bits.len() {
        if bits[index] - bits[index - 1] > GAP {
            out.push(&bits[start..index]);
            start = index;
        }
    }
    out.push(&bits[start..]);
    out
}

/// Report, on stdout, what a diff means. `Err` is for files that cannot be read or compared at all; a
/// report of "identical" is a success, because it is the control this whole method rests on.
pub fn diff(left_path: &Path, right_path: &Path) -> Result<(), String> {
    let left = std::fs::read(left_path).map_err(|e| format!("{}: {e}", left_path.display()))?;
    let right = std::fs::read(right_path).map_err(|e| format!("{}: {e}", right_path.display()))?;
    if left.len() != right.len() {
        return Err(format!(
            "sizes differ: {} is {} bytes, {} is {}",
            left_path.display(),
            left.len(),
            right_path.display(),
            right.len()
        ));
    }

    let bits = differing(&left, &right);
    if bits.is_empty() {
        println!(
            "{} bytes each, identical -- the same design fits to the same bitstream",
            left.len()
        );
        return Ok(());
    }

    let runs = clusters(&bits);
    println!(
        "{} bytes each, {} bits differ in {} cluster{}",
        left.len(),
        bits.len(),
        runs.len(),
        if runs.len() == 1 { "" } else { "s" }
    );
    for (index, run) in runs.iter().enumerate() {
        println!(
            "  {:>2}. {:>4} bits  {:>10}..{:<10}  span {:>6}",
            index + 1,
            run.len(),
            run[0],
            run[run.len() - 1],
            run[run.len() - 1] - run[0]
        );
        // Relative offsets, so two clusters of the same shape can be compared by eye -- which is how
        // the two logic cells were recognised as two cells rather than one duplicated.
        let offsets: Vec<String> = run
            .iter()
            .take(12)
            .map(|bit| format!("+{}", bit - run[0]))
            .collect();
        println!("      {}", offsets.join(" "));
    }
    Ok(())
}

/// One configured block, as a `.bt` describes it.
pub struct Block {
    pub name: String,
    pub settings: Vec<(String, String)>,
    pub routes: Vec<(String, String)>,
}

/// Read a `.bt` and print what it configures, grouped by block.
///
/// The format is Mistral's, and it is four kinds of line: `m` names the model, `o` sets a header option,
/// `r` records a route, `s` records a block setting. That is the whole of a bitstream once it is
/// decompiled — a netlist in text — and printing it by block turns 75 lines of alphabet into something a
/// person can read:
///
/// ```text
///   LAB.036.006
///     LE 9     LUT_MASK  00000000.00110010
///              TDFF0     NLUT
///     in       TD.036.006.0015 -> :C
///              TD.036.006.0013 -> :F0
///     out      :FFT0 -> TD.037.006.0018
/// ```
///
/// The point is not the listing; it is that a *design change* becomes a diff of this listing, which is the
/// thing a bitstream could never give.
/// The block a node belongs to: `LAB.036.006.9:C` and `LAB.036.006:LUT_MASK.9` both name `LAB.036.006`.
///
/// A node is `BLOCK.x.y[.n][:port]` and a setting is `BLOCK.x.y:SETTING[.le]`, so the block is the first
/// three dotted fields before the colon. Which is why the two forms have to agree about where the block
/// ends — they are the same block, written two ways.
fn block_of(node: &str) -> String {
    let head = node.split(':').next().unwrap_or(node);
    let mut parts = head.split('.').collect::<Vec<_>>();
    if parts.len() > 3 {
        parts.truncate(3);
    }
    parts.join(".")
}

/// A `.bt`, parsed: the model line, the header options, and the blocks.
pub struct Design {
    pub model: String,
    pub options: Vec<(String, String)>,
    pub blocks: Vec<Block>,
}

/// Read the four kinds of line a `.bt` has.
pub fn parse(text: &str) -> Result<Design, String> {
    let mut model = String::new();
    let mut options: Vec<(String, String)> = Vec::new();
    let mut blocks: Vec<Block> = Vec::new();

    for line in text.lines() {
        let mut fields = line.split_whitespace();
        match fields.next() {
            Some("m") => model = fields.next().unwrap_or("").to_string(),
            Some("o") => options.push((
                fields.next().unwrap_or("").to_string(),
                fields.next().unwrap_or("").to_string(),
            )),
            Some("r") => {
                let (from, to) = match (fields.next(), fields.next()) {
                    (Some(f), Some(t)) => (f.to_string(), t.to_string()),
                    _ => return Err(format!("route without two ends: {line}")),
                };
                for end in [&from, &to] {
                    let name = block_of(end);
                    let slot = match blocks.iter().position(|b| b.name == name) {
                        Some(index) => index,
                        None => {
                            blocks.push(Block {
                                name: name.clone(),
                                settings: Vec::new(),
                                routes: Vec::new(),
                            });
                            blocks.len() - 1
                        }
                    };
                    blocks[slot].routes.push((from.clone(), to.clone()));
                }
            }
            Some("s") => {
                let node = fields.next().unwrap_or("");
                let value = fields.next().unwrap_or("").to_string();
                let (place, setting) = match node.split_once(':') {
                    Some(pair) => pair,
                    None => return Err(format!("setting without a block: {line}")),
                };
                // `LUT_MASK.9` is setting `LUT_MASK` on LE 9
                let (setting, le) = match setting.rsplit_once('.') {
                    Some((name, le)) => (name.to_string(), le.to_string()),
                    None => (setting.to_string(), String::new()),
                };
                let name = block_of(place);
                let slot = match blocks.iter().position(|b| b.name == name) {
                    Some(index) => index,
                    None => {
                        blocks.push(Block {
                            name: name.clone(),
                            settings: Vec::new(),
                            routes: Vec::new(),
                        });
                        blocks.len() - 1
                    }
                };
                let key = if le.is_empty() {
                    setting
                } else {
                    format!("{setting}.{le}")
                };
                blocks[slot].settings.push((key, value));
            }
            _ => {}
        }
    }

    blocks.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Design {
        model,
        options,
        blocks,
    })
}

/// Print a parsed design.
pub fn net(path: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let design = parse(&text)?;
    render(&design);
    Ok(())
}

fn render(design: &Design) {
    let Design {
        model,
        options,
        blocks,
    } = design;
    println!("{model}, {} block(s)", blocks.len());
    for (key, value) in options {
        println!("  {key} = {value}");
    }
    for block in blocks {
        // a block with settings is configured; one that only routes is a pass-through
        println!();
        println!("{}", block.name);
        for (key, value) in &block.settings {
            println!("  {key:<12} {value}");
        }
        // a route shows up on both ends; print it once, under the block that starts it
        for (from, to) in &block.routes {
            if block_of(from) == block.name {
                println!("  ->  {from}  to  {to}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bt_parses_into_blocks_both_ways() {
        // the two ways one block is named: an endpoint `LAB.036.006.9:C` and a setting `LAB.036.006:LUT_MASK.9`
        let text = "m 5CEBA4F23C8\n\
                    o JTAG_ID 004dd5de\n\
                    r TD.036.006.0015 LAB.036.006.9:C\n\
                    s LAB.036.006:LUT_MASK.9 00000000.00110010\n";
        let design = super::parse(text).expect("parses");
        assert_eq!(design.model, "5CEBA4F23C8");
        assert_eq!(design.options.len(), 1);
        let lab = design
            .blocks
            .iter()
            .find(|b| b.name == "LAB.036.006")
            .expect("the destination names a LAB block");
        assert_eq!(
            lab.settings,
            vec![("LUT_MASK.9".to_string(), "00000000.00110010".to_string())]
        );
        // the route is recorded on both ends, so each block knows what touches it
        assert_eq!(lab.routes.len(), 1);
        assert!(design.blocks.iter().any(|b| b.name == "TD.036.006"));
    }

    #[test]
    fn identical_bytes_have_no_clusters() {
        let bits = differing(&[0x00, 0xff, 0x5a], &[0x00, 0xff, 0x5a]);
        assert!(bits.is_empty());
        assert!(clusters(&bits).is_empty());
    }

    #[test]
    fn the_positions_within_a_byte_are_sorted() {
        // 0xff sets every bit of byte zero; the list must come out 0..7, not 7..0
        let bits = differing(&[0x00], &[0xff]);
        assert_eq!(bits, (0..8).collect::<Vec<_>>());
    }

    #[test]
    fn one_byte_is_eight_bits_at_the_right_offsets() {
        // byte 1, value 0x80, is the most significant bit of that byte -- position 8
        let bits = differing(&[0x00, 0x00], &[0x00, 0x80]);
        assert_eq!(bits, vec![8]);
        // and 0x01 is the *least* significant, which sits at position 15 of byte 1
        let bits = differing(&[0x00, 0x00], &[0x00, 0x01]);
        assert_eq!(bits, vec![15]);
    }

    #[test]
    fn a_gap_of_two_thousand_and_forty_eight_splits() {
        let bits: Vec<usize> = vec![0, 10, 20, 20 + GAP + 1, 20 + GAP + 5];
        let runs = clusters(&bits);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0], &[0, 10, 20]);
        assert_eq!(runs[1], &[20 + GAP + 1, 20 + GAP + 5]);
    }
}
