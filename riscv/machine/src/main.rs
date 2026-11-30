//! Regenerate the machine's views, or check that they are current.
//!
//! ```text
//! cargo run --manifest-path riscv/machine/Cargo.toml            # write the three files
//! cargo run --manifest-path riscv/machine/Cargo.toml -- --check # fail if any is stale
//! ```

mod views;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use machine::{Invalid, Irq, Machine, Pocket, Region};

fn main() -> ExitCode {
    let check = std::env::args().skip(1).any(|a| a == "--check");

    if let Err(invalid) = machine::check(Pocket::REGIONS, Pocket::IRQS) {
        eprintln!(
            "machine: {}",
            describe(invalid, Pocket::REGIONS, Pocket::IRQS)
        );
        return ExitCode::FAILURE;
    }

    let root = repo_root();
    let mut stale = Vec::new();

    for view in views::all::<Pocket>() {
        let rendered = (view.render)();
        let path = root.join(view.path);

        if check {
            if std::fs::read_to_string(&path).ok().as_deref() != Some(rendered.as_str()) {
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
        println!("machine: {} views up to date", views::all::<Pocket>().len());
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
