//! What the repository knows about itself: the jj stack, and how much source there is.
//!
//! This is the only part of the generator that reads the outside world, and it is why the
//! progress page is not covered by `--check`: the jj log changes with every commit.

use std::path::Path;
use std::process::Command;

pub struct Facts {
    pub stack: Vec<Commit>,
    pub sources: Vec<Language>,
}

impl Facts {
    pub fn collect(root: &Path) -> Facts {
        Facts {
            stack: stack(root),
            sources: sources(root),
        }
    }

    pub fn empty() -> Facts {
        Facts {
            stack: Vec::new(),
            sources: Vec::new(),
        }
    }
}

pub struct Commit {
    pub change: String,
    pub title: String,
    pub empty: bool,
    pub when: String,
    pub files: usize,
    pub added: usize,
    pub removed: usize,
}

/// The stack above the main bookmark, newest first.
pub fn stack(root: &Path) -> Vec<Commit> {
    // Five lines per commit: the template language has no record separator.
    const FORMAT: &str = concat!(
        r#"change_id.short() ++ "\n""#,
        r#" ++ description.first_line() ++ "\n""#,
        r#" ++ if(empty, "empty", "work") ++ "\n""#,
        r#" ++ committer.timestamp().format("%Y-%m-%d") ++ "\n""#,
        r#" ++ self.diff().files().len() ++ "\n""#,
    );
    // `trunk()` is the root commit in a repo with no remote, so `main` is the baseline.
    // `main..` is everything above the baseline, including the plan changes stacked above @.
    // `base` is the imported template; a fresh checkout may not have it, so fall back to
    // main and then to a window, rather than reporting an empty roadmap.
    let mut out = String::new();
    for revset in ["base..", "main..", "152720..@"] {
        out = run(root, &["log", "-r", revset, "--no-graph", "-T", FORMAT]);
        if !out.trim().is_empty() {
            break;
        }
    }
    let mut commits: Vec<Commit> = out
        .lines()
        .collect::<Vec<&str>>()
        .chunks(5)
        .filter_map(|f| {
            if f.len() < 5 {
                return None;
            }
            Some(Commit {
                change: f[0].to_string(),
                title: if f[1].is_empty() {
                    "(no description)".into()
                } else {
                    f[1].to_string()
                },
                empty: f[2] == "empty",
                when: f[3].to_string(),
                files: f[4].parse().unwrap_or(0),
                added: 0,
                removed: 0,
            })
        })
        .collect();

    for c in &mut commits {
        let stat = run(root, &["diff", "--stat", "-r", &c.change]);
        if let Some(last) = stat.lines().last() {
            c.added = between(last, "changed, ", " insertion");
            c.removed = between(last, ", ", " deletion");
        }
    }
    commits
}

fn run(root: &Path, args: &[&str]) -> String {
    Command::new("jj")
        .args(args)
        .current_dir(root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// The number in "... 1825 insertions(+)" and friends. 0 if it is not there.
fn between(line: &str, after: &str, until: &str) -> usize {
    let Some(start) = line.find(after) else {
        return 0;
    };
    let rest = &line[start + after.len()..];
    let Some(end) = rest.find(until) else {
        return 0;
    };
    rest[..end].trim().parse().unwrap_or(0)
}

pub struct Language {
    pub name: &'static str,
    pub files: usize,
    pub lines: usize,
    pub note: &'static str,
}

/// Line counts by language, skipping generated output and vendored code.
pub fn sources(root: &Path) -> Vec<Language> {
    let kinds: [(&str, &str, &str); 5] = [
        ("Spade", "spade", "the hardware"),
        ("Rust", "rs", "the table, the generator, the seam"),
        ("Verilog", "v", "shims and testbenches"),
        ("Tcl+Python", "py", "quartus and scripts"),
        ("Docs", "html", "explainers and generated pages"),
    ];
    let mut out = Vec::new();
    for (name, ext, note) in kinds {
        let mut files = 0;
        let mut lines = 0;
        walk(root, root, ext, &mut files, &mut lines);
        out.push(Language {
            name,
            files,
            lines,
            note,
        });
    }
    out
}

fn walk(root: &Path, dir: &Path, ext: &str, files: &mut usize, lines: &mut usize) {
    let skip = [
        "build",
        ".jj",
        ".git",
        "target",
        "vendor",
        "pocket",
        "pkg",
        "node_modules",
        ".surfer",
        "output_files",
        "db",
        "incremental_db",
        "dist",
    ];
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !skip.contains(&name.as_str()) {
                walk(root, &path, ext, files, lines);
            }
        } else if path.extension().is_some_and(|e| e == ext) {
            // generated pages are listed but never counted
            if name == "11-progress.html" || name.starts_with("09-") {
                continue;
            }
            *files += 1;
            *lines += std::fs::read_to_string(&path)
                .map(|t| t.lines().count())
                .unwrap_or(0);
        }
    }
    let _ = root;
}
