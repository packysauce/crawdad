//! Every number that decides a fit, on one screen.
//!
//! The parsers were here; finding them was the work. A slack lived in one subcommand, the ALM
//! count in another, the cycles-per-instruction in a test bench's stdout, and the age of the
//! reports in nobody's head — so a number got quoted from memory, and an experiment was read
//! against a netlist two builds old.
//!
//! One rule governs the whole report: **a stale number is worse than no number.** The age of
//! every input is printed next to it, and anything older than the netlist it claims to describe
//! is called out rather than quietly shown.

use std::fmt::Write as _;
use std::path::Path;
use std::time::SystemTime;

use crate::Board;

/// The Pocket's target. Not a wish: it is the clock the rest of the core runs on.
pub const TARGET_MHZ: f64 = 74.25;

fn age(seconds: u64) -> String {
    match seconds {
        0..=90 => format!("{seconds}s"),
        91..=5400 => format!("{}m", seconds / 60),
        5401..=172_800 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

fn since(then: SystemTime) -> u64 {
    SystemTime::now()
        .duration_since(then)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The cycles-per-instruction the random harness last wrote, as `(cpi, cycles, retired, seed)`.
///
/// Read from the harness's own logs rather than re-derived: the number belongs to a simulation,
/// and a `measure` that started one would not be quick.
pub fn cpi(directory: &Path) -> Vec<(f64, u64, u64, String)> {
    let mut out: Vec<(f64, u64, u64, String)> = Vec::new();
    let Ok(entries) = std::fs::read_dir(directory) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("log") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(at) = text.find("cpi ") else { continue };
        let line = text[at..].lines().next().unwrap_or_default();
        let mut words = line.split_whitespace();
        words.next();
        let Some(cpi) = words.next().and_then(|w| w.parse::<f64>().ok()) else {
            continue;
        };
        let tail: Vec<&str> = words.collect();
        let get = |key: &str| -> u64 {
            tail.iter()
                .find_map(|w| w.strip_prefix(key))
                .and_then(|v| v.parse().ok())
                .unwrap_or(0)
        };
        let retired = get("retired=");
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("?")
            .to_string();
        if retired > 0 {
            out.push((cpi, get("cycles="), retired, name));
        }
    }
    // Longest first: a four-instruction run is mostly start-up, and CPI is a property of a run.
    out.sort_by(|a, b| b.2.cmp(&a.2));
    out
}

/// The whole report.
pub fn report(directory: &Path, random: &Path) -> Result<String, String> {
    let mut out = String::from("crawdad — numbers\n\n");

    // --- freshness ---------------------------------------------------------------------
    let netlist = directory
        .parent()
        .map(|p| p.join("generated/spade.sv"))
        .filter(|p| p.exists());
    if let Some(path) = &netlist {
        if let Some(at) = modified(path) {
            let _ = writeln!(out, "  netlist   spade.sv            {}", age(since(at)));
        }
    }

    let mut stale: Vec<&str> = Vec::new();
    for (label, name) in [
        ("fit", "ap_core.fit.rpt"),
        ("timing", "ap_core.sta.rpt"),
        ("paths", "ap_core.paths.rpt"),
    ] {
        let path = directory.join(name);
        match modified(&path) {
            Some(at) => {
                let seconds = since(at);
                let _ = writeln!(out, "  {label:<9} {name:<21}{}", age(seconds));
                if let (Some(net), true) = (netlist.as_ref().and_then(|p| modified(p)), seconds > 0) {
                    if at < net {
                        stale.push(label);
                    }
                }
            }
            None => {
                let _ = writeln!(out, "  {label:<9} {name:<21}missing");
            }
        }
    }
    if !stale.is_empty() {
        let _ = writeln!(
            out,
            "\n  !! {} older than the netlist — these numbers describe a different design",
            stale.join(", ")
        );
    }

    // --- timing ------------------------------------------------------------------------
    out.push_str("\n  timing\n");
    let paths = crate::paths::read(directory);
    let timing = crate::timing::read(directory).ok();
    if let Some(timing) = &timing {
        if let Some(clock) = timing.clocks.iter().find(|c| c.name == "clk_74a") {
            if let Some(fmax) = clock.fmax {
                let gap = TARGET_MHZ - fmax;
                let verdict = if gap <= 0.0 {
                    format!("meets {} MHz", TARGET_MHZ)
                } else {
                    format!("short {gap:.2} MHz of {TARGET_MHZ}")
                };
                let _ = writeln!(out, "    fmax    {fmax:.2} MHz        {verdict}");
            }
        }
    }
    match &paths {
        Ok(paths) if !paths.is_empty() => {
            let worst = &paths[0];
            let _ = writeln!(
                out,
                "    slack   {:.3} ns        arrival {:.3}, required {:.3}",
                worst.slack, worst.arrival, worst.required
            );
            let _ = writeln!(out, "    levels  {}", worst.levels);
            let _ = writeln!(out, "    path    {}", crate::paths::short(&worst.from, 58));
            let _ = writeln!(out, "         -> {}", crate::paths::short(&worst.to, 58));

            // The clock's own IBUF and global network are on every path and are not the design:
            // leaving them in makes the report say the worst element is the clock, twice.
            let data = || {
                worst
                    .elements
                    .iter()
                    .filter(|e| e.kind == "CELL" || e.kind == "IC")
                    .filter(|e| !e.name.contains("clk_74a"))
            };
            if let Some(cell) = data().max_by(|a, b| a.incr.total_cmp(&b.incr))
            {
                let _ = writeln!(
                    out,
                    "    worst   {:.3} ns        {}",
                    cell.incr,
                    crate::paths::short(&cell.name, 46)
                );
            }
            // The fanout column is the diagnosis more often than the delay column is: one net
            // driving sixty-odd comparator inputs pays its cost on a single hop.
            if let Some(hot) = data().max_by_key(|e| e.fanout) {
                if hot.fanout > 16 {
                    let _ = writeln!(
                        out,
                        "    fanout  {:>3} loads        {}",
                        hot.fanout,
                        crate::paths::short(&hot.name, 46)
                    );
                }
            }
            let _ = writeln!(out, "    failed  {} of {} reported paths", paths.len(), 20);
        }
        Ok(_) => out.push_str("    no paths in the report\n"),
        Err(e) => {
            let _ = writeln!(out, "    paths unavailable — {e}");
        }
    }

    // --- clocks ------------------------------------------------------------------------
    // No file to read and nothing to age: this half of the report is the table's own claim about
    // what the netlist will hold, against the clock model the fitter actually has.
    out.push_str("\n  clocks\n");
    let budget = crate::clocks::budget::<crate::Pocket>();
    let names: Vec<String> = crate::Pocket::CLOCKS
        .iter()
        .map(|c| format!("{} {:.3} MHz", c.name, c.hz() as f64 / 1e6))
        .collect();
    let _ = writeln!(
        out,
        "    domains  {:<24} {}",
        budget.declared,
        names.join(", ")
    );
    let _ = writeln!(
        out,
        "    carried  {:<24} on the bus — the rest of the declared clocks are the carrier's to wire",
        budget.carried
    );
    let over = budget.over();
    let verdict = if over > 0 {
        format!("{over} over the modelled clock buffers — cannot be placed as it stands")
    } else {
        "the table fills them exactly, and the carrier's own clocks are not in this count"
            .to_string()
    };
    let _ = writeln!(
        out,
        "    buffers  {:<24} nextpnr-mistral models {} buffers and {} enables; {verdict}",
        format!("{}/{}", budget.declared, budget.limits.buffers),
        budget.limits.buffers,
        budget.limits.enables
    );

    // --- area --------------------------------------------------------------------------
    out.push_str("\n  area\n");
    match crate::fit::read(directory) {
        Ok(fit) => {
            let _ = writeln!(out, "    device  {}", fit.device);
            for (label, key) in [
                ("ALMs", "Logic utilization"),
                ("regs", "Total registers"),
                ("M10K", "Total RAM Blocks"),
                ("bits", "Total block memory bits"),
                ("PLLs", "Total PLLs"),
            ] {
                if let Some((_, value)) = fit
                    .summary
                    .iter()
                    .find(|(name, _)| name.to_ascii_lowercase().starts_with(&key.to_ascii_lowercase()))
                {
                    let _ = writeln!(out, "    {label:<7} {value}");
                }
            }
        }
        Err(e) => {
            let _ = writeln!(out, "    unavailable — {e}");
        }
    }

    // --- performance -------------------------------------------------------------------
    out.push_str("\n  performance\n");
    let fmax = timing
        .as_ref()
        .and_then(|t| t.clocks.iter().find(|c| c.name == "clk_74a"))
        .and_then(|c| c.fmax);
    let runs = cpi(random);
    match runs.first() {
        Some((cpi, cycles, retired, name)) => {
            let (lo, hi) = runs.iter().fold((f64::MAX, f64::MIN), |(lo, hi), (c, _, _, _)| {
                (lo.min(*c), hi.max(*c))
            });
            let _ = writeln!(
                out,
                "    CPI     {cpi:.2}             {retired} instructions, {cycles} cycles (run {name})"
            );
            let _ = writeln!(
                out,
                "            {lo:.2}..{hi:.2}        across {} runs — CPI belongs to a program, not a core",
                runs.len()
            );
            if let Some(fmax) = fmax {
                let _ = writeln!(
                    out,
                    "    MIPS    {:.1}             fmax / CPI, and a clock that meets timing would be {:.1}",
                    fmax / cpi,
                    TARGET_MHZ / cpi
                );
            }
        }
        None => {
            let _ = writeln!(
                out,
                "    CPI     not measured      `make verify` writes it; {} has no logs",
                random.display()
            );
        }
    }
    Ok(out)
}
