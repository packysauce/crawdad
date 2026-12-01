//! Read a bench trace and say what it means.
//!
//! A bench writes one line per check when it runs with `+TRACEFILE=<path>`:
//!
//! ```text
//! suite,case,what,a,b,got,want
//! ```
//!
//! (see `riscv/verify/trace.vh`). This reads that back: totals per suite, and — the reason the
//! file exists — the disagreements grouped by what was being checked, so one broken operator
//! shows as one line instead of eighty.
//!
//! The format is plain hex with no padding, so nothing here guesses at column widths and a bench
//! written next year lands in the same report without touching this.

use std::collections::BTreeMap;
use std::fs;

/// One check.
struct Case {
    suite: String,
    what: String,
    a: String,
    b: String,
    got: String,
    want: String,
}

impl Case {
    fn missed(&self) -> bool {
        self.got != self.want
    }
}

fn load(path: &str) -> Result<Vec<Case>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split(',').collect();
        if f.len() != 7 {
            return Err(format!(
                "{path}:{}: {} fields, expected 7: {line}",
                n + 1,
                f.len()
            ));
        }
        out.push(Case {
            suite: f[0].to_string(),
            what: f[2].trim().to_string(),
            a: f[3].to_string(),
            b: f[4].to_string(),
            got: f[5].to_string(),
            want: f[6].to_string(),
        });
    }
    Ok(out)
}

/// Summarise a trace. `Ok(true)` means every case agreed.
pub fn summarise(path: &str) -> Result<bool, String> {
    let cases = load(path)?;

    // A BTreeMap so the report is stable run to run, which is what a diff wants.
    let mut totals: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut misses: BTreeMap<(String, String), (usize, Case)> = BTreeMap::new();

    for case in cases {
        let entry = totals.entry(case.suite.clone()).or_insert((0, 0));
        entry.0 += 1;
        if case.missed() {
            entry.1 += 1;
            let key = (case.suite.clone(), case.what.clone());
            match misses.get_mut(&key) {
                Some((count, _)) => *count += 1,
                None => {
                    misses.insert(key, (1, case));
                }
            }
        }
    }

    for (suite, (total, bad)) in &totals {
        let state = if *bad == 0 {
            "clean".to_string()
        } else {
            format!("{bad} disagreed")
        };
        let s = s(*total);
        println!("{suite}: {total} case{s}, {state}");
    }

    if misses.is_empty() {
        return Ok(true);
    }

    let mut last = String::new();
    for ((suite, what), (count, case)) in &misses {
        if *suite != last {
            println!("\n{suite}:");
            last = suite.clone();
        }
        let s = s(*count);
        println!(
            "  {what:<12} {count:>4} miss{s}   e.g. ({}, {}) -> {}, want {}",
            case.a, case.b, case.got, case.want
        );
    }
    Ok(false)
}

fn s(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}
