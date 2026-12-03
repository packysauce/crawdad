//! Hand-written prose with generated code.
//!
//! A manual that quotes code goes stale: `docs/generated/CPU.md` described `f3(Op::Beq, "beq", 0)` two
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
//!
//! `{{isa}}` is the one fact that is not a code excerpt: the implemented ISA is `Machine::ISA`,
//! so the manual states it from the declaration rather than retyping it — the retyped version
//! said M for a core that traps it.
//!
//! `{{roadmap}}` is the same idea applied to what is *absent*: the instruction database defines
//! 1397 rows and this machine executes some of them, so the difference is computed at build time
//! and printed here. A roadmap maintained by hand is a roadmap that lies after the next slice.

use std::path::{Path, PathBuf};

use soc::Machine;

/// Where the prose lives, relative to the repository root.
const TEMPLATE: &str = "docs/CPU.tmpl.md";

pub fn render<M: Machine>() -> String {
    let root = repo_root();
    let template =
        std::fs::read_to_string(root.join(TEMPLATE)).unwrap_or_else(|e| panic!("{TEMPLATE}: {e}"));

    let mut out = String::with_capacity(template.len() + 2048);
    for line in template.lines() {
        if let Some((path, region)) = directive(line) {
            match region_of(&root.join(path), region) {
                Some(body) => out.push_str(&body),
                None => panic!("{path}: no `region: {region}` marker"),
            }
        } else if line.contains("{{isa}}") {
            out.push_str(&line.replace("{{isa}}", &claim::<M>()));
        } else if line.contains("{{roadmap}}") {
            out.push_str(&line.replace("{{roadmap}}", &roadmap()));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// The gap between the database and this machine, as a table plus the hints that close part of it.
fn roadmap() -> String {
    let mut out = String::from("| extension | defined | executed | missing |\n|---|--:|--:|--:|\n");
    for (name, defined, done) in isa::EXTENSIONS {
        let missing = defined - done;
        if missing == 0 {
            continue;
        }
        out.push_str(&format!("| `{name}` | {defined} | {done} | {missing} |\n"));
    }
    out.push_str(&format!(
        "\n{} of {} instructions in {} extensions, and `soc roadmap --all` names every gap.\n",
        isa::IMPLEMENTED,
        isa::DEFINED,
        isa::EXTENSIONS.len()
    ));
    out.push_str(&format!(
        "\nAll {} mnemonics the database spells assemble — that is [`assemble`]'s table, and the \
         compiled-in answer to `all assembly compiles`. {} of them execute; the rest decode to a \
         trap that names them.\n",
        isa::ASSEMBLABLE.len(),
        isa::IMPLEMENTED
    ));
    out.push_str("\nSome rows are executed under another name, which is why they are not in the table:\n\n");
    for (name, why) in isa::HINTS {
        out.push_str(&format!("- `{name}` — {why}\n"));
    }
    out
}

/// The implemented ISA, in the words the manual uses.
fn claim<M: Machine>() -> String {
    match M::ISA {
        Some(isa) => isa.claim(),
        None => "not a RISC-V core".to_string(),
    }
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
