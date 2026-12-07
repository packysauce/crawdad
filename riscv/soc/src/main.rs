//! Regenerate the machine's views, or check that the stable ones are current.
//!
//! ```text
//! cargo run --manifest-path riscv/soc/Cargo.toml            # write the views
//! cargo run --manifest-path riscv/soc/Cargo.toml -- --check # fail if a stable view is stale
//! cargo run --manifest-path riscv/soc/Cargo.toml -- trace <file>  # read a bench trace
//! ```

mod emit;
mod html;
mod image;
mod plans;
mod text;
mod trace;
mod views;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use soc::{Crawdad, Hifive, Invalid, Irq, Layout, Region};

use soc::facts::Facts;

/// `sanitize`, `hoist` and `ppm2png`, each taking an input and an output path.
fn run_tool(tool: &str, paths: &[&Path]) -> Option<ExitCode> {
    // `field` reads one JSON string out of a file, for the packaging script.
    if tool == "field" {
        return Some(match paths {
            [src, key] => match text::field(src, &key.to_string_lossy()) {
                Ok(value) => {
                    println!("{value}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("field: {e}");
                    ExitCode::FAILURE
                }
            },
            _ => {
                eprintln!("usage: soc field <file> <key>");
                ExitCode::FAILURE
            }
        });
    }

    // `pads` rewrites in place and takes any number of files.
    if tool == "pads" {
        return Some(match text::pads_as_outputs(paths) {
            Ok(n) => {
                eprintln!("rewrote {n} inout regs as outputs");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("pads: {e}");
                ExitCode::FAILURE
            }
        });
    }

    let (src, dst) = match paths {
        [src, dst] => (*src, *dst),
        _ => {
            if matches!(tool, "sanitize" | "hoist" | "ppm2png") {
                eprintln!("usage: soc {tool} <input> <output>");
                return Some(ExitCode::FAILURE);
            }
            return None;
        }
    };
    let result = match tool {
        "sanitize" => text::sanitize(src, dst).map(|n| {
            eprintln!("sanitised {n} escaped identifiers -> {}", dst.display());
        }),
        "hoist" => text::hoist(src, dst).map(|()| {
            eprintln!("hoisted {} -> {}", src.display(), dst.display());
        }),
        "ppm2png" => text::ppm2png(src, dst).map(|(w, h)| {
            eprintln!("{w}x{h} -> {}", dst.display());
        }),
        _ => return None,
    };
    Some(match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{tool}: {e}");
            ExitCode::FAILURE
        }
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // The three text tools the platform scripts call, so the repository needs one language.
    if let Some(tool) = args.first().map(String::as_str) {
        let paths: Vec<&Path> = args[1..].iter().map(Path::new).collect();
        if let Some(done) = run_tool(tool, &paths) {
            return done;
        }
    }

    // The plan stack, mirrored to issues. `--check` reports drift and changes nothing.
    if args.first().map(String::as_str) == Some("plans") {
        let check = args.iter().any(|a| a == "--check");
        let dry = args.iter().any(|a| a == "--dry-run");
        return match plans::mirror(check, dry) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("plans: {e}");
                ExitCode::FAILURE
            }
        };
    }

    // A bench trace is a file the benches write; this is the only thing that reads it.
    if args.first().map(String::as_str) == Some("trace") {
        let Some(path) = args.get(1) else {
            eprintln!("usage: soc trace <file>");
            return ExitCode::FAILURE;
        };
        return match trace::summarise(path) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(e) => {
                eprintln!("trace: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let check = args.iter().any(|a| a == "--check");
    // `--json` prints the report for a renderer that is not Rust: a webview reads stdout.
    let json = args.iter().any(|a| a == "--json");
    // `--report` writes only the page that reads the world (the jj log, the tree).
    let report_only = args.iter().any(|a| a == "--report");

    let which = match machine_arg(&args) {
        Ok(which) => which,
        Err(e) => {
            eprintln!("machine: {e}");
            return ExitCode::FAILURE;
        }
    };

    let root = repo_root();
    match which {
        Which::Crawdad => run::<Crawdad>(&root, check, json, report_only),
        Which::Hifive => run::<Hifive>(&root, check, json, report_only),
    }
}

/// `--machine <name>` or `--machine=<name>`; the machine this repository builds when absent.
fn machine_arg(args: &[String]) -> Result<Which, String> {
    let mut name = None;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if let Some(value) = arg.strip_prefix("--machine=") {
            name = Some(value.to_string());
        } else if arg == "--machine" {
            i += 1;
            match args.get(i) {
                Some(value) => name = Some(value.clone()),
                None => return Err("--machine needs a name".to_string()),
            }
        }
        i += 1;
    }
    match name {
        None => Ok(Which::Crawdad),
        Some(name) => Which::from_name(&name).ok_or_else(|| {
            format!(
                "unknown machine `{name}` (known: {})",
                Which::names().join(", ")
            )
        }),
    }
}

#[derive(Clone, Copy)]
enum Which {
    Crawdad,
    Hifive,
}

impl Which {
    fn from_name(name: &str) -> Option<Which> {
        if name == Crawdad::NAME {
            Some(Which::Crawdad)
        } else if name == Hifive::NAME {
            Some(Which::Hifive)
        } else {
            None
        }
    }

    fn names() -> [&'static str; 2] {
        [Crawdad::NAME, Hifive::NAME]
    }
}

/// Render or check one machine's views.
fn run<M: Layout>(root: &Path, check: bool, json: bool, report_only: bool) -> ExitCode {
    if let Err(invalid) = soc::check(M::REGIONS, M::IRQS, M::CLOCKS, M::BUILDABLE) {
        eprintln!("machine: {}", describe(invalid, M::REGIONS, M::IRQS));
        return ExitCode::FAILURE;
    }

    // The built machine owns the canonical paths. A sketch machine renders into a scratch
    // tree, so describing another platform cannot overwrite the views the repository uses.
    let out_root = if M::NAME == Crawdad::NAME {
        root.to_path_buf()
    } else {
        root.join("riscv/build/machines").join(M::NAME)
    };

    let views = views::all::<M>();

    if json {
        let facts = Facts::collect(root);
        print!("{}", views::json::render::<M>(&facts));
        return ExitCode::SUCCESS;
    }

    // The progress page reads the jj log, so it is regenerated but never compared.
    let facts = if check && views.iter().all(|v| v.stable) {
        Facts::empty()
    } else {
        Facts::collect(root)
    };

    let mut stale = Vec::new();

    for view in &views {
        if report_only && view.stable {
            continue;
        }
        let rendered = (view.render)(&facts);
        let path = out_root.join(view.path);

        if check {
            if view.stable
                && std::fs::read_to_string(&path).ok().as_deref() != Some(rendered.as_str())
            {
                stale.push(path);
            }
            continue;
        }

        if let Some(dir) = path.parent() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                eprintln!("machine: cannot create {}: {e}", dir.display());
                return ExitCode::FAILURE;
            }
        }
        if let Err(e) = std::fs::write(&path, rendered) {
            eprintln!("machine: cannot write {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
        let shown = path.strip_prefix(root).unwrap_or(&path);
        println!("ok: {}", shown.display());
    }

    if !check {
        return ExitCode::SUCCESS;
    }

    if stale.is_empty() {
        let stable = views.iter().filter(|v| v.stable).count();
        println!("machine: {stable} stable views up to date for {}", M::NAME);
        return ExitCode::SUCCESS;
    }
    for path in &stale {
        eprintln!("stale: {}", path.display());
    }
    eprintln!("run `make machine` to regenerate");
    ExitCode::FAILURE
}

/// The problem spelled out with the names the table uses. Runtime only: the const evaluator
/// cannot format, which is why the library checks the table but cannot explain it.
fn describe(bad: Invalid, regions: &[Region], irqs: &[Irq]) -> String {
    let mut out = String::from(bad.what);
    if let Some(i) = bad.region {
        let r = regions[i];
        out.push_str(&format!(" in region {} at {:#010x}", r.name, r.base));
    }
    if let Some(i) = bad.irq {
        out.push_str(&format!(" in interrupt {}", irqs[i].name));
    }
    out
}

/// `riscv/machine` -> the repository root.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the crate lives two levels below the root")
        .to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_machines_are_named_by_their_layouts() {
        assert!(matches!(
            Which::from_name(Crawdad::NAME),
            Some(Which::Crawdad)
        ));
        assert!(matches!(
            Which::from_name(Hifive::NAME),
            Some(Which::Hifive)
        ));
        assert!(Which::from_name("nonesuch").is_none());
    }

    #[test]
    fn the_machine_flag_accepts_both_spellings_and_defaults_to_crawdad() {
        assert!(matches!(machine_arg(&[]), Ok(Which::Crawdad)));
        let split = ["--machine".to_string(), Hifive::NAME.to_string()];
        assert!(matches!(machine_arg(&split), Ok(Which::Hifive)));
        let joined = [format!("--machine={}", Hifive::NAME)];
        assert!(matches!(machine_arg(&joined), Ok(Which::Hifive)));
        assert!(machine_arg(&["--machine".to_string()]).is_err());
    }

    #[test]
    fn the_sketch_machine_is_valid_without_devices() {
        assert!(!Hifive::BUILDABLE);
        assert!(soc::check(
            Hifive::REGIONS,
            Hifive::IRQS,
            Hifive::CLOCKS,
            Hifive::BUILDABLE
        )
        .is_ok());
        assert!(Crawdad::BUILDABLE);
    }
}
