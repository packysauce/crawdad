//! Regenerate the machine's views, or check that the stable ones are current.
//!
//! ```text
//! cargo run --manifest-path riscv/soc/Cargo.toml            # write the views
//! cargo run --manifest-path riscv/soc/Cargo.toml -- --check # fail if a stable view is stale
//! ```

mod html;
mod image;
mod views;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use soc::{Crawdad, Invalid, Irq, Layout, Region};

use soc::facts::Facts;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let check = args.iter().any(|a| a == "--check");
    // `--json` prints the report for a renderer that is not Rust: a webview reads stdout.
    let json = args.iter().any(|a| a == "--json");
    // `--report` writes only the page that reads the world (the jj log, the tree).
    let report_only = args.iter().any(|a| a == "--report");

    if let Err(invalid) = soc::check(Crawdad::REGIONS, Crawdad::IRQS, Crawdad::CLOCKS) {
        eprintln!(
            "machine: {}",
            describe(invalid, Crawdad::REGIONS, Crawdad::IRQS)
        );
        return ExitCode::FAILURE;
    }

    let root = repo_root();
    let views = views::all::<Crawdad>();

    if json {
        let facts = Facts::collect(&root);
        print!("{}", views::json::render::<Crawdad>(&facts));
        return ExitCode::SUCCESS;
    }

    // The progress page reads the jj log, so it is regenerated but never compared.
    let facts = if check && views.iter().all(|v| v.stable) {
        Facts::empty()
    } else {
        Facts::collect(&root)
    };

    let mut stale = Vec::new();

    for view in &views {
        if report_only && view.stable {
            continue;
        }
        let rendered = (view.render)(&facts);
        let path = root.join(view.path);

        if check {
            if view.stable
                && std::fs::read_to_string(&path).ok().as_deref() != Some(rendered.as_str())
            {
                stale.push(view.path);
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
        println!("ok: {}", view.path);
    }

    if !check {
        return ExitCode::SUCCESS;
    }

    if stale.is_empty() {
        let stable = views.iter().filter(|v| v.stable).count();
        println!("machine: {stable} stable views up to date");
        return ExitCode::SUCCESS;
    }
    for path in &stale {
        eprintln!("stale: {path}");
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
