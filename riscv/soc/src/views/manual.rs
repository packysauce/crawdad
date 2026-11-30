//! Hand-written prose with generated code.
//!
//! A manual that quotes code goes stale: `docs/CPU.md` described `f3(Op::Beq, "beq", 0)` two
//! commits after that form was deleted. The fix is the one this project keeps reaching for —
//! the excerpt is not a copy, it is a view.
//!
//! So the prose lives in `docs/CPU.tmpl.md` and any code it shows is an include:
//!
//! ```text
//! {{include riscv/isa/src/lib.rs#branch-class}}
//! ```
//!
//! The generator splices the marked region out of the real source. A region that has been
//! renamed or removed is a build failure, not a quiet lie.

use std::path::{Path, PathBuf};


/// Where the prose lives, relative to the repository root.
const TEMPLATE: &str = "docs/CPU.tmpl.md";

pub fn render() -> String {
    let root = repo_root();
    let template = std::fs::read_to_string(root.join(TEMPLATE))
        .unwrap_or_else(|e| panic!("{TEMPLATE}: {e}"));

    let mut out = String::with_capacity(template.len() + 2048);
    for line in template.lines() {
        match directive(line) {
            Some((path, region)) => match region_of(&root.join(path), region) {
                Some(body) => out.push_str(&body),
                None => panic!("{path}: no `region: {region}` marker"),
            },
            None => out.push_str(line),
        }
        out.push('\n');
    }
    out
}

/// `{{include path#region}}`, with the region optional.
fn directive(line: &str) -> Option<(&str, &str)> {
    let inner = line.trim().strip_prefix("{{include ")?.strip_suffix("}}")?;
    let (path, region) = inner.split_once('#').unwrap_or((inner, ""));
    Some((path.trim(), region.trim()))
}

/// The lines between `// region: <name>` and `// endregion: <name>`, markers excluded.
fn region_of(file: &Path, name: &str) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    let open = format!("region: {name}");
    let close = format!("endregion: {name}");
    let mut body = String::new();
    let mut inside = false;
    for line in text.lines() {
        let trimmed = line.trim_start_matches(['/', ' ', '#']);
        if !inside && trimmed.starts_with(&open) {
            inside = true;
            continue;
        }
        if inside && trimmed.starts_with(&close) {
            // Drop the blank line the markers usually sandwich.
            while body.ends_with("\n\n") {
                body.pop();
            }
            return Some(body);
        }
        if inside {
            body.push_str(line);
            body.push('\n');
        }
    }
    None
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the crate lives two levels below the root")
        .to_path_buf()
}

