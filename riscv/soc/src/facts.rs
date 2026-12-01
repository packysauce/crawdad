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

/// One placement site on the FPGA and what landed there, by family.
pub struct Site {
    pub x: u32,
    pub y: u32,
    pub cells: u32,
    /// Cells out of the Spade source (Quartus names them `sp_*`).
    pub spade: u32,
    pub audio: u32,
    /// The PLL and RAM blocks.
    pub pll: u32,
    pub ram: u32,
}

impl Site {
    fn empty(x: u32, y: u32) -> Site {
        Site {
            x,
            y,
            cells: 0,
            spade: 0,
            audio: 0,
            pll: 0,
            ram: 0,
        }
    }
}

impl Facts {
    /// Placement sites from a Quartus export (`type,name,loc`). Pins are skipped: only
    /// logic, PLLs and RAM blocks have a site on the fabric.
    pub fn sites(&self, rel: &str) -> Vec<Site> {
        let Some(text) = self.text(rel) else {
            return Vec::new();
        };
        let mut sites: std::collections::BTreeMap<(u32, u32), Site> = Default::default();
        for line in text.lines().skip(1) {
            let mut parts = line.splitn(3, ',');
            let (Some(kind), Some(name), Some(loc)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            if kind == "io" {
                continue;
            }
            let Some((x, y)) = site_xy(loc) else {
                continue;
            };
            let site = sites.entry((x, y)).or_insert_with(|| Site::empty(x, y));
            site.cells += 1;
            if name.starts_with("sp_") {
                site.spade += 1;
            } else if name.starts_with("aud") {
                site.audio += 1;
            } else if name.starts_with("general[") {
                site.pll += 1;
            } else if name.starts_with("ram_block") {
                site.ram += 1;
            }
        }
        sites.into_values().collect()
    }

    /// The PLL's reference clock and the clocks it drives: frequencies and phases come from
    /// the wizard parameters (`pll`), the net names from the instance in `top`.
    pub fn clocks(&self, pll: &str, top: &str) -> Option<Clocks> {
        let params = self.text(pll)?;
        let wiring = self.text(top)?;
        let reference_mhz = xml_value(&params, "gui_reference_clock_frequency")?;
        let mut outputs = Vec::new();
        let mut i = 0;
        while let Some(net) = paren_net(&wiring, &format!(".outclk_{i}")) {
            let mhz = xml_value(&params, &format!("gui_output_clock_frequency{i}"))?;
            let phase: f64 = xml_value(&params, &format!("gui_phase_shift{i}"))
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0);
            let hz: f64 = mhz.parse().unwrap_or(0.0);
            let degrees = (phase * 1e-12 * hz * 1e6 * 360.0).round() as u32 % 360;
            outputs.push(ClockOut { net, mhz, degrees });
            i += 1;
        }
        Some(Clocks {
            reference: paren_net(&wiring, ".refclk")?,
            reference_mhz,
            mult: xml_value(&params, "gui_multiply_factor").unwrap_or_else(|| "1".into()),
            div: xml_value(&params, "gui_divide_factor_n").unwrap_or_else(|| "1".into()),
            outputs,
        })
    }
}

pub struct Clocks {
    pub reference: String,
    pub reference_mhz: String,
    pub mult: String,
    pub div: String,
    pub outputs: Vec<ClockOut>,
}

pub struct ClockOut {
    pub net: String,
    pub mhz: String,
    /// Phase shift, in degrees.
    pub degrees: u32,
}

/// `FF_X37_Y5_N59` and friends -> (37, 5).
fn site_xy(loc: &str) -> Option<(u32, u32)> {
    let x_at = loc.find("_X")? + 2;
    let x = &loc[x_at..];
    let x_end = x.find(|c: char| !c.is_ascii_digit()).unwrap_or(x.len());
    let y_at = loc.find("_Y")? + 2;
    let y = &loc[y_at..];
    let y_end = y.find(|c: char| !c.is_ascii_digit()).unwrap_or(y.len());
    Some((x[..x_end].parse().ok()?, y[..y_end].parse().ok()?))
}

/// The `value` of `<generic name="key" value="...">` in a wizard-generated file.
fn xml_value(text: &str, key: &str) -> Option<String> {
    let at = text.find(&format!("name=\"{key}\""))?;
    let rest = &text[at..];
    let open = rest.find("value=\"")? + 7;
    let rest = &rest[open..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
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
