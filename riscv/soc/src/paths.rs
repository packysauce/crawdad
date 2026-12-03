//! The critical path, cell by cell: instruction bit in, device site out.
//!
//! `soc map timing` says which clock misses and by how much. This is the line underneath it — the
//! one that says *which* 40 cells the signal walks through, what each one costs, and where on the
//! fabric each one sits. Quartus will report it from the fitted netlist in seconds:
//!
//! ```text
//! report_timing -setup -npaths 20 -detail full_path -file output_files/ap_core.paths.rpt
//! ```
//!
//! Two facts in that report are worth more than the rest put together. The delay breakdown splits
//! a path into routing (`IC`) and logic (`CELL`) time, which decides whether the fix is a pipeline
//! stage or a floorplan. And every element carries a `Location`, so a path through
//! `LABCELL_X29_Y16_N0` is a path that can be pointed at on the die.

use std::fmt::Write as _;
use std::path::Path;

/// One element of a path: a cell or an interconnect hop.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    /// Nanoseconds from the launch edge to here.
    pub total: f64,
    /// What this element added.
    pub incr: f64,
    /// `IC`, `CELL`, `uTco`, `uTsu`, or empty.
    pub kind: String,
    pub fanout: u32,
    /// The device site, when the report names one: `LABCELL_X29_Y16_N0`.
    pub site: String,
    pub name: String,
}

impl Element {
    /// The `(x, y)` column and row of a logic site, for drawing the walk across the fabric.
    pub fn coordinates(&self) -> Option<(u32, u32)> {
        let at = self.site.find("_X")?;
        let rest = &self.site[at + 2..];
        let mut parts = rest.split('_');
        let x = parts.next()?.parse().ok()?;
        let y = parts.next()?.trim_start_matches('Y').parse().ok()?;
        Some((x, y))
    }
}

/// One reported path.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Critical {
    pub slack: f64,
    pub from: String,
    pub to: String,
    pub launch: String,
    pub latch: String,
    pub arrival: f64,
    pub required: f64,
    /// The report's own "Number of Logic Levels".
    pub levels: u32,
    /// `(phase, group, kind, count, nanoseconds)` from the delay breakdown. `Arrival`/`Data`/`IC`
    /// is the routing between cells, which is the number that decides what to do about a path.
    pub breakdown: Vec<(String, String, String, u32, f64)>,
    pub elements: Vec<Element>,
}

impl Critical {
    /// Nanoseconds of the arrival spent on this phase and kind.
    pub fn leg(&self, group: &str, kind: &str) -> f64 {
        self.breakdown
            .iter()
            .filter(|(phase, g, k, _, _)| phase == "Arrival" && g == group && k.eq_ignore_ascii_case(kind))
            .map(|(_, _, _, _, ns)| ns)
            .sum()
    }

    /// The logic sites in the order the signal visits them, without repeats.
    pub fn walk(&self) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = Vec::new();
        for element in &self.elements {
            if element.kind != "CELL" {
                continue;
            }
            // Only the logic fabric: the clock's IBUF and the global clock network are on the
            // path but are not part of the journey across it.
            let logic = element.site.starts_with("LABCELL_")
                || element.site.starts_with("MLABCELL_")
                || element.site.starts_with("FF_");
            if let Some(at) = element.coordinates() {
                if logic && out.last() != Some(&at) {
                    out.push(at);
                }
            }
        }
        out
    }
}

/// Every path in the report, worst first.
pub fn read(directory: &Path) -> Result<Vec<Critical>, String> {
    let report = crate::fit::newest(directory, ".paths.rpt")?;
    let raw = std::fs::read(&report).map_err(|e| format!("{}: {e}", report.display()))?;
    let text: String = raw.into_iter().map(char::from).collect();
    let paths = parse(&text);
    if paths.is_empty() {
        return Err(format!("{}: no `Path #` sections", report.display()));
    }
    Ok(paths)
}

/// The map: the worst path, its breakdown, and every cell it walks through.
pub fn critical(directory: &Path) -> Result<String, String> {
    Ok(draw(&read(directory)?))
}

/// [`critical`] without a directory: the drawing half, so a test can hand it a report.
pub fn draw(paths: &[Critical]) -> String {
    let mut out = String::from("path\n\n");
    let Some(worst) = paths.first() else {
        return out + "  no paths in the report\n";
    };

    let _ = writeln!(
        out,
        "  {} setup {}, worst {:.3} ns\n",
        paths.len(),
        if paths.len() == 1 { "path" } else { "paths" },
        worst.slack
    );
    let _ = writeln!(out, "  {:<4} {:>9}  from → to", "#", "slack");
    for (index, path) in paths.iter().take(8).enumerate() {
        let _ = writeln!(
            out,
            "  {:<4} {:>9.3}  {} → {}",
            index + 1,
            path.slack,
            shorten(&path.from, 34),
            shorten(&path.to, 34)
        );
    }
    if paths.len() > 8 {
        let _ = writeln!(out, "  … {} more", paths.len() - 8);
    }

    let _ = writeln!(
        out,
        "\npath #1 — {} → {}, {} logic levels",
        worst.launch, worst.latch, worst.levels
    );
    let _ = writeln!(out, "  from    {}", shorten(&worst.from, 78));
    let _ = writeln!(out, "  to      {}", shorten(&worst.to, 78));
    let _ = writeln!(
        out,
        "  {:.3} ns arrival · {:.3} ns required · {:.3} ns slack",
        worst.arrival, worst.required, worst.slack
    );

    // Where the time went. A path that is mostly `IC` is a placement problem; one that is mostly
    // `CELL` is a logic-depth problem, and they are fixed in different files.
    if worst.arrival > 0.0 {
        let _ = writeln!(out, "\n  where the time goes");
        let legs = [
            ("data, routing", worst.leg("Data", "IC")),
            ("data, logic", worst.leg("Data", "Cell")),
            (
                "the clock path",
                worst.leg("Clock", "IC") + worst.leg("Clock", "Cell"),
            ),
        ];
        for (label, ns) in legs {
            if ns <= 0.0 {
                continue;
            }
            let share = ns / worst.arrival * 100.0;
            let _ = writeln!(
                out,
                "    {label:<18} {ns:>7.3} ns  {:>4.0}%  {}",
                share,
                bar(share / 100.0, 24)
            );
        }
    }

    let _ = writeln!(out, "\n  {:<7} {:<7} {:<22} element", "time", "incr", "site");
    let shown: Vec<&Element> = worst
        .elements
        .iter()
        .filter(|element| !element.kind.is_empty())
        .collect();
    for element in shown.iter().take(34) {
        let _ = writeln!(
            out,
            "  {:>7.3} {:>7.3} {:<22} {}",
            element.total,
            element.incr,
            element.site,
            shorten(&element.name, 46)
        );
    }
    if shown.len() > 34 {
        let _ = writeln!(out, "  … {} more elements", shown.len() - 34);
    }

    let walk = worst.walk();
    if walk.len() > 1 {
        let faces: Vec<String> = walk.iter().map(|(x, y)| format!("{x},{y}")).collect();
        let (mut xn, mut xx) = (u32::MAX, 0);
        let (mut yn, mut yx) = (u32::MAX, 0);
        for (x, y) in &walk {
            xn = xn.min(*x);
            xx = xx.max(*x);
            yn = yn.min(*y);
            yx = yx.max(*y);
        }
        let _ = writeln!(
            out,
            "\n  {} logic sites, X{xn}–X{xx}, Y{yn}–Y{yx}",
            walk.len()
        );
        let _ = writeln!(out, "  across the fabric: {}", faces.join(" → "));
    }
    out
}

/// A fraction as a bar.
fn bar(fraction: f64, width: usize) -> String {
    let filled = (fraction.clamp(0.0, 1.0) * width as f64).round() as usize;
    (0..width)
        .map(|i| if i < filled { '█' } else { '·' })
        .collect()
}

/// A net name, cut to the modules that mean something: `ic|spade_machine_inst|sp_core_0|…` is
/// `core|…`.
fn shorten(name: &str, width: usize) -> String {
    let parts: Vec<&str> = name
        .split('|')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .filter(|part| *part != "ic" && *part != "spade_machine_inst")
        .map(|part| part.split(':').next().unwrap_or(part))
        .map(strip_spade)
        .filter(|part| !part.to_ascii_lowercase().starts_with("altsyncram"))
        .filter(|part| !part.eq_ignore_ascii_case("auto_generated"))
        .collect();
    let text = if parts.len() > 4 {
        format!("{}›{}", parts[0], parts[parts.len() - 3..].join("›"))
    } else {
        parts.join("›")
    };
    if text.chars().count() <= width {
        text
    } else {
        let tail: String = text.chars().skip(text.chars().count() - (width - 1)).collect();
        format!("…{tail}")
    }
}

/// `sp_core_0` → `core`: Spade's module prefix and instance suffix are the compiler's, not the
/// design's.
fn strip_spade(part: &str) -> &str {
    let part = part.strip_prefix("sp_").unwrap_or(part);
    match part.rfind('_') {
        Some(at) if part[at + 1..].chars().all(|c| c.is_ascii_digit()) => &part[..at],
        _ => part,
    }
}

/// A boxed-table row with its empty cells kept, because a path row's `RF` and `Fanout` cells are
/// frequently blank and index-based reading cannot afford to lose them.
fn row(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    if !trimmed.starts_with(';') {
        return None;
    }
    let mut cells: Vec<String> = trimmed
        .trim_start_matches(';')
        .split(';')
        .map(|cell| cell.trim().to_string())
        .collect();
    if cells.last().is_some_and(String::is_empty) {
        cells.pop();
    }
    if cells.is_empty() {
        None
    } else {
        Some(cells)
    }
}

fn cell(row: &[String], at: usize) -> &str {
    row.get(at).map(String::as_str).unwrap_or("")
}

fn number(text: &str) -> Option<f64> {
    text.split_whitespace().next()?.parse().ok()
}

/// Read every `Path #n` section.
pub fn parse(text: &str) -> Vec<Critical> {
    let lines: Vec<&str> = text.lines().collect();
    let mut paths = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if !lines[index].trim_start().starts_with("Path #") {
            index += 1;
            continue;
        }
        let start = index;
        let end = lines[start + 1..]
            .iter()
            .position(|line| line.trim_start().starts_with("Path #"))
            .map(|offset| start + 1 + offset)
            .unwrap_or(lines.len());
        paths.push(section(&lines[start..end]));
        index = end;
    }
    paths
}

/// One `Path #n` section: the summary properties, the breakdown, and the arrival elements.
fn section(lines: &[&str]) -> Critical {
    let mut path = Critical::default();
    let mut in_arrival = false;
    let mut in_summary = false;
    let mut phase = String::new();
    let mut group = String::new();

    for line in lines {
        let Some(cells) = row(line) else { continue };
        let head = cell(&cells, 0);

        // The named rows come first: they are spread across several tables, and their shape is
        // the only thing that identifies them.
        match head {
            "Number of Logic Levels" => {
                path.levels = cell(&cells, 2).parse().unwrap_or(0);
                in_summary = false;
                continue;
            }
            "Arrival Path" | "Required Path" => {
                phase = head.trim_end_matches(" Path").to_string();
                group.clear();
                in_summary = false;
                continue;
            }
            "Clock" | "Data" => {
                group = head.to_string();
                continue;
            }
            "IC" | "Cell" => {
                if !phase.is_empty() {
                    path.breakdown.push((
                        phase.clone(),
                        group.clone(),
                        head.to_string(),
                        cell(&cells, 2).parse().unwrap_or(0),
                        number(cell(&cells, 3)).unwrap_or(0.0),
                    ));
                }
                continue;
            }
            "Data Arrival Path" => {
                in_arrival = true;
                in_summary = false;
                continue;
            }
            _ => {}
        }

        // The arrival table: `Total ; Incr ; RF ; Type ; Fanout ; Location ; Element`.
        if in_arrival {
            if head == "Total" && cell(&cells, 1) == "Incr" {
                continue;
            }
            if cells.len() >= 7 {
                let (Some(total), Some(incr)) = (number(&cells[0]), number(&cells[1])) else {
                    continue;
                };
                path.elements.push(Element {
                    total,
                    incr,
                    kind: cell(&cells, 3).to_string(),
                    fanout: cell(&cells, 4).parse().unwrap_or(0),
                    site: cell(&cells, 5).to_string(),
                    name: cell(&cells, 6).to_string(),
                });
            }
            continue;
        }

        if head == "Property" && cell(&cells, 1) == "Value" {
            in_summary = true;
            continue;
        }
        if in_summary && cells.len() >= 2 {
            let value = cell(&cells, 1).to_string();
            match head {
                "From Node" => path.from = value,
                "To Node" => path.to = value,
                "Launch Clock" => path.launch = value,
                "Latch Clock" => path.latch = value,
                "Data Arrival Time" => path.arrival = number(&value).unwrap_or(0.0),
                "Data Required Time" => path.required = number(&value).unwrap_or(0.0),
                "Slack" => path.slack = number(&value).unwrap_or(0.0),
                _ => {
                    // Anything else ends the summary table.
                    in_summary = false;
                }
            }
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "\
Path #1: Setup slack is -10.193 (VIOLATED)
==============================================================
; Path Summary
+--------------------+----------------------------------------------+
; Property           ; Value                                        ;
+--------------------+----------------------------------------------+
; From Node          ; ic|pocket|sp_core_0|instr[5]                 ;
; To Node            ; ic|pocket|sp_bus_0|sp_dataram_0|lane1|d[6]    ;
; Launch Clock       ; clk_74a                                      ;
; Latch Clock        ; clk_74a                                      ;
; Data Arrival Time  ; 27.383                                       ;
; Data Required Time ; 17.190                                       ;
; Slack              ; -10.193 (VIOLATED)                           ;
+--------------------+----------------------------------------------+
; Number of Logic Levels ;        ; 15    ;             ;            ;       ;       ;
;  Arrival Path
;   Data
;    IC            ;        ; 23    ; 15.285      ; 66     ; 0.000 ; 1.906 ;
;    Cell          ;        ; 24    ; 7.915       ; 34     ; 0.000 ; 1.256 ;
; Data Arrival Path
+----------+---------+----+------+--------+----------------------+----------------------+
; Total    ; Incr    ; RF ; Type ; Fanout ; Location             ; Element              ;
+----------+---------+----+------+--------+----------------------+----------------------+
; 4.183    ; 0.000   ;    ;      ;        ;                      ; launch edge time     ;
; 5.220    ; 0.356   ; RR ; IC   ; 1      ; LABCELL_X28_Y17_N45  ; matcher|check|x      ;
; 5.880    ; 0.660   ; RR ; CELL ; 2      ; LABCELL_X28_Y17_N45  ; matcher|check|add    ;
; 6.494    ; 0.614   ; RR ; IC   ; 1      ; LABCELL_X29_Y16_N0   ; overlaps|less        ;
; 27.383   ; 20.889  ; RF ; CELL ; 1      ; LABCELL_X25_Y21_N30  ; dataram|write        ;
+----------+---------+----+------+--------+----------------------+----------------------+
";

    #[test]
    fn a_path_keeps_its_endpoints_slack_and_levels() {
        let paths = parse(REPORT);
        assert_eq!(paths.len(), 1);
        let path = &paths[0];
        assert_eq!(path.slack, -10.193);
        assert_eq!(path.launch, "clk_74a");
        assert_eq!(path.levels, 15);
        assert!(path.from.ends_with("instr[5]"));
    }

    #[test]
    fn the_breakdown_separates_routing_from_logic() {
        let path = &parse(REPORT)[0];
        assert_eq!(path.leg("Data", "IC"), 15.285);
        assert_eq!(path.leg("Data", "Cell"), 7.915);
        assert_eq!(path.leg("Clock", "IC"), 0.0);
    }

    #[test]
    fn elements_keep_their_device_site() {
        let path = &parse(REPORT)[0];
        let cell = path
            .elements
            .iter()
            .find(|element| element.kind == "CELL")
            .expect("a cell");
        assert_eq!(cell.site, "LABCELL_X28_Y17_N45");
        assert_eq!(cell.coordinates(), Some((28, 17)));
    }

    #[test]
    fn the_walk_is_the_logic_sites_without_repeats() {
        let path = &parse(REPORT)[0];
        assert_eq!(path.walk(), vec![(28, 17), (25, 21)]);
    }

    #[test]
    fn a_report_with_no_paths_is_not_a_path_map() {
        assert!(parse("nothing here\n").is_empty());
    }
}
