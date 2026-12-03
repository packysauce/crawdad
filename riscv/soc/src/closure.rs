//! Two fits, side by side: what a change to the RTL bought.
//!
//! `map fit`, `map memory`, `map timing` and `map path` each look at one run. A change to the
//! machine is only worth making if you can see the difference, and the difference is never in one
//! number: registers go up, slack goes up, the path gets shorter and the bottleneck moves.
//!
//! So this reads a directory of reports kept from before a change and the one just written, and
//! prints the pairs that matter.

use std::fmt::Write as _;
use std::path::Path;

use crate::fit;
use crate::paths;
use crate::timing;

/// The map: before and after, resource by resource.
pub fn compare(before: &Path, now: &Path) -> Result<String, String> {
    let was = fit::read(before)?;
    let is = fit::read(now)?;
    let was_timing = timing::read(before).ok();
    let is_timing = timing::read(now).ok();
    let was_paths = paths::read(before).ok();
    let is_paths = paths::read(now).ok();

    let mut out = String::from("compare\n");
    let _ = writeln!(
        out,
        "\n  {:<32} {:>10} {:>10} {:>10}",
        "resource", "before", "now", "change"
    );
    for wanted in [
        "Logic utilization (in ALMs)",
        "Total registers",
        "Total RAM Blocks",
        "Total block memory bits",
        "Total PLLs",
    ] {
        let a = was
            .summary
            .iter()
            .find(|(name, _)| name == wanted)
            .and_then(|(_, value)| lead(value));
        let b = is
            .summary
            .iter()
            .find(|(name, _)| name == wanted)
            .and_then(|(_, value)| lead(value));
        let _ = writeln!(
            out,
            "  {:<32} {:>10} {:>10} {:>10}",
            short_name(wanted),
            a.map(count).unwrap_or_else(|| "-".into()),
            b.map(count).unwrap_or_else(|| "-".into()),
            match (a, b) {
                (Some(a), Some(b)) => delta(b - a),
                _ => "-".to_string(),
            }
        );
    }

    if let (Some(was_timing), Some(is_timing)) = (&was_timing, &is_timing) {
        let _ = writeln!(
            out,
            "\n  {:<40} {:>10} {:>10} {:>10}",
            "clock slack (ns)", "before", "now", "change"
        );
        for before in &was_timing.clocks {
            if !before.constrained {
                continue;
            }
            let Some(after) = is_timing
                .clocks
                .iter()
                .find(|clock| clock.name == before.name)
            else {
                continue;
            };
            let (Some(a), Some(b)) = (before.setup, after.setup) else {
                continue;
            };
            let _ = writeln!(
                out,
                "  {:<40} {:>10.3} {:>10.3} {:>10}",
                truncate(&before.name, 40),
                a,
                b,
                delta(b - a)
            );
        }
    }

    if let (Some(was_paths), Some(is_paths)) = (&was_paths, &is_paths) {
        if let (Some(before), Some(after)) = (was_paths.first(), is_paths.first()) {
            let _ = writeln!(
                out,
                "\n  {:<24} {:>12} {:>12} {:>12}",
                "the worst path", "before", "now", "change"
            );
            for (label, a, b) in [
                ("logic levels", before.levels as f64, after.levels as f64),
                ("arrival ns", before.arrival, after.arrival),
                ("  of it routing", before.leg("Data", "IC"), after.leg("Data", "IC")),
                ("  of it logic", before.leg("Data", "Cell"), after.leg("Data", "Cell")),
                ("slack ns", before.slack, after.slack),
            ] {
                let _ = writeln!(
                    out,
                    "  {:<32} {:>10.3} {:>10.3} {:>10}",
                    label,
                    a,
                    b,
                    delta(b - a)
                );
            }
            let _ = writeln!(
                out,
                "\n  from  {} → {}\n  to    {} → {}",
                truncate(&before.from, 60),
                truncate(&after.from, 60),
                truncate(&before.to, 60),
                truncate(&after.to, 60)
            );
        }
    }

    // The one sentence worth reading.
    if let (Some(was_timing), Some(is_timing)) = (&was_timing, &is_timing) {
        let worst = |timing: &timing::Timing| {
            timing
                .clocks
                .iter()
                .filter(|clock| clock.constrained)
                .filter_map(|clock| clock.setup)
                .fold(f64::INFINITY, f64::min)
        };
        let a = worst(was_timing);
        let b = worst(is_timing);
        if a.is_finite() && b.is_finite() {
            let _ = writeln!(
                out,
                "\n  worst setup slack {a:.3} → {b:.3} ns, {} by {:.3} ns{}",
                if b >= a { "gained" } else { "lost" },
                (b - a).abs(),
                if b >= 0.0 { " — it closes" } else { "" }
            );
        }
    }
    Ok(out)
}

/// The first number on a report line: `7,586 / 18,480 ( 41 % )` is about 7,586.
fn lead(text: &str) -> Option<f64> {
    text.split_whitespace()
        .next()?
        .replace(',', "")
        .parse()
        .ok()
}

fn count(value: f64) -> String {
    let value = value.round() as u64;
    if value >= 1000 {
        format!("{},{:03}", value / 1000, value % 1000)
    } else {
        value.to_string()
    }
}

fn delta(value: f64) -> String {
    if value.abs() < 0.0005 {
        return "–".to_string();
    }
    if value.fract().abs() < 0.0005 {
        format!("{:+}", value.round() as i64)
    } else {
        format!("{value:+.3}")
    }
}

fn short_name(name: &str) -> &str {
    match name {
        "Logic utilization (in ALMs)" => "ALMs",
        "Total registers" => "registers",
        "Total RAM Blocks" => "RAM blocks",
        "Total block memory bits" => "memory bits",
        other => other,
    }
}

fn truncate(text: &str, width: usize) -> String {
    let parts: Vec<&str> = text
        .split('|')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let leaf = parts.last().copied().unwrap_or(text);
    let leaf = leaf.split(':').next().unwrap_or(leaf);
    if leaf.chars().count() <= width {
        leaf.to_string()
    } else {
        leaf.chars().take(width - 1).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_read_by_its_first_number() {
        assert_eq!(lead("7,586 / 18,480 ( 41 % )"), Some(7586.0));
        assert_eq!(lead("2,762"), Some(2762.0));
        assert_eq!(lead("nonsense"), None);
    }

    #[test]
    fn a_change_says_which_way_it_went() {
        assert_eq!(delta(3.5), "+3.500");
        assert_eq!(delta(-426.0), "-426");
        assert_eq!(delta(0.0), "–");
    }

    #[test]
    fn thousands_keep_their_comma() {
        assert_eq!(count(7586.0), "7,586");
        assert_eq!(count(29.0), "29");
    }
}
