//! The fitter's report, read: what the design cost on the device, entity by entity.
//!
//! This is the one map whose input is not this repository. Quartus writes
//! `output_files/<top>.fit.rpt`, whose "Fitter Resource Utilization by Entity" table is a
//! hierarchy with a column per resource — the thing a hardware engineer reads to answer "what is
//! my budget going to" and "which module exploded". `soc map fit` draws it as bars.
//!
//! The report is *external data*, so the parser is tolerant by design: it finds the table by its
//! heading, takes the column names from the header row, and keeps whatever columns this Quartus
//! version wrote. A column that is not there is not an error — a version bump must not turn a map
//! into a parse failure.

use std::fmt::Write as _;
use std::path::Path;

/// One entity's row: the hierarchy node, and its columns by name.
#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    pub name: String,
    /// How far into the hierarchy the node sits: the report indents by spaces, not by a marker,
    /// so the indent is the only place the tree shape is written down.
    pub indent: usize,
    /// `(column, value)`, in the order the report wrote them.
    pub columns: Vec<(String, String)>,
}

impl Entity {
    /// A column's value as a number, where the report wrote one.
    ///
    /// The name may be a prefix: Quartus annotates its headers (`ALMs needed [=A-B+C]`), and an
    /// annotation is not a different column.
    pub fn number(&self, column: &str) -> Option<f64> {
        self.columns
            .iter()
            .find(|(name, _)| name.to_ascii_lowercase().starts_with(&column.to_ascii_lowercase()))
            .and_then(|(_, value)| value.split_whitespace().next())
            .and_then(|value| value.replace(',', "").parse().ok())
    }

    /// How deep in the hierarchy this node sits.
    pub fn depth(&self) -> usize {
        self.indent / 3
    }
}

/// The report, as a table plus the device it was fitted into.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fit {
    /// The part name from the "Device" line, when the report states one.
    pub device: String,
    /// The top-level entity the columns were fitted for.
    pub top: String,
    /// The header's summary lines — `Logic utilization (in ALMs)`, `Total registers`, `Total PLLs`
    /// and the rest — in the report's own words, because they are the tool's arithmetic and not
    /// this crate's.
    pub summary: Vec<(String, String)>,
    pub columns: Vec<String>,
    pub entities: Vec<Entity>,
}

/// Read the fitter's report out of a Quartus output directory.
pub fn read(directory: &Path) -> Result<Fit, String> {
    let report = newest_rpt(directory)?;
    // The report is Latin-1 with a box-drawing set, not UTF-8; the cells are ASCII either way.
    let bytes = std::fs::read(&report).map_err(|e| format!("{}: {e}", report.display()))?;
    let text: String = bytes.into_iter().map(char::from).collect();
    parse(&text).ok_or_else(|| {
        format!(
            "{}: no `Fitter Resource Utilization by Entity` table",
            report.display()
        )
    })
}

/// The map: the top entities by the strongest resource column, as bars.
pub fn occupancy(directory: &Path) -> Result<String, String> {
    let fit = read(directory)?;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "fit{}{}\n",
        if fit.top.is_empty() {
            String::new()
        } else {
            format!(" — {}", fit.top)
        },
        if fit.device.is_empty() {
            String::new()
        } else {
            format!(" on {}", fit.device)
        }
    );
    for wanted in [
        "Logic utilization (in ALMs)",
        "Total registers",
        "Total block memory bits",
        "Total RAM Blocks",
        "Total PLLs",
    ] {
        if let Some((_, value)) = fit.summary.iter().find(|(name, _)| name == wanted) {
            let _ = writeln!(out, "  {wanted:<28} {value}");
        }
    }
    out.push('\n');

    if fit.entities.is_empty() {
        return Ok(out + "  no entities in the report\n");
    }

    // Whichever of these the report has, in the order a budget is read: logic, registers, memory.
    let column = ["ALMs needed", "ALMs", "Registers", "Block Memory Bits", "M10K"]
        .iter()
        .copied()
        .find(|column| fit.entities.iter().any(|e| e.number(column).is_some()))
        .ok_or("the report has no resource column this map knows")?;

    // The report's own order is the tree: a child follows its parent and siblings are adjacent.
    // Sorting by size would put a grandchild under the wrong parent, which is a picture that lies.
    let rows: Vec<&Entity> = fit
        .entities
        .iter()
        .filter(|entity| entity.number(column).unwrap_or(0.0) > 0.0 || entity.depth() < 2)
        .collect();
    let top = rows
        .iter()
        .filter_map(|row| row.number(column))
        .fold(0.0f64, f64::max);
    let width = 28usize;
    let _ = writeln!(out, "  {column}");

    // Sixteen identical PMP matchers are sixteen rows that say one thing, so a run of siblings
    // with the same name is one row with a count.
    let mut runs: Vec<(usize, String, f64, usize)> = Vec::new();
    for row in &rows {
        let name = truncate(&row.name, 30);
        let value = row.number(column).unwrap_or(0.0);
        match runs.last_mut() {
            Some((depth, seen, total, count)) if *depth == row.depth() && *seen == name => {
                *total += value;
                *count += 1;
            }
            _ => runs.push((row.depth(), name, value, 1)),
        }
    }

    for (depth, name, value, count) in runs.iter().take(28) {
        let filled = if top > 0.0 {
            (value / top * width as f64).round() as usize
        } else {
            0
        };
        let bar: String = (0..width)
            .map(|i| if i < filled {'█'} else { ' ' })
            .collect();
        let indent = "  ".repeat((*depth).min(6));
        let mut name = name.clone();
        if *count > 1 {
            name = format!("{name} ×{count}");
        }
        let _ = writeln!(out, "  {indent}{name:<30} {bar} {:>9}", number(*value));
    }
    if runs.len() > 28 {
        let _ = writeln!(out, "  … {} more", runs.len() - 28);
    }

    // A map of the wrong design is worse than no map, so say which design this is. The machine is
    // the Spade entity `pocket` — core and bus — and the carrier instantiates it in `machine.vh`.
    // A fit without it is a fit of the video generator and the bridge, not of the CPU.
    let machine = fit
        .entities
        .iter()
        .any(|entity| entity.name.contains("|pocket:") || entity.name.ends_with("|pocket"));
    if !machine {
        out.push_str(
            "\n  the machine is not in this fit: `core_top` instantiates `sdram` and `video`,\n  \
not `pocket` — these numbers are the carrier's, not the core's\n",
        );
    }
    Ok(out)
}

/// The newest `.fit.rpt` in a directory, which is the last fit that actually finished.
fn newest_rpt(directory: &Path) -> Result<std::path::PathBuf, String> {
    newest(directory, ".fit.rpt")
}

/// The newest report with this suffix — the last run that got far enough to write one.
pub(crate) fn newest(directory: &Path, suffix: &str) -> Result<std::path::PathBuf, String> {
    let entries = std::fs::read_dir(directory)
        .map_err(|e| format!("{}: {e} — run `make bitstream`", directory.display()))?;
    let mut candidates: Vec<(std::time::SystemTime, std::path::PathBuf)> = entries
        .flatten()
        .filter(|entry| {
            entry
                .path()
                .to_str()
                .is_some_and(|path| path.ends_with(suffix))
        })
        .map(|entry| {
            let when = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (when, entry.path())
        })
        .collect();
    candidates.sort();
    candidates
        .pop()
        .map(|(_, path)| path)
        .ok_or_else(|| {
            format!(
                "{}: no *{suffix} — run `make bitstream`",
                directory.display()
            )
        })
}

/// The resource table, from the report's text.
///
/// Quartus writes it as a boxed table: a heading, a header row of column names, then one row per
/// hierarchy node. The box characters and the column set differ between versions, so this reads
/// the shape rather than a fixed layout.
pub fn parse(text: &str) -> Option<Fit> {
    let mut fit = Fit::default();
    let all: Vec<&str> = text.lines().collect();
    let start = all
        .iter()
        .rposition(|line| line.contains("Fitter Resource Utilization by Entity"))?;
    // The header is a two-column table: `; Device ; 5CEBA4F23C8 ;`. Everything before the resource
    // table is the tool's own summary, and it is the only place the device capacity is stated.
    for line in &all[..start] {
        let Some(cells) = cells(line) else { continue };
        if cells.len() < 2 || cells[0].starts_with('+') {
            continue;
        }
        let (name, value) = (cells[0].clone(), cells[1].clone());
        match name.as_str() {
            "Device" => fit.device = value.clone(),
            "Top-level Entity Name" => fit.top = value.clone(),
            _ => {}
        }
        if (name.contains("utilization")
            || name.starts_with("Total ")
            || name == "Family"
            || name == "Revision Name")
            && !fit.summary.iter().any(|(seen, _)| *seen == name)
        {
            fit.summary.push((name, value));
        }
    }

    // The heading appears twice: once in the table of contents and once over the table itself,
    // so the section is the last mention, and the header row is the one that names the hierarchy.
    let mut header: Option<Vec<String>> = None;
    for line in &all[start + 1..] {
        // A rule closes the table; every line after it belongs to the next one. The rule that
        // separates the header from the first row is not a close, so one row has to be seen.
        if !fit.entities.is_empty() && line.trim_start().starts_with('+') {
            break;
        }
        let cells = cells(line);
        let Some(cells) = cells else { continue };
        if cells.is_empty() {
            continue;
        }
        // The first row that puts the hierarchy node next to a resource name is the header.
        if header.is_none() {
            if cells
                .first()
                .is_some_and(|cell| cell.contains("Compilation Hierarchy Node"))
            {
                header = Some(cells);
            }
            continue;
        }
        // The table ends at the closing rule, which carries no cells.
        if cells.iter().all(|cell| cell.is_empty()) {
            break;
        }
        let name = cells[0].clone();
        if name.is_empty() || name.starts_with("Compilation") || name.contains("Resource") {
            continue;
        }
        let columns = header
            .as_ref()
            .expect("checked above")
            .iter()
            .skip(1)
            .zip(cells.iter().skip(1))
            .map(|(column, value)| (column.clone(), value.clone()))
            .collect();
        fit.entities.push(Entity {
            name,
            indent: indent_of(line),
            columns,
        });
    }

    fit.columns = header.map(|cells| cells.into_iter().skip(1).collect())?;
    Some(fit)
}

/// The spaces between the row's `;` and its first `|`: the hierarchy depth, written as layout.
fn indent_of(line: &str) -> usize {
    let body = line.trim().trim_start_matches(';');
    match body.find('|') {
        Some(at) => body[..at].chars().count(),
        None => 0,
    }
}

/// A boxed table row as cells, or `None` when the line is not a row.
pub(crate) fn cells(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    if !trimmed.starts_with(';') && !trimmed.starts_with('+') {
        return None;
    }
    let body = trimmed.trim_matches(|c| c == ';' || c == '+' || c == '-');
    let cells: Vec<String> = body
        .split(';')
        .map(|cell| cell.trim().to_string())
        .filter(|cell| !cell.is_empty())
        .collect();
    if cells.len() < 2 {
        return None;
    }
    Some(cells)
}

fn truncate(text: &str, width: usize) -> String {
    // The hierarchy is `|module:instance|` at each level; the module is the thing with a budget.
    let leaf = text
        .split('|')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .next_back()
        .unwrap_or(text);
    let leaf = leaf.split(':').next().unwrap_or(leaf);
    // Spade mangles its module names; the prefix is ours, not the design's.
    let leaf = leaf.strip_prefix("sp_crawdad_").unwrap_or(leaf);
    if leaf.chars().count() <= width {
        return leaf.to_string();
    }
    leaf.chars().take(width - 1).collect::<String>() + "…"
}

fn number(value: f64) -> String {
    if (value - value.trunc()).abs() < 0.05 {
        format!("{}", value.trunc() as i64)
    } else {
        format!("{value:.1}")
    }
}

/// The memories the fitter turned into hardware: the fit report's RAM summary.
///
/// This is the map that answers "did my memory become block RAM", which is the difference between
/// a design that fits and one that spends two hundred thousand registers pretending to be a
/// memory. A `Memory` that was *not* inferred does not appear here at all, so a count that looks
/// short is the signal.
pub fn memory(directory: &Path) -> Result<String, String> {
    let report = newest_rpt(directory)?;
    let raw = std::fs::read(&report).map_err(|e| format!("{}: {e}", report.display()))?;
    let text: String = raw.into_iter().map(char::from).collect();
    let mut out = String::from("memory\n\n");

    // The header row is the one that puts a hierarchy name beside "Port A Depth"; the table of
    // contents mentions the section, so the last such header is the table itself.
    let all: Vec<&str> = text.lines().collect();
    let Some(header_at) = all.iter().rposition(|line| {
        cells(line).is_some_and(|row| {
            row.first().is_some_and(|cell| cell == "Name")
                && row.iter().any(|cell| cell == "Port A Depth")
        })
    }) else {
        return Ok(out + "  no RAM summary in the report\n");
    };
    let header = cells(all[header_at]).expect("checked above");
    let column = |prefix: &str| -> Option<usize> {
        header
            .iter()
            .position(|name| name.to_ascii_lowercase().starts_with(&prefix.to_ascii_lowercase()))
    };
    let (name_at, mode_at) = (column("Name"), column("Mode"));
    let (depth_at, width_at) = (column("Port A Depth"), column("Port A Width"));
    // `Implementation Bits` is what the fitter built; `Size` is what was asked for. A version that
    // writes only the second still gets a number, and the two agree for a memory that inferred.
    let bits_at = column("Implementation Bits").or_else(|| column("Size"));
    let m10k_at = column("M10K blocks");
    let mlab_at = column("MLABs");

    // One entry per megafunction Quartus built. The four byte lanes of one device are four
    // entries that say the same thing, so they are added up and shown as one row.
    let mut rows: Vec<Row> = Vec::new();
    for line in &all[header_at + 1..] {
        let Some(row) = cells(line) else {
            // A rule closes the table; the next one is a different summary.
            if !rows.is_empty() {
                break;
            }
            continue;
        };
        let get = |at: Option<usize>| at.and_then(|at| row.get(at)).cloned().unwrap_or_default();
        let path = get(name_at);
        if path.is_empty() {
            continue;
        }
        let number = |at: Option<usize>| get(at).replace(',', "").parse::<u64>().unwrap_or(0);
        let lane = Row {
            name: memory_name(&path, 38),
            mode: get(mode_at),
            depth: get(depth_at),
            width: get(width_at),
            bits: number(bits_at),
            m10k: number(m10k_at),
            mlab: number(mlab_at),
            lanes: 1,
        };
        match rows.last_mut() {
            Some(last)
                if last.name == lane.name && last.depth == lane.depth && last.width == lane.width =>
            {
                last.bits += lane.bits;
                last.m10k += lane.m10k;
                last.mlab += lane.mlab;
                last.lanes += 1;
            }
            _ => rows.push(lane),
        }
    }
    if rows.is_empty() {
        return Ok(out + "  the report lists no block RAM\n");
    }

    let bits: u64 = rows.iter().map(|row| row.bits).sum();
    let blocks: u64 = rows.iter().map(|row| row.m10k).sum();
    let in_mlab: u64 = rows.iter().map(|row| row.mlab).sum();
    let _ = writeln!(
        out,
        "  {} memories — {} of block memory in {blocks} M10K\n",
        rows.len(),
        crate::map::bytes_scale(bits),
    );
    let _ = writeln!(
        out,
        "  {:<38} {:<18} {:>6} {:>6} {:>10} {:>6}  lanes",
        "memory", "mode", "depth", "width", "bits", "M10K"
    );
    for row in &rows {
        let _ = writeln!(
            out,
            "  {:<38} {:<18} {:>6} {:>6} {:>10} {:>6}  {}",
            row.name, row.mode, row.depth, row.width, row.bits, row.m10k, row.lanes
        );
    }
    if in_mlab > 0 {
        let _ = writeln!(
            out,
            "\n  {in_mlab} landed in MLABs, which is not a block RAM: the read is not registered"
        );
    }
    Ok(out)
}

/// One memory, with its byte lanes already added up.
struct Row {
    name: String,
    mode: String,
    depth: String,
    width: String,
    bits: u64,
    m10k: u64,
    mlab: u64,
    lanes: usize,
}

/// A memory's name, two hierarchy levels deep: the leaf is a byte lane, and a lane is only
/// meaningful beside the device that owns it.
fn memory_name(path: &str, width: usize) -> String {
    let parts: Vec<&str> = path
        .split('|')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| part.split(':').next().unwrap_or(part))
        // `altsyncram*` is the megafunction Quartus wrapped the array in, not a name in the
        // design: the interesting leaf is the entity that declared the memory.
        .filter(|part| !part.to_ascii_lowercase().starts_with("altsyncram"))
        .filter(|part| part.to_ascii_lowercase() != "auto_generated")
        .collect();
    let name = parts[parts.len().saturating_sub(2)..].join("|");
    if name.chars().count() <= width {
        name
    } else {
        name.chars().take(width - 1).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape Quartus 22.1 writes, trimmed to three rows: heading, header, entities, rule.
    const REPORT: &str = "\
+-------------------------------------+
; Fitter Resource Utilization by Entity ;
+----------------+--------------+------+
; Compilation Hierarchy Node ; ALMs needed [=A-B+C] ; [A] ALMs used in final placement ;
+----------------+--------------+------+
; |apf_top       ; 507.0 (9.2)  ; 512 (9.2) ;
;    |video_inst ; 160.0 (3.1)  ; 162 (3.1) ;
;    |sdram_inst ; 88.5 (1.7)   ; 90 (1.7)  ;
+----------------+--------------+------+
";

    #[test]
    fn the_table_is_read_by_its_heading() {
        let fit = parse(REPORT).expect("a table");
        assert_eq!(
            fit.columns,
            ["ALMs needed [=A-B+C]", "[A] ALMs used in final placement"]
        );
        assert_eq!(fit.entities.len(), 3);
        assert_eq!(fit.entities[0].name, "|apf_top");
        assert_eq!(fit.entities[1].name, "|video_inst");
        assert_eq!(fit.entities[1].depth(), 1, "three spaces in, one level down");
        // A value carries its share of the total in parentheses; the number is the first token.
        assert_eq!(fit.entities[2].number("ALMs needed"), Some(88.5));
        // A column can be asked for by any prefix of its name, which is how the map survives a
        // version whose header carries an annotation.
        assert_eq!(fit.entities[2].number("ALMs needed [=A-B+C]"), Some(88.5));
        assert_eq!(fit.entities[1].number("ALMs needed"), Some(160.0));
        assert_eq!(fit.entities[2].number("ALMs"), Some(88.5));
    }

    #[test]
    fn a_report_without_the_table_is_not_a_fit() {
        assert!(parse("Some other report\nDevice: 5CEBA4F23C8\n").is_none());
    }

    #[test]
    fn the_leaf_is_what_the_bar_is_labelled_with() {
        assert_eq!(truncate("ap_core|video_inst", 32), "video_inst");
        assert_eq!(truncate("a|b|c", 32), "c");
        assert_eq!(truncate("abcdef", 4), "abc…");
    }
}
