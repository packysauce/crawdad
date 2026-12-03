//! Static timing, read: how much of each clock's period is actually used.
//!
//! This is the map that answers "how fast could this run" and "which clock is the slow one".
//! Quartus writes `output_files/<top>.sta.rpt`; the interesting parts are four boxed tables —
//! the clock list, an Fmax summary, setup and hold slacks per clock, and a status table that says
//! which clocks were constrained at all. An *unconstrained* clock is a hole in the analysis, so it
//! is reported even though it has no numbers.
//!
//! Like [`crate::fit`], this reads external data by shape: columns are looked up by name, and a
//! column a different Quartus version did not write is simply absent.

use std::fmt::Write as _;
use std::path::Path;

use crate::fit::cells;

/// One clock, with whatever the report says about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clock {
    pub name: String,
    /// `Base` or `Generated`, in the report's words.
    pub kind: String,
    /// The constrained period, in nanoseconds.
    pub period: f64,
    /// The constrained frequency, in MHz.
    pub mhz: Option<f64>,
    /// The frequency the fitter measured, in MHz.
    pub fmax: Option<f64>,
    pub restricted: Option<f64>,
    pub setup: Option<f64>,
    pub hold: Option<f64>,
    /// False when the report's status table lists the clock as unconstrained.
    pub constrained: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timing {
    pub clocks: Vec<Clock>,
}

/// Read the timing report out of a Quartus output directory.
pub fn read(directory: &Path) -> Result<Timing, String> {
    let report = crate::fit::newest(directory, ".sta.rpt")?;
    let bytes = std::fs::read(&report).map_err(|e| format!("{}: {e}", report.display()))?;
    let text: String = bytes.into_iter().map(char::from).collect();
    parse(&text).ok_or_else(|| format!("{}: no clock tables", report.display()))
}

/// The map: one row per clock, the bar the fraction of the achievable frequency it actually runs at.
pub fn clocks(directory: &Path) -> Result<String, String> {
    Ok(draw(&read(directory)?))
}

/// [`clocks`] without a directory: the drawing half, so a test can hand it a report.
pub fn draw(timing: &Timing) -> String {
    let mut out = String::from("timing\n\n");
    if timing.clocks.is_empty() {
        return out + "  no clocks in the report\n";
    }

    let width = 44;
    let _ = writeln!(
        out,
        "  {:<width$} {:>8} {:>10} {:>10} {:>7} {:>7}  of the cycle",
        "clock", "period", "required", "fmax", "setup", "hold"
    );
    for clock in &timing.clocks {
        let used = match (clock.mhz, clock.fmax) {
            (Some(required), Some(fmax)) if fmax > 0.0 => required / fmax,
            _ => 0.0,
        };
        let bar: String = (0..20)
            .map(|i| {
                if clock.constrained && (i as f64) < used * 20.0 {
                    '█'
                } else if clock.constrained {
                    '·'
                } else {
                    ' '
                }
            })
            .collect();
        let _ = writeln!(
            out,
            "  {:<width$} {:>8} {:>10} {:>10} {:>7} {:>7}  {} {}",
            shorten(&clock.name, width),
            format!("{:.3}", clock.period),
            clock.mhz.map(mhz).unwrap_or_else(|| "-".into()),
            clock.fmax.map(mhz).unwrap_or_else(|| "-".into()),
            clock.setup.map(ns).unwrap_or_else(|| "-".into()),
            clock.hold.map(ns).unwrap_or_else(|| "-".into()),
            bar,
            match (clock.constrained, clock.fmax) {
                (false, _) => "unconstrained".to_string(),
                (true, None) => "no paths".to_string(),
                (true, Some(_)) => format!("{:>3.0}%", used * 100.0),
            },
        );
    }

    // The one line a reader of a timing map needs: does it close, and by how much.
    let worst = timing
        .clocks
        .iter()
        .filter(|clock| clock.constrained)
        .filter_map(|clock| clock.setup.map(|setup| (setup, clock)))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((setup, clock)) = worst {
        let _ = writeln!(
            out,
            "\n  worst setup slack {setup:.3} ns on {} — {}",
            shorten(&clock.name, width),
            if setup < 0.0 {
                "the design does not close"
            } else {
                "it closes, with room"
            }
        );
    }
    let loose: Vec<&Clock> = timing.clocks.iter().filter(|c| !c.constrained).collect();
    if !loose.is_empty() {
        out.push('\n');
        for clock in loose {
            let _ = writeln!(
                out,
                "  {} has no clock constraint: nothing below says it meets anything",
                shorten(&clock.name, width)
            );
        }
    }
    out
}

fn mhz(value: f64) -> String {
    format!("{value:.2} MHz")
}

fn ns(value: f64) -> String {
    format!("{value:.3}")
}

fn shorten(name: &str, width: usize) -> String {
    if name.chars().count() <= width {
        return name.to_string();
    }
    let tail: String = name
        .chars()
        .rev()
        .take(width - 1)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("…{tail}")
}

/// A boxed table: the heading above it, its header row, and its rows.
struct Table {
    heading: String,
    header: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Table {
    fn column(&self, prefix: &str) -> Option<usize> {
        self.header.iter().position(|name| {
            name.to_ascii_lowercase()
                .starts_with(&prefix.to_ascii_lowercase())
        })
    }

    fn get(&self, row: &[String], column: Option<usize>) -> String {
        column
            .and_then(|at| row.get(at))
            .cloned()
            .unwrap_or_default()
    }
}

/// Parse the four tables this map needs. Tolerant: a missing one just leaves its fields empty.
pub fn parse(text: &str) -> Option<Timing> {
    let tables = tables(text);
    let mut timing = Timing::default();

    let clock_table = tables
        .iter()
        .find(|table| table.column("Clock Name").is_some())?;
    let (name_at, kind_at, period_at, mhz_at) = (
        clock_table.column("Clock Name"),
        clock_table.column("Type"),
        clock_table.column("Period"),
        clock_table.column("Frequency"),
    );
    for row in &clock_table.rows {
        let name = clock_table.get(row, name_at);
        if name.is_empty() {
            continue;
        }
        timing.clocks.push(Clock {
            name,
            kind: clock_table.get(row, kind_at),
            period: clock_table.get(row, period_at).parse().unwrap_or(0.0),
            mhz: number(&clock_table.get(row, mhz_at)),
            constrained: true,
            ..Default::default()
        });
    }

    for clock in &mut timing.clocks {
        let fmax = tables
            .iter()
            .find(|table| table.heading.contains("Fmax Summary") && table.column("Fmax").is_some());
        if let Some(table) = fmax {
            let name_at = table.column("Clock Name");
            if let Some(row) = table
                .rows
                .iter()
                .find(|row| table.get(row, name_at) == clock.name)
            {
                clock.fmax = number(&table.get(row, table.column("Fmax")));
                clock.restricted = number(&table.get(row, table.column("Restricted Fmax")));
            }
        }
        for (heading, into) in [
            ("Setup Summary", &mut clock.setup),
            ("Hold Summary", &mut clock.hold),
        ] {
            let Some(table) = tables
                .iter()
                .find(|table| table.heading.contains(heading) && table.column("Clock").is_some())
            else {
                continue;
            };
            let name_at = table.column("Clock");
            if let Some(row) = table
                .rows
                .iter()
                .find(|row| table.get(row, name_at) == clock.name)
            {
                *into = number(&table.get(row, table.column("Slack")));
            }
        }
        // The status table is the only place that says a clock was constrained at all. A clock
        // missing from it is not analysed, so it is not constrained either.
        if let Some(table) = tables
            .iter()
            .find(|table| table.heading.contains("Clock Status Summary"))
        {
            clock.constrained = table.rows.iter().any(|row| {
                row.first().map(String::as_str) == Some(clock.name.as_str())
                    && row.last().map(String::as_str) == Some("Constrained")
            });
        }
    }
    Some(timing)
}

/// `74.25 MHz` → `74.25`; `5.854` → `5.854`; `N/A` → `None`.
fn number(cell: &str) -> Option<f64> {
    cell.split_whitespace().next()?.parse().ok()
}

/// Every boxed table in the report, in order.
fn tables(text: &str) -> Vec<Table> {
    let mut out: Vec<Table> = Vec::new();
    let mut heading = String::new();
    let mut open: Option<Table> = None;
    for line in text.lines() {
        if line.trim_start().starts_with('+') {
            // The rule under the header is not a close: closing there would lose every table,
            // because the header is the only row a table has when it arrives.
            if open.as_ref().is_some_and(|table| !table.rows.is_empty()) {
                if let Some(table) = open.take() {
                    out.push(table);
                }
            }
            continue;
        }
        let Some(row) = cells(line) else {
            // `cells` wants a separator, so a one-cell line — the table's title — arrives here.
            let title = line
                .trim()
                .trim_matches(|c| c == ';' || c == '-' || c == ' ');
            if !title.is_empty() && line.trim().starts_with(';') {
                heading = title.to_string();
            }
            continue;
        };
        if row.is_empty() {
            continue;
        }
        match &mut open {
            None => {
                if row.len() == 1 {
                    heading = row[0].clone();
                } else {
                    open = Some(Table {
                        heading: heading.clone(),
                        header: row,
                        rows: Vec::new(),
                    });
                }
            }
            Some(table) => table.rows.push(row),
        }
    }
    if let Some(table) = open {
        if !table.rows.is_empty() {
            out.push(table);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "\
; Clocks                                                                              ;
+--------------+-----------+--------+------------+--------+--------+-----+
; Clock Name   ; Type      ; Period ; Frequency  ; Rise   ; Fall   ; Duty Cycle ;
+--------------+-----------+--------+------------+--------+--------+-----+
; clk_74a      ; Base      ; 13.468 ; 74.25 MHz  ; 0.000  ; 6.734  ;            ;
; pll|divclk   ; Generated ; 81.359 ; 12.29 MHz  ; 0.000  ; 40.679 ; 50.00      ;
+--------------+-----------+--------+------------+--------+--------+-----+

+------------------------------+
; Slow 1100mV 85C Model Fmax Summary ;
+------------+-----------------+--------------+------+
; Fmax       ; Restricted Fmax ; Clock Name   ; Note ;
+------------+-----------------+--------------+------+
; 131.34 MHz ; 131.34 MHz      ; clk_74a      ;      ;
+------------+-----------------+--------------+------+

+------------------------------------------------+
; Slow 1100mV 85C Model Setup Summary            ;
+--------------+--------+---------------+
; Clock        ; Slack  ; End Point TNS ;
+--------------+--------+---------------+
; clk_74a      ; 5.854  ; 0.000         ;
+--------------+--------+---------------+

+----------------------------------------------+
; Clock Status Summary                         ;
+--------------+--------------+-----------+---------------+
; Target       ; Clock        ; Type      ; Status        ;
+--------------+--------------+-----------+---------------+
; clk_74a      ; clk_74a      ; Base      ; Constrained   ;
; audgen_mclk  ;              ; Base      ; Unconstrained ;
+--------------+--------------+-----------+---------------+
";

    #[test]
    fn reads_the_period_fmax_and_slack_of_a_clock() {
        let timing = parse(REPORT).expect("the report has a clock table");
        let clock = &timing.clocks[0];
        assert_eq!(clock.name, "clk_74a");
        assert_eq!(clock.period, 13.468);
        assert_eq!(clock.mhz, Some(74.25));
        assert_eq!(clock.fmax, Some(131.34));
        assert_eq!(clock.setup, Some(5.854));
    }

    #[test]
    fn a_clock_with_no_constraint_says_so() {
        let timing = parse(REPORT).expect("the report has a clock table");
        assert!(
            !timing.clocks[1].constrained,
            "pll|divclk is not in the status table, so it is"
        );
    }

    #[test]
    fn the_map_draws_one_bar_per_clock() {
        let timing = parse(REPORT).expect("the report has a clock table");
        let text = super::draw(&timing);
        assert!(text.contains("clk_74a"));
        assert!(text.contains("█"), "the bar is drawn");
    }
}
