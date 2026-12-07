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

/// The cost of distance, measured: `map rate --fit <dir>`.
///
/// Every element a path reports carries its `incr` and, for logic, the device site it landed on.
/// Consecutive logic elements therefore give a *hop*: a Manhattan distance in columns and rows,
/// and the nanoseconds it cost. Regress one on the other and the fabric has a price per column.
///
/// This is the number that turns "the comparator is nineteen columns from `pc`" into a decision:
/// `2.411 ns / 19 = 0.127 ns per column`, so moving it ten columns closer is worth ~1.3 ns, and
/// duplicating a driver — which adds endpoints without shortening a wire — is worth nothing.
/// Without it every placement experiment is a guess with a ten-minute oracle, which is exactly
/// how two of them were spent.
///
/// It also states the **budget**: the travel a path can afford and still meet timing. That is
/// the constraint a placement has to satisfy, and it is arithmetic rather than taste.
pub fn rate(directory: &Path) -> Result<String, String> {
    let paths = read(directory)?;
    // A wire is an `IC` row: its `incr` is the interconnect's contribution and its site is the
    // cell it lands on, so the span is from the last logic cell to there. The `CELL` row that
    // follows is the destination's own logic, which is not distance and must not be in the fit —
    // regressing on it gave 0.017 ns per column and an r² *below* zero, which is the model
    // saying "distance explains nothing", when the truth was that the sample was the wrong rows.
    let mut hops: Vec<(u32, f64)> = Vec::new();
    let mut travel: Vec<(u32, f64, f64)> = Vec::new();
    for path in &paths {
        let mut last: Option<(u32, u32)> = None;
        let mut columns = 0u32;
        for element in &path.elements {
            let logic = element.site.starts_with("LABCELL_")
                || element.site.starts_with("MLABCELL_")
                || element.site.starts_with("FF_");
            let Some(here) = element.coordinates() else { continue };
            match element.kind.as_str() {
                "IC" if logic => {
                    if let Some(there) = last {
                        let d = there.0.abs_diff(here.0) + there.1.abs_diff(here.1);
                        if d > 0 {
                            hops.push((d, element.incr));
                            columns += d;
                        }
                    }
                }
                "CELL" if logic => last = Some(here),
                _ => {}
            }
        }
        travel.push((columns, path.leg("Data", "IC"), path.slack));
    }
    if hops.is_empty() {
        return Err("no wire on any path joins two logic sites".into());
    }

    let (intercept, slope, r2) = line(&hops);

    let mut out = String::from("rate\n\n");
    let _ = writeln!(
        out,
        "  {} wires over {} paths, measured from one logic site to the next",
        hops.len(),
        paths.len()
    );
    let _ = writeln!(
        out,
        "  a wire costs      {intercept:.3} ns + {slope:.4} ns per column+row   (r² {r2:.2})"
    );
    let _ = writeln!(
        out,
        "  median wire       {} columns, {:.3} ns",
        median_distance(&hops),
        median_cost(&hops)
    );
    let _ = writeln!(
        out,
        "  a move of ten columns buys {:.3} ns",
        slope * 10.0
    );

    if let Some((columns, routing, slack)) = travel
        .iter()
        .copied()
        .min_by(|a, b| a.2.total_cmp(&b.2))
    {
        let _ = writeln!(out);
        let _ = writeln!(out, "  the worst path, -{:.3} ns", -slack);
        let _ = writeln!(
            out,
            "    travels {columns} columns; its wires cost {routing:.3} ns of the arrival"
        );
        if slope > 0.0 {
            // Every nanosecond of the deficit has to come out of something; if it all came out of
            // wire, this is how much wire the path may keep.
            let keep = ((routing + slack) / slope).max(0.0);
            let _ = writeln!(
                out,
                "    it can afford {keep:.0} columns and uses {columns} — shorten the walk by {:.0}, or buy {:.3} ns of logic",
                (columns as f64 - keep).max(0.0),
                -slack
            );
        }
    }
    Ok(out)
}

/// Least squares of nanoseconds against distance in columns: `(intercept, slope, r²)`.
///
/// Split out so the arithmetic can be tested without a Quartus report. The intercept is not
/// noise — it is the LAB's own input route, and on this design it is **0.836 ns**, fourteen
/// times the per-column term. That single number says placement is a weak lever: a wire pays
/// most of its cost before it goes anywhere.
fn line(hops: &[(u32, f64)]) -> (f64, f64, f64) {
    let n = hops.len() as f64;
    if n == 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let mean_d: f64 = hops.iter().map(|(d, _)| *d as f64).sum::<f64>() / n;
    let mean_ns: f64 = hops.iter().map(|(_, ns)| *ns).sum::<f64>() / n;
    let cov: f64 = hops
        .iter()
        .map(|(d, ns)| (*d as f64 - mean_d) * (ns - mean_ns))
        .sum();
    let var: f64 = hops.iter().map(|(d, _)| (*d as f64 - mean_d).powi(2)).sum();
    let slope = if var > 0.0 { cov / var } else { 0.0 };
    let intercept = mean_ns - slope * mean_d;
    let ss_tot: f64 = hops.iter().map(|(_, ns)| (ns - mean_ns).powi(2)).sum();
    let ss_res: f64 = hops
        .iter()
        .map(|(d, ns)| (ns - (intercept + slope * *d as f64)).powi(2))
        .sum();
    let r2 = if ss_tot > 0.0 { 1.0 - ss_res / ss_tot } else { 0.0 };
    (intercept, slope, r2)
}

fn median_distance(hops: &[(u32, f64)]) -> u32 {
    let mut d: Vec<u32> = hops.iter().map(|(d, _)| *d).collect();
    d.sort_unstable();
    d.get(d.len() / 2).copied().unwrap_or(0)
}

fn median_cost(hops: &[(u32, f64)]) -> f64 {
    let mut ns: Vec<f64> = hops.iter().map(|(_, ns)| *ns).collect();
    ns.sort_by(f64::total_cmp);
    ns.get(ns.len() / 2).copied().unwrap_or(0.0)
}

/// The map: the worst path, its breakdown, and every cell it walks through.
pub fn critical(directory: &Path) -> Result<String, String> {
    // The netlist Quartus read is the one next to its output directory, and it carries the source
    // attribute on every declaration.
    let verilog = directory
        .parent()
        .map(|fpga| fpga.join("generated/spade.sv"))
        .unwrap_or_default();
    Ok(draw(&read(directory)?, &sources(&verilog)))
}

/// The fabric, with the worst path drawn on it.
///
/// The timing report's numbers say *what* is slow; this says *where*, which is the difference
/// between "routing is 11 ns" and "the path walks from X19 to X35". Coordinates come from the
/// sites the fitter placed the cells on; a cycle is one LAB, and the grid is the device's own.
pub fn die(directory: &Path) -> Result<String, String> {
    let paths = read(directory)?;
    let Some(worst) = paths.first() else {
        return Ok("die\n\n  no paths in the report\n".to_string());
    };
    let walk = worst.walk();
    let Some(&(fx, fy)) = walk.first() else {
        return Ok("die\n\n  the path never leaves the clock network\n".to_string());
    };
    let (lx, ly) = *walk.last().unwrap_or(&(fx, fy));

    // Cropped to the path, because the device is a sea of empty LABs and the shape of the walk is
    // the thing worth seeing.
    const MARGIN: u32 = 2;
    let x0 = walk.iter().map(|(x, _)| *x).min().unwrap_or(fx).saturating_sub(MARGIN);
    let y0 = walk.iter().map(|(_, y)| *y).min().unwrap_or(fy).saturating_sub(MARGIN);
    let x1 = walk.iter().map(|(x, _)| *x).max().unwrap_or(lx) + MARGIN;
    let y1 = walk.iter().map(|(_, y)| *y).max().unwrap_or(ly) + MARGIN;
    let (width, height) = (x1 - x0 + 1, y1 - y0 + 1);

    let mut grid = vec![vec!['·'; width as usize]; height as usize];
    for (step, (x, y)) in walk.iter().enumerate() {
        let mark = if step == 0 {
            'S'
        } else if step + 1 == walk.len() {
            'E'
        } else {
            char::from_digit((step % 10) as u32, 10).unwrap_or('#')
        };
        grid[(*y - y0) as usize][(*x - x0) as usize] = mark;
    }

    let mut out = String::from("die\n\n");
    let _ = writeln!(
        out,
        "  X{x0}..{x1} Y{y0}..{y1} — {} hops, {:.3} ns arrival, {:.3} of it routing",
        walk.len(),
        worst.arrival,
        worst.leg("Data", "IC")
    );
    let _ = writeln!(out, "  S launch, E latch, digits the order the signal visits them\n");
    for (y, row) in grid.iter().enumerate() {
        let _ = writeln!(out, "  {:>2} {}", y0 + y as u32, row.iter().collect::<String>());
    }
    let _ = write!(out, "     ");
    for x in 0..width {
        out.push(if (x0 + x) % 10 == 0 {
            char::from_digit(((x0 + x) / 10) % 10, 10).unwrap_or('#')
        } else {
            ' '
        });
    }
    out.push_str("\n\n  the hops, with what each one cost\n");
    let mut last: Option<(u32, u32)> = None;
    for element in &worst.elements {
        if element.kind != "CELL" {
            continue;
        }
        let Some(at) = element.coordinates() else { continue };
        // The clock arrives by IBUF and global network; it is on the path but not a hop of it.
        if element.site.starts_with("IOIBUF") || element.site.starts_with("CLKCTRL") {
            continue;
        }
        if last == Some(at) {
            continue;
        }
        last = Some(at);
        let _ = writeln!(
            out,
            "  ({:>2},{:>2})  {:>7.3} ns  {:+6.3}  {}",
            at.0,
            at.1,
            element.total,
            element.incr,
            element.site
        );
    }
    Ok(out)
}

/// The whole device, one character per LAB, with the worst path picked out.
///
/// `die` shows the path and where it wanders; this shows what it wanders *past*. Every register the
/// fitter placed is a dot here, so the shape of the design — a hot core, a sparse edge, the memory
/// blocks it has to reach — is visible at once. The path is `*`, so the two views are one.
pub fn occupancy(directory: &Path) -> Result<String, String> {
    let placement = std::fs::read_to_string(directory.join("ap_core.placement.rpt"))
        .map_err(|e| format!("ap_core.placement.rpt: {e} — `board/quartus.sh` writes it"))?;

    let mut cells: std::collections::BTreeMap<(u32, u32), usize> = Default::default();
    for line in placement.lines().skip(1) {
        let Some((site, _)) = line.split_once('\t') else { continue };
        let Some((x, y)) = coordinates_of(site) else { continue };
        *cells.entry((x, y)).or_default() += 1;
    }
    if cells.is_empty() {
        return Err("no placed registers in the report".to_string());
    }

    let walk = read(directory)
        .ok()
        .and_then(|paths| paths.first().map(|p| p.walk()))
        .unwrap_or_default();

    let x0 = cells.keys().map(|(x, _)| *x).min().unwrap_or(0).saturating_sub(1);
    let y0 = cells.keys().map(|(_, y)| *y).min().unwrap_or(0).saturating_sub(1);
    let x1 = cells.keys().map(|(x, _)| *x).max().unwrap_or(0) + 1;
    let y1 = cells.keys().map(|(_, y)| *y).max().unwrap_or(0) + 1;

    let mut out = String::from("occupancy\n\n");
    let _ = writeln!(
        out,
        "  {} registers on {} LABs ({:.1} each), in X{x0}..{x1} Y{y0}..{y1}",
        cells.values().sum::<usize>(),
        cells.len(),
        cells.values().sum::<usize>() as f64 / cells.len().max(1) as f64
    );
    let _ = writeln!(out, "  1-9 registers in a LAB, `+` for ten or more, `*` the worst path\n");
    for y in y0..=y1 {
        let row: String = (x0..=x1)
            .map(|x| {
                if walk.contains(&(x, y)) {
                    '*'
                } else {
                    match cells.get(&(x, y)).copied().unwrap_or(0) {
                        0 => ' ',
                        1..=9 => char::from_digit(cells[&(x, y)] as u32, 10).unwrap_or('+'),
                        _ => '+',
                    }
                }
            })
            .collect();
        let _ = writeln!(out, "  {y:>2} {row}");
    }
    let _ = write!(out, "     ");
    for x in x0..=x1 {
        out.push(if x % 10 == 0 {
            char::from_digit((x / 10) % 10, 10).unwrap_or('#')
        } else {
            ' '
        });
    }
    out.push('\n');
    Ok(out)
}

/// What a net reaches: the count of endpoints of each kind within the walk's depth.
///
/// This is the question a timing report cannot answer and a fit answers only by surprise. The
/// state register reaches **seventeen write enables** in six hops — so masking `valid` with a phase
/// bit was never going to isolate it, and a change that moved the matcher off the bus path put it
/// on one of those seventeen instead.
pub fn cone(directory: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(directory.join("ap_core.cone.rpt"))
        .map_err(|e| format!("ap_core.cone.rpt: {e} — `board/quartus.sh` writes it"))?;
    let rows: Vec<(&str, &str, u32)> = text
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let node = parts.next()?;
            let kind = parts.next()?;
            let count = parts.next()?.parse().ok()?;
            Some((node, kind, count))
        })
        .collect();
    if rows.is_empty() {
        return Ok("cone\n\n  nothing walked — the report is empty\n".to_string());
    }

    let mut out = String::from("cone\n\n");
    let _ = writeln!(out, "  {:<20} {:<14} {:>6}", "net", "endpoint", "count");
    let mut node: Option<&str> = None;
    for (at, kind, count) in &rows {
        if node != Some(at) {
            node = Some(at);
            let _ = writeln!(out);
        }
        let mark = if *kind == "write-enable" { " ←" } else { "" };
        let _ = writeln!(out, "  {at:<20} {kind:<14} {count:>6}{mark}");
    }
    out.push_str(
        "\n  A net that reaches a write enable is a net whose timing cannot be hidden behind a\n  \
         phase bit: the enable is live whenever that register is.
",
    );
    Ok(out)
}

/// Where the nanoseconds go, element by element — and summed by the module they belong to.
///
/// The summary says "logic 6.9 ns, routing 10.2 ns", which is true and useless: it does not say
/// which logic. The report names every element, so this ranks them, and then groups them by the
/// function the netlist kept in the name — `overlaps` is sixteen comparators, `decide` is the
/// priority chain — which is the shape of the answer.
pub fn waterfall(directory: &Path) -> Result<String, String> {
    let paths = read(directory)?;
    let Some(worst) = paths.first() else {
        return Ok("waterfall\n\n  no paths in the report\n".to_string());
    };

    let mut out = String::from("waterfall\n\n");
    let _ = writeln!(
        out,
        "  path #1, {:.3} ns arrival in {} levels\n",
        worst.arrival, worst.levels
    );

    // Grouped: a module's total is what a change to that module would give back.
    let mut by_group: std::collections::BTreeMap<String, (f64, usize)> = Default::default();
    for element in &worst.elements {
        // The report interleaves its own phase rows (clock path, data path, latch edge) with the
        // cells; only the cells are something a change could remove.
        if element.kind != "CELL" {
            continue;
        }
        let group = group_of(&element.name);
        let entry = by_group.entry(group).or_default();
        entry.0 += element.incr;
        entry.1 += 1;
    }
    let mut ranked: Vec<_> = by_group.into_iter().collect();
    ranked.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0));

    let _ = writeln!(out, "  {:<28} {:>5} {:>8}  share", "module", "cells", "ns");
    for (group, (ns, cells)) in ranked.iter().take(12) {
        let bar = "█".repeat((ns / worst.arrival * 60.0).round() as usize);
        let _ = writeln!(
            out,
            "  {group:<28} {cells:>5} {ns:>8.3}  {bar}",
            group = shorten(group, 28)
        );
    }

    let _ = writeln!(out, "\n  and in order, with the running total\n");
    for element in worst.elements.iter().take(40) {
        let bar = "▏".repeat((element.incr * 40.0).round() as usize);
        let _ = writeln!(
            out,
            "  {:>7.3}  {:+6.3}  {:<26} {}",
            element.total,
            element.incr,
            shorten(&element.name, 26),
            bar
        );
    }
    out.push_str(
        "\n  `incr` is what this element added; a group's total is what removing the work would give\n  \
         back, ignoring what the router would do with the space.
",
    );
    Ok(out)
}

/// The instance a netlist element belongs to: `core›overlaps›LessThan0~0›datae` is `overlaps`.
///
/// The report writes hierarchy as `›` in the element column and the leaf last, so the second
/// segment is the function the fitter kept — which is the unit a change would be made in.
fn group_of(name: &str) -> String {
    // Spade's `fn` is inlined, so the fitter has no `overlaps` or `decide` instance to name — the
    // cells it made keep the *operation* instead (`LessThan17~11`, `Equal65~14`). Grouping by that
    // is what answers "how much of this path is the comparators".
    let parts: Vec<&str> = name.split('|').filter(|part| !part.is_empty()).collect();
    let leaf = match parts.len() {
        0 => return "top".to_string(),
        1 => parts[0],
        // The last segment is the pin (`datae`, `clk`); the cell is the one before it.
        _ => parts[parts.len() - 2],
    };
    let family = leaf.split(['~', '[']).next().unwrap_or(leaf);
    let family = if family.starts_with("LessThan") {
        "compare (LessThan)"
    } else if family.starts_with("Equal") {
        "compare (Equal)"
    } else if family.starts_with("Add") {
        "carry chain (Add)"
    } else if family.starts_with("_e_") {
        "glue (_e_N)"
    } else if family.starts_with("clk_") {
        "clock input"
    } else if family.is_empty() {
        "other"
    } else {
        family
    };
    family.to_string()
}

/// `FF_X20_Y23_N16` is `(20, 23)`.
fn coordinates_of(site: &str) -> Option<(u32, u32)> {
    let at = site.find("_X")?;
    let rest = &site[at + 2..];
    let mut parts = rest.split('_');
    let x = parts.next()?.parse().ok()?;
    let y = parts.next()?.trim_start_matches('Y').parse().ok()?;
    Some((x, y))
}

/// [`critical`] without a directory: the drawing half, so a test can hand it a report.
pub fn draw(paths: &[Critical], sources: &std::collections::BTreeMap<(String, String), String>) -> String {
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

    let _ = writeln!(
        out,
        "\n  {:<7} {:<7} {:<22} {:<44} source",
        "time", "incr", "site", "element"
    );
    let shown: Vec<&Element> = worst
        .elements
        .iter()
        .filter(|element| !element.kind.is_empty())
        .collect();
    for element in shown.iter().take(34) {
        // Where the signal came from, when the netlist said: the fitter's node names are not the
        // source's, and this is the join that turns a name into a line to go and read.
        let at = candidates(&element.name)
            .and_then(|(signal, modules)| {
                modules
                    .iter()
                    .find_map(|module| sources.get(&(module.clone(), signal.clone())))
            })
            .map(|at| at.as_str())
            .unwrap_or("");
        let _ = writeln!(
            out,
            "  {:>7.3} {:>7.3} {:<22} {:<44} {}",
            element.total,
            element.incr,
            element.site,
            shorten(&element.name, 44),
            at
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

/// Where each signal in the generated Verilog came from.
///
/// Spade writes `(* src = "src/core.spade:202,14" *)` above every declaration, and Quartus keeps
/// the attribute on the net — that is what its *Locate in RTL* does. So the path report's nodes
/// and the source are already joined; the join is a lookup, and this is the table.
pub fn sources(verilog: &Path) -> std::collections::BTreeMap<(String, String), String> {
    let Ok(text) = std::fs::read_to_string(verilog) else {
        return Default::default();
    };
    let mut map = std::collections::BTreeMap::new();
    let mut module = String::new();
    let mut pending: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("module ") {
            module = rest
                .trim()
                .trim_start_matches('\\')
                .split(['(', ' '])
                .next()
                .unwrap_or("")
                .to_string();
            continue;
        }
        if line == "endmodule" {
            module.clear();
            continue;
        }
        if let Some(rest) = line.strip_prefix("(* src = \"") {
            // `file:line,col`, kept whole: one source line can hold three expressions, and the
            // column is what tells them apart.
            pending = rest
                .split('"')
                .next()
                .and_then(|at| at.split(':').nth(1))
                .map(|line| format!("{}:{}", rest.split(':').next().unwrap_or(""), line));
            continue;
        }
        let declares = line.starts_with("reg")
            || line.starts_with("logic")
            || line.starts_with("wire")
            || line.starts_with("input")
            || line.starts_with("output");
        if declares {
            if let (Some(at), Some(name)) = (pending.as_ref(), signal(line)) {
                map.entry((module.clone(), name)).or_insert_with(|| at.clone());
            }
        }
        pending = None;
    }
    map
}

/// The first name a declaration introduces: `reg[31:0] \instr ;` is `instr`.
fn signal(line: &str) -> Option<String> {
    let rest = line.split_once(' ')?;
    let rest = rest.1.trim_start();
    let rest = match rest.strip_prefix('[') {
        Some(after) => after.split_once(']')?.1.trim_start(),
        None => rest,
    };
    let name = rest.trim_start_matches('\\').split(|c: char| c.is_whitespace() || c == ';' || c == ',' || c == '[').next()?;
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

/// The signal a netlist element names, and the modules it could be declared in.
///
/// Quartus writes a node two ways in the same table: `core_top:ic|pocket:…|core:sp_core_0|…` names
/// the entity, and `ic|spade_machine_inst|sp_core_0|…` does not. The last segment is the port
/// inside the net and the one before it is the signal; the modules are the ancestors, nearest
/// first, each read through the `sp_<name>_<n>` instance convention when no entity is given.
fn candidates(name: &str) -> Option<(String, Vec<String>)> {
    const PORTS: &[&str] = &[
        "clk", "q", "i", "o", "cin", "cout", "combout", "sumout", "dataa", "datab", "datac",
        "datad", "datae", "dataf", "inclk", "outclk",
    ];
    let parts: Vec<&str> = name.split('|').filter(|part| !part.is_empty()).collect();
    let mut at = parts.len().checked_sub(1)?;
    if PORTS.contains(&parts[at].split(['[', '~']).next().unwrap_or("")) {
        at = at.checked_sub(1)?;
    }
    let signal = parts[at].split(['[', '~']).next()?.trim().to_string();
    if signal.is_empty() {
        return None;
    }
    let modules = parts[..at]
        .iter()
        .rev()
        .map(|part| match part.split_once(':') {
            Some((entity, _)) => entity.to_string(),
            None => part
                .strip_prefix("sp_")
                .unwrap_or(part)
                .rsplit_once('_')
                .filter(|(_, digits)| digits.chars().all(|c| c.is_ascii_digit()))
                .map(|(name, _)| name.to_string())
                .unwrap_or_else(|| part.to_string()),
        })
        .filter(|module| !module.is_empty())
        .collect();
    Some((signal, modules))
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
/// The same shortening the reports use, for callers that build their own lines.
pub fn short(name: &str, width: usize) -> String {
    shorten(name, width)
}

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
            // The required path is the clock's half of the analysis. It is not part of the
            // journey the data takes, and a shape that counted it would draw the latch's clock
            // tree as another stage.
            "Data Required Path" => {
                in_arrival = false;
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

    /// The fit is a least squares, and the intercept is the part that decides whether placement
    /// is worth trying: a wire that costs 0.8 ns before moving and 0.06 ns per column is a
    /// *count* problem, not a *distance* problem.
    #[test]
    fn the_line_is_the_one_least_squares_gives() {
        // exactly collinear: ns = 0.75 + 0.125 * columns
        let hops = [(2, 1.0), (10, 2.0), (18, 3.0)];
        let (intercept, slope, r2) = line(&hops);
        assert!((intercept - 0.75).abs() < 1e-9, "{intercept}");
        assert!((slope - 0.125).abs() < 1e-9, "{slope}");
        assert!((r2 - 1.0).abs() < 1e-9, "{r2}");

        // A constant is a slope of zero rather than a division by zero, and `r²` is reported as
        // zero because there is no variance for it to explain — the degenerate case, said out
        // loud instead of floating-point NaN.
        let flat = [(3, 2.0), (9, 2.0)];
        let (intercept, slope, r2) = line(&flat);
        assert!((intercept - 2.0).abs() < 1e-9);
        assert!(slope.abs() < 1e-9);
        assert!(r2.abs() < 1e-9);
    }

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

    /// The two naming forms the report uses for the same table, and the signal each one is about.
    #[test]
    fn an_element_names_its_signal_and_the_modules_to_look_in() {
        let (signal, modules) = candidates("core_top:ic|pocket:spade_machine_inst|core:sp_core_0|sp_instr[12]")
            .expect("an element");
        assert_eq!(signal, "sp_instr");
        assert_eq!(modules[0], "core", "the entity, when the report names one");

        // The abbreviated form: no entity, so the `sp_<name>_<n>` convention is the way back.
        let (signal, modules) =
            candidates("ic|spade_machine_inst|sp_core_0|sp_decode_0|_e_12396[1]~11_RTM0146|dataf")
                .expect("an element");
        assert_eq!(signal, "_e_12396", "the bit index and the fitter's suffix are not the name");
        assert_eq!(modules[0], "decode");
        assert!(modules.contains(&"core".to_string()), "the ancestors are still candidates");
    }

    /// Spade writes the attribute above the declaration; the netlist keeps it, which is the whole
    /// reason a fitter's node can name a source line at all.
    #[test]
    fn a_declarations_attribute_is_its_source() {
        let dir = std::env::temp_dir().join("crawdad-sources-test");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("spade.sv");
        std::fs::write(
            &file,
            "module core (\n    (* src = \"src/core.spade:202,14\" *)\n    reg[31:0] \\instr ;\nendmodule\n",
        )
        .unwrap();
        let map = sources(&file);
        assert_eq!(
            map.get(&("core".to_string(), "instr".to_string())),
            Some(&"src/core.spade:202,14".to_string())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_report_with_no_paths_is_not_a_path_map() {
        assert!(parse("nothing here\n").is_empty());
    }

    /// The required path's clock tree is not the data path. A shape fingerprint that counted it
    /// would put the latch's clock cells after the last data cell, which is a stage that is not
    /// there.
    #[test]
    fn the_required_path_is_not_an_arrival_element() {
        const BOTH: &str = "\
Path #1: Setup slack is -1.000 (VIOLATED)
; Data Arrival Path
; Total    ; Incr    ; RF ; Type ; Fanout ; Location             ; Element              ;
; 1.000    ; 1.000   ; RR ; CELL ; 1      ; LABCELL_X1_Y1_N1     ; launch|cell           ;
; Data Required Path
; Total    ; Incr    ; RF ; Type ; Fanout ; Location             ; Element              ;
; 2.000    ; 1.000   ; RR ; CELL ; 1      ; LABCELL_X2_Y2_N2     ; latch|cell            ;
";
        let path = &parse(BOTH)[0];
        assert_eq!(path.elements.len(), 1);
        assert!(path.elements[0].name.contains("launch"));
    }
}

