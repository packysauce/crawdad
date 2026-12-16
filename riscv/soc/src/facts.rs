//! What the repository knows about itself: what is on disk.
//!
//! This is the only part of the generator that reads the outside world, and it reads the file
//! tree — not the history. The roadmap is GitHub issues; nothing here asks git or jj anything.

use std::path::{Path, PathBuf};

pub struct Facts {
    root: PathBuf,
}

impl Facts {
    pub fn collect(root: &Path) -> Facts {
        Facts {
            root: root.to_path_buf(),
        }
    }

    pub fn empty() -> Facts {
        Facts {
            root: PathBuf::new(),
        }
    }

    /// Does the repository contain this path?
    pub fn has(&self, rel: &str) -> bool {
        self.root.join(rel).exists()
    }

    /// Size of a file, or 0 if it is not there.
    pub fn size(&self, rel: &str) -> u64 {
        std::fs::metadata(self.root.join(rel))
            .map(|m| m.len())
            .unwrap_or(0)
    }

    /// Files and lines with any of these extensions under `rel`.
    pub fn count(&self, rel: &str, exts: &[&str]) -> Count {
        let mut count = Count::default();
        count_ext(&self.root.join(rel), exts, &mut count);
        count
    }

    /// The file's contents, or `None` if it is not there.
    pub fn text(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.root.join(rel)).ok()
    }

    /// A string value from a JSON manifest. This is not a parser — it finds `"key"` and
    /// returns the next quoted string — which is all the APF core files need.
    pub fn json_str(&self, rel: &str, key: &str) -> Option<String> {
        let text = self.text(rel)?;
        let after = after_key(&text, key)?;
        let open = after.find('"')?;
        let rest = &after[open + 1..];
        let close = rest.find('"')?;
        Some(rest[..close].to_string())
    }

    /// A `true`/`false` value from the same kind of manifest.
    pub fn json_bool(&self, rel: &str, key: &str) -> Option<bool> {
        let text = self.text(rel)?;
        let after = after_key(&text, key)?.trim_start();
        if after.starts_with("true") {
            Some(true)
        } else if after.starts_with("false") {
            Some(false)
        } else {
            None
        }
    }
}

impl Facts {
    /// The PLL a carrier instantiates: the reference it is fed, and the outputs it drives.
    ///
    /// Both halves are the wizard's, not this repository's: the frequencies and phase shifts are
    /// the `altera_pll` parameters in `pll`, and the net names are the wiring in `top`. A clock the
    /// machine table declares differently from this is the table disagreeing with the part that
    /// makes the edge — which is the one check a fractional PLL's output rate can have, because no
    /// integer ratio of the reference would derive it.
    pub fn clocks(&self, pll: &str, top: &str) -> Option<Clocks> {
        let params = self.text(pll)?;
        let wiring = self.text(top)?;
        let reference_mhz = pll_param(&params, "reference_clock_frequency")?;
        let count: u32 = pll_param(&params, "number_of_clocks")?.parse().ok()?;
        let mut outputs = Vec::new();
        for i in 0..count {
            // The wiring stops where the carrier stopped using outputs: a PLL has more ports than
            // the design has nets, and the ones past the end drive nothing.
            let Some(net) = paren_net(&wiring, &format!(".outclk_{i}")) else {
                break;
            };
            let mhz = pll_param(&params, &format!("output_clock_frequency{i}"))?;
            let shift = pll_param(&params, &format!("phase_shift{i}")).unwrap_or_default();
            outputs.push(ClockOut {
                port: format!("outclk_{i}"),
                net,
                mhz: mhz.clone(),
                degrees: degrees(&shift, &mhz),
            });
        }
        Some(Clocks {
            reference: paren_net(&wiring, ".refclk")?,
            reference_mhz,
            outputs,
        })
    }
}

pub struct Clocks {
    /// The net wired to the PLL's `.refclk` port in the carrier's top.
    pub reference: String,
    /// `74.25 MHz`, as the wizard wrote it.
    pub reference_mhz: String,
    pub outputs: Vec<ClockOut>,
}

pub struct ClockOut {
    /// `outclk_0`: the PLL's own port name.
    pub port: String,
    /// The net the top wires that port to.
    pub net: String,
    /// `12.287999 MHz`, as the wizard wrote it.
    pub mhz: String,
    /// Phase shift, in degrees.
    pub degrees: u32,
}

/// `reference_clock_frequency` -> `74.25 MHz`, `number_of_clocks` -> `5`: the wizard writes
/// Verilog parameters (`.name("value")`, or a bare number), not the XML-attribute form an earlier
/// flow used.
fn pll_param(text: &str, key: &str) -> Option<String> {
    let at = text.find(&format!(".{key}("))?;
    let rest = &text[at + key.len() + 2..];
    let close = rest.find(')')?;
    let value = rest[..close].trim().trim_matches('"').trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// A phase shift in picoseconds at the output's rate, as degrees of that output's period.
fn degrees(shift: &str, mhz: &str) -> u32 {
    let Some(ps) = shift.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()) else {
        return 0;
    };
    let Some(hz) = mhz
        .split_whitespace()
        .next()
        .and_then(|v| v.parse::<f64>().ok())
        .map(|mhz| mhz * 1e6)
    else {
        return 0;
    };
    ((ps * 1e-12 * hz * 360.0).round() as u32) % 360
}

/// The net inside the parentheses after `port`, e.g. `.refclk ( clk_74a ),`.
fn paren_net(text: &str, port: &str) -> Option<String> {
    let at = text.find(&format!("{port} "))?;
    let rest = &text[at..];
    let open = rest.find('(')? + 1;
    let rest = &rest[open..];
    let close = rest.find(')')?;
    let net = rest[..close].trim();
    (!net.is_empty()).then(|| net.to_string())
}

/// The text after `"key":` in a manifest.
fn after_key<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let quoted = format!("\"{key}\"");
    let at = text.find(&quoted)?;
    let rest = &text[at + quoted.len()..];
    let colon = rest.find(':')?;
    Some(&rest[colon + 1..])
}

#[derive(Default)]
pub struct Count {
    pub files: usize,
    pub lines: usize,
}

/// The same walk, for one subtree and a set of extensions.
fn count_ext(dir: &Path, exts: &[&str], count: &mut Count) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !SKIP.contains(&name.as_str()) {
                count_ext(&path, exts, count);
            }
        } else if path
            .extension()
            .is_some_and(|e| exts.iter().any(|want| e == *want))
        {
            count.files += 1;
            count.lines += std::fs::read_to_string(&path)
                .map(|t| t.lines().count())
                .unwrap_or(0);
        }
    }
}

/// Generated output, vendored code, and the board's template are not ours to count.
const SKIP: &[&str] = &[
    "build",
    ".jj",
    ".git",
    "target",
    "vendor",
    "crawdad",
    "pkg",
    "node_modules",
    ".surfer",
    "output_files",
    "db",
    "incremental_db",
    "dist",
];
