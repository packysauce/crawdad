//! `soc targets` — each machine's rustc target, checked against the ISA the machine declares.
//!
//! The compiler has its own opinion about a target: `rustc --print cfg --target T` names the
//! extensions T assumes and the atomics it promises. Nothing was comparing that opinion with the
//! machine's, and the gap cost a near-miss — `docs/generated/CPU.md` said M, `riscv/src/core.spade` traps M,
//! and the kernel was one line from being moved to `riscv32im`, which emits `mul` writing a
//! destination register the silicon never fills.
//!
//! So the target is declared once, on [`Machine`], and this job asserts three things for every
//! machine that declares one: the target is installed, everything rustc says the target has is
//! something the machine says it implements, and the target aborts on panic — a kernel has no
//! unwinder to land in.

use std::path::Path;
use std::process::{Command, ExitCode};

use soc::machine::{Ext, Isa};
use soc::{Built, Hifive, Machine, Mos};

/// rustc's name for an extension, and the extension this table calls it.
///
/// The last three are the 2019 split: `a` became `zaamo` + `zalrsc` and `c` became `zca` at the
/// base, and rustc names the parts as well as the whole. A core that declares `A` implements both
/// halves, which is why they map back to it rather than getting variants of their own.
const FEATURES: &[(&str, Ext)] = &[
    ("m", Ext::M),
    ("a", Ext::A),
    ("zaamo", Ext::A),
    ("zalrsc", Ext::A),
    ("f", Ext::F),
    ("d", Ext::D),
    ("c", Ext::C),
    ("zca", Ext::C),
    ("v", Ext::V),
    ("zicsr", Ext::Zicsr),
    ("zifencei", Ext::Zifencei),
];

/// What `rustc --print cfg` said about one target, sorted into the things this reads.
#[derive(Default)]
struct Cfg {
    arch: Option<String>,
    features: Vec<String>,
    atomics: Vec<String>,
    panic: Option<String>,
}

fn parse_cfg(text: &str) -> Cfg {
    let mut cfg = Cfg::default();
    for line in text.lines() {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        let value = value.trim_matches('"');
        match key {
            "target_arch" => cfg.arch = Some(value.to_string()),
            "target_feature" => cfg.features.push(value.to_string()),
            "target_has_atomic" => cfg.atomics.push(value.to_string()),
            "panic" => cfg.panic = Some(value.to_string()),
            _ => {}
        }
    }
    cfg
}

/// The verdict on one target: whether each thing the compiler claims holds, and what did not.
#[derive(Default)]
struct Verdict {
    /// The target's extension set is a subset of the machine's.
    features: bool,
    /// The target's atomic widths are ones the machine's A extension gives it.
    atomics: bool,
    problems: Vec<String>,
}

/// Every way a target's cfg claims more than the machine declares.
fn check(isa: Isa, cfg: &Cfg) -> Verdict {
    let mut verdict = Verdict {
        features: true,
        atomics: true,
        problems: Vec::new(),
    };
    // The width is a fact the compiler states too, and a 64-bit target for a 32-bit core is the
    // same class of mistake as claiming `m`.
    match cfg.arch.as_deref() {
        Some(arch) if arch == format!("riscv{}", isa.width()) => {}
        Some(arch) => verdict.problems.push(format!(
            "is `{arch}`, but the machine declares rv{}",
            isa.width()
        )),
        None => verdict.problems.push("states no target_arch".to_string()),
    }
    for feature in &cfg.features {
        match FEATURES.iter().find(|(name, _)| name == feature) {
            Some((_, ext)) if isa.has(*ext) => {}
            Some((name, ext)) => {
                verdict.features = false;
                verdict.problems.push(format!(
                    "claims `{name}`; the machine does not implement `{}`",
                    ext.as_str()
                ));
            }
            // A feature this table cannot name is a feature the machine has not declared, and
            // failing is the honest answer: the day rustc adds one, someone must say whether the
            // silicon has it.
            None => {
                verdict.features = false;
                verdict.problems.push(format!(
                    "claims `{feature}`, which this table cannot map to an extension"
                ));
            }
        }
    }
    if !cfg.atomics.is_empty() && !isa.has(Ext::A) {
        verdict.atomics = false;
        verdict.problems.push(format!(
            "promises atomics ({}) but the machine declares no A",
            cfg.atomics.join("/")
        ));
    }
    match cfg.panic.as_deref() {
        Some("abort") => {}
        Some(other) => verdict
            .problems
            .push(format!("panic strategy is `{other}`, not `abort`")),
        None => verdict
            .problems
            .push("states no panic strategy".to_string()),
    }
    verdict
}

/// `soc targets [--list]`. The table always prints; the exit code is the verdict.
pub fn run(root: &Path, args: &[String]) -> ExitCode {
    let rows = [
        ("pocket", Built::ISA, Built::TARGET),
        ("hifive", Hifive::ISA, Hifive::TARGET),
        ("mos", Mos::ISA, Mos::TARGET),
    ];

    // The machine-declared triples, one per line, for a job that needs to know which targets mean
    // something to a machine — CI builds the kernel only for those.
    if args.iter().any(|a| a == "--list") {
        for (_, _, target) in rows {
            if let Some(target) = target {
                println!("{target}");
            }
        }
        return ExitCode::SUCCESS;
    }

    let installed = installed_targets(root);
    let mut bad = false;

    println!(
        "{:<8} {:<30} {:>9}  {:<8} {:<8} {:<9} {}",
        "machine", "target", "installed", "features", "atomics", "panic", "verdict"
    );

    for (name, isa, target) in rows {
        let Some(target) = target else {
            println!(
                "{name:<8} {:<30} {:>9}  {:<8} {:<8} {:<9} {}",
                "—", "—", "—", "—", "—", "no rust target (not a RISC-V core)"
            );
            continue;
        };

        let present = installed.iter().any(|t| t == target);
        let described = cfg_of(root, target);

        let (features, atomics, panic, mut problems) = match (isa, &described) {
            (Some(isa), Ok(cfg)) => {
                let verdict = check(isa, cfg);
                (
                    if verdict.features { "ok" } else { "no" },
                    if verdict.atomics { "ok" } else { "no" },
                    cfg.panic.as_deref().unwrap_or("?"),
                    verdict.problems,
                )
            }
            (Some(_), Err(e)) => ("?", "?", "?", vec![e.clone()]),
            (None, _) => (
                "—",
                "—",
                "—",
                vec!["declares a target but no ISA".to_string()],
            ),
        };
        if !present {
            problems.insert(0, "not installed (`rustup target add`)".to_string());
        }

        let verdict = if problems.is_empty() { "ok" } else { "FAIL" };
        println!(
            "{name:<8} {:<30} {:>9}  {:<8} {:<8} {:<9} {verdict}",
            target,
            if present { "yes" } else { "MISSING" },
            features,
            atomics,
            panic,
        );
        for problem in &problems {
            println!("{:>10}  {problem}", "");
        }
        bad |= !problems.is_empty();
    }

    if bad {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// What `rustup` says is installed for the toolchain `rust-toolchain.toml` selects, which is the
/// one every build here uses because `root` is where the file lives.
fn installed_targets(root: &Path) -> Vec<String> {
    Command::new("rustup")
        .args(["target", "list", "--installed"])
        .current_dir(root)
        .output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The compiler's view of one target, or why it has none.
fn cfg_of(root: &Path, target: &str) -> Result<Cfg, String> {
    let out = Command::new("rustc")
        .args(["--print", "cfg", "--target", target])
        .current_dir(root)
        .output()
        .map_err(|e| format!("rustc: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "rustc --print cfg --target {target}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(parse_cfg(&String::from_utf8_lossy(&out.stdout)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verbatim from `rustc --print cfg --target riscv32imac-unknown-none-elf`: the target the
    /// kernel was nearly moved to, and the near-miss this check exists for.
    const IMAC: &str = "panic=\"abort\"\ntarget_arch=\"riscv32\"\ntarget_env=\"\"\n\
                        target_feature=\"a\"\ntarget_feature=\"c\"\ntarget_feature=\"m\"\n\
                        target_feature=\"zaamo\"\ntarget_feature=\"zalrsc\"\n\
                        target_feature=\"zca\"\ntarget_has_atomic=\"16\"\ntarget_has_atomic=\"32\"\n\
                        target_has_atomic=\"8\"\ntarget_has_atomic=\"ptr\"\ntarget_os=\"none\"\n";

    #[test]
    fn a_target_that_claims_m_for_a_core_without_one_is_a_failure() {
        let verdict = check(Isa::rv32().zicsr(), &parse_cfg(IMAC));
        assert!(
            !verdict.features,
            "the M claim must be a failed feature check"
        );
        assert!(
            !verdict.atomics,
            "the atomic promise must be a failed check"
        );
        assert!(
            verdict.problems.iter().any(|p| p.contains("`m`")),
            "the M claim must be named: {:?}",
            verdict.problems
        );
        assert!(
            verdict.problems.iter().any(|p| p.contains("atomics")),
            "the atomic promise must be named: {:?}",
            verdict.problems
        );
    }

    #[test]
    fn the_pockets_target_agrees_with_the_pocket() {
        let cfg = parse_cfg("panic=\"abort\"\ntarget_arch=\"riscv32\"\ntarget_os=\"none\"\n");
        let verdict = check(Isa::rv32().zicsr(), &cfg);
        assert!(verdict.features && verdict.atomics);
        assert!(verdict.problems.is_empty(), "{:?}", verdict.problems);
    }

    /// `riscv64gc-unknown-none-elf`, against the ISA the HiFive declares.
    #[test]
    fn a_wide_target_agrees_with_a_wide_core() {
        let cfg = parse_cfg(
            "panic=\"abort\"\ntarget_arch=\"riscv64\"\ntarget_feature=\"a\"\ntarget_feature=\"c\"\n\
             target_feature=\"m\"\ntarget_feature=\"zaamo\"\ntarget_feature=\"zalrsc\"\n\
             target_feature=\"zca\"\ntarget_feature=\"zicsr\"\ntarget_feature=\"zifencei\"\n\
             target_has_atomic=\"16\"\ntarget_has_atomic=\"32\"\ntarget_has_atomic=\"64\"\n\
             target_has_atomic=\"8\"\ntarget_has_atomic=\"ptr\"\n",
        );
        let isa = Isa::rv64()
            .with(Ext::M)
            .with(Ext::A)
            .with(Ext::C)
            .zicsr()
            .zifencei();
        let verdict = check(isa, &cfg);
        assert!(verdict.problems.is_empty(), "{:?}", verdict.problems);
    }

    #[test]
    fn a_target_that_unwinds_is_not_a_kernel_target() {
        let verdict = check(
            Isa::rv32(),
            &parse_cfg("panic=\"unwind\"\ntarget_arch=\"riscv32\"\n"),
        );
        assert_eq!(
            verdict.problems,
            vec!["panic strategy is `unwind`, not `abort`"]
        );
    }

    /// A 64-bit target for a 32-bit core: the width is declared in two places — the shape the
    /// machine is cast at and the ISA beside it — and the compiler is the third opinion.
    #[test]
    fn a_wide_target_is_not_a_narrow_core() {
        let verdict = check(
            Isa::rv32().zicsr(),
            &parse_cfg("panic=\"abort\"\ntarget_arch=\"riscv64\"\n"),
        );
        assert_eq!(
            verdict.problems,
            vec!["is `riscv64`, but the machine declares rv32"]
        );
    }
}
