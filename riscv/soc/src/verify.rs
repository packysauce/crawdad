//! The gate: every check this repository has, behind one command.
//!
//! It was a Makefile recipe, then a shell script. Both had the same weakness — the list of checks
//! was a place you had to *read* to know what the gate covered, and a failure cost a lap to
//! localise. Here the list is data: `soc verify --list` prints it, `soc verify alu` runs part of
//! it, the count is the table's own length rather than a number someone maintained by hand, and
//! every step writes a log that outlives the terminal.
//!
//! The run keeps going by default. One invocation should say everything that is broken; stopping at
//! the first is what makes a gate feel expensive.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::tasks;

/// One thing the gate runs.
pub struct Step {
    /// What `soc verify <tag>` selects. Short, and a substring match so `alu` finds `alu-equiv`.
    pub tag: &'static str,
    /// What the run prints, so a log line names the check rather than an index.
    pub name: &'static str,
    cmd: Cmd,
}

enum Cmd {
    /// A cargo command in its own target directory, so no two crates share a build.
    Cargo {
        target: &'static str,
        args: &'static [&'static str],
    },
    /// A script that is still the best way to say it.
    Script(&'static str),
    /// The same, with the run's knobs as environment: a random sweep is the same script at a
    /// different size, not a different script.
    ScriptEnv(&'static str, &'static [(&'static str, &'static str)]),
    /// This binary again. Cheaper than a second `cargo run`, and it cannot race itself for the
    /// build lock on the directory it was started from.
    Reentry(&'static [&'static str]),
    /// Rust, when the job is not a command line.
    Task(fn(&Path) -> std::io::Result<String>),
}

const ISAT: &str = "riscv/isa/Cargo.toml";
const HAL: &str = "os/hal/Cargo.toml";
const SOCC: &str = "riscv/soc/Cargo.toml";

pub const STEPS: &[Step] = &[
    Step {
        tag: "kernel",
        name: "kernel — the image the bram is loaded with",
        cmd: Cmd::Task(tasks::kernel),
    },
    Step {
        tag: "kernel-trap",
        name: "kernel — trap frame and console serialization in the ISA simulator",
        cmd: Cmd::Cargo {
            target: "riscv/build/soc",
            args: &["run", "--quiet", "--example", "kernel_trap", "--manifest-path", SOCC],
        },
    },
    Step {
        tag: "isa",
        name: "isa — the table, the decoder and the simulator",
        cmd: Cmd::Cargo {
            target: "riscv/build/isa",
            // `trace` is a default feature, so the `cfg_attr` instrumentation is compiled here
            // without being asked for; `--all-targets` covers the example that runs under the
            // recorder, which is where the spans were last seen rotting.
            args: &[
                "test",
                "--quiet",
                "--no-fail-fast",
                "--all-targets",
                "--manifest-path",
                ISAT,
            ],
        },
    },
    Step {
        tag: "hal",
        name: "hal — the seam the kernel compiles against",
        cmd: Cmd::Cargo {
            target: "os/target",
            args: &["test", "--quiet", "--no-fail-fast", "--manifest-path", HAL],
        },
    },
    Step {
        tag: "hal-trace",
        name: "hal — the clock tree, traced",
        cmd: Cmd::Cargo {
            target: "os/target",
            args: &[
                "test",
                "--quiet",
                "--no-fail-fast",
                "--features",
                "clock-trace,trace",
                // The scheduler harness `soc spans` runs is an example, and an example is only
                // built when something names it: `--all-targets` is that name. Without it the
                // harness was compiled only by `make spans`, and it rotted there unnoticed.
                "--all-targets",
                "--manifest-path",
                HAL,
            ],
        },
    },
    Step {
        tag: "soc",
        name: "soc — the machine table, the views and the Spade parse check",
        cmd: Cmd::Cargo {
            target: "riscv/build/soc",
            args: &[
                "test",
                "--quiet",
                "--no-fail-fast",
                // No target selectors, on purpose: the default set includes the doctests, and
                // the refusals live there. `lease::Lease` cannot be cloned and cannot be
                // invented, and `compile_fail` is the only thing that re-proves it — a refusal
                // nobody runs is a comment.
                "--manifest-path",
                SOCC,
            ],
        },
    },
    Step {
        tag: "check",
        name: "soc — no generated view has drifted",
        cmd: Cmd::Reentry(&["--check"]),
    },
    // The kernel links `soc` without std, so this is what catches anything reachable from the
    // kernel that pulled in an allocator or a `String`.
    Step {
        tag: "kernel-target",
        name: "soc — the machine still builds for the kernel target",
        cmd: Cmd::Task(tasks::kernel_target),
    },
    Step {
        tag: "pmp-target",
        name: "hal — the PMP installer links without an allocator",
        cmd: Cmd::Task(tasks::pmp_target),
    },
    Step {
        tag: "video",
        name: "video — cycle-identical to the template",
        cmd: Cmd::Script("riscv/verify/run.sh"),
    },
    Step {
        tag: "sdram",
        name: "sdram — accesses, data and timing",
        cmd: Cmd::Script("riscv/verify/run_sdram.sh"),
    },
    Step {
        tag: "lint",
        name: "lint — latches, drivers and widths in the generated Verilog",
        cmd: Cmd::Script("riscv/verify/lint.sh"),
    },
    Step {
        tag: "decode",
        name: "decode — the generated decoder against the table",
        cmd: Cmd::Script("riscv/verify/run_isa.sh"),
    },
    Step {
        tag: "core",
        name: "core — the Spade core against the simulator, instruction by instruction",
        cmd: Cmd::Script("riscv/verify/run_core.sh"),
    },
    Step {
        tag: "random",
        name: "random — generated programs against the simulator",
        cmd: Cmd::ScriptEnv(
            "riscv/verify/run_random.sh",
            &[("SEEDS", "24"), ("OPS", "32")],
        ),
    },
    Step {
        tag: "arch",
        name: "arch — generated programs against the core's architectural properties",
        cmd: Cmd::ScriptEnv(
            "riscv/verify/run_arch.sh",
            &[("SEEDS", "16"), ("OPS", "32")],
        ),
    },
    Step {
        tag: "alu",
        name: "alu — the printed ALU against the vectors",
        cmd: Cmd::Script("riscv/verify/run_alu.sh"),
    },
    Step {
        tag: "alu-equiv",
        name: "alu — the printed ALU against the netlist it replaced",
        cmd: Cmd::Script("riscv/verify/run_equiv.sh"),
    },
    Step {
        tag: "exec",
        name: "exec — one instruction, against the simulator",
        cmd: Cmd::Script("riscv/verify/run_exec.sh"),
    },
    Step {
        tag: "regfile",
        name: "regfile — the register file unit, x0 and the edge",
        cmd: Cmd::Script("riscv/verify/run_regfile.sh"),
    },
    Step {
        tag: "lanes",
        name: "lanes — the byte lanes against the simulator's memory",
        cmd: Cmd::Script("riscv/verify/run_lanes.sh"),
    },
    Step {
        tag: "csr",
        name: "csr — the CSR file against the isa crate's model",
        cmd: Cmd::Script("riscv/verify/run_csr.sh"),
    },
    Step {
        tag: "rvfi",
        name: "rvfi — the retirement record and its order",
        cmd: Cmd::Script("riscv/verify/run_rvfi.sh"),
    },
    Step {
        tag: "soc-program",
        name: "soc — the machine runs its first program",
        cmd: Cmd::Script("riscv/verify/run_soc.sh"),
    },
    Step {
        tag: "bus",
        name: "bus — decode, dispatch and mux",
        cmd: Cmd::Script("riscv/verify/run_bus.sh"),
    },
    Step {
        tag: "devices",
        name: "devices — console, timer, bram and the pad",
        cmd: Cmd::Script("riscv/verify/run_devices.sh"),
    },
    Step {
        tag: "bus-decode",
        name: "decode — the bus decode at every boundary",
        cmd: Cmd::Script("riscv/verify/run_decode.sh"),
    },
];

/// `soc verify [filter…]`, or `soc bench` for only the hardware benches.
pub fn run(args: &[String], root: &Path) -> ExitCode {
    let list = args.iter().any(|a| a == "--list");
    let fail_fast = args.iter().any(|a| a == "--fail-fast");
    let benches_only = args.iter().any(|a| a == "--benches");
    let filters: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| !a.starts_with("--"))
        .collect();

    if list {
        for step in STEPS {
            println!("  {:<14} {}", step.tag, step.name);
        }
        println!("\n  soc verify <tag>…   runs the steps whose tag or name matches");
        println!("  --fail-fast        stop at the first failure instead of running the rest");
        println!("  --benches          only the hardware benches");
        return ExitCode::SUCCESS;
    }

    let chosen: Vec<(usize, &Step)> = STEPS
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            !benches_only || matches!(s.cmd, Cmd::Script(_) | Cmd::ScriptEnv(..))
        })
        .filter(|(_, s)| {
            filters.is_empty()
                || filters
                    .iter()
                    .any(|f| s.tag.contains(f) || s.name.contains(f))
        })
        .collect();

    if chosen.is_empty() {
        eprintln!("verify: no step matches {filters:?}");
        eprintln!("        soc verify --list");
        return ExitCode::FAILURE;
    }

    let logs = root.join("riscv/build/verify");
    if let Err(e) = reset(&logs) {
        eprintln!("verify: {}: {e}", logs.display());
        return ExitCode::FAILURE;
    }

    let total = chosen.len();
    let mut failed: Vec<(&Step, PathBuf)> = Vec::new();
    let began = std::time::Instant::now();

    // One line per step, as it finishes: the name on the left, the verdict on the right. The
    // verdict is what a person is watching for, so it goes on the same line and it is flushed —
    // a dump that only appears when the whole gate is done is not progress, it is a receipt.
    for (position, (index, step)) in chosen.iter().enumerate() {
        let log = logs.join(format!("{:02}-{}.log", index + 1, step.tag));
        print!("[{:2}/{total}] {:<58} ", position + 1, step.name);
        let _ = std::io::stdout().flush();

        let started = std::time::Instant::now();
        match run_step(step, root, &log) {
            Ok(()) => println!("PASS  {:>5.1}s", started.elapsed().as_secs_f64()),
            Err(said) => {
                println!("FAIL  {:>5.1}s", started.elapsed().as_secs_f64());
                println!("           log: {}", log.display());
                for line in said.lines().take(12) {
                    println!("           {line}");
                }
                failed.push((step, log));
                if fail_fast {
                    println!("\nstopping at the first failure (--fail-fast)");
                    return ExitCode::FAILURE;
                }
            }
        }
        let _ = std::io::stdout().flush();
    }

    let passed = total - failed.len();
    let seconds = began.elapsed().as_secs_f64();
    println!();
    if !failed.is_empty() {
        println!("{total} steps in {seconds:.0}s: {passed} passed, {} failed", failed.len());
        for (step, log) in &failed {
            println!("  FAIL  {:<14} {}  ->  {}", step.tag, step.name, log.display());
        }
        return ExitCode::FAILURE;
    }

    println!("{total} steps in {seconds:.0}s: all passed; logs in {}", logs.display());
    for line in passing_summary(&logs) {
        println!("{line}");
    }
    // The progress report, live: what the machine executes out of what the specification
    // defines. It costs a lookup, and it is the number the gate is slowly moving.
    let assembled = isa::ASSEMBLABLE.len() as u32;
    println!(
        "\nisa: {} of {} instructions executed ({} mnemonics assemble, {} trap by name)",
        isa::IMPLEMENTED,
        isa::DEFINED,
        assembled,
        assembled.saturating_sub(isa::IMPLEMENTED)
    );
    ExitCode::SUCCESS
}

/// One step. `Err` carries what to show: the tail of its log, which is the same text whether the
/// failure came from a test assertion or from a simulator refusing a netlist.
fn run_step(step: &Step, root: &Path, log: &Path) -> Result<(), String> {
    let mut file = std::fs::File::create(log).map_err(|e| e.to_string())?;

    let outcome = match &step.cmd {
        Cmd::Cargo { target, args } => logged(
            Command::new("cargo")
                .args(*args)
                .current_dir(root)
                .env("CARGO_TARGET_DIR", root.join(target))
                .output(),
            &mut file,
        ),
        Cmd::Script(path) => logged(
            Command::new(root.join(path)).current_dir(root).output(),
            &mut file,
        ),
        Cmd::ScriptEnv(path, env) => logged(
            Command::new(root.join(path))
                .current_dir(root)
                .envs(env.iter().copied())
                .output(),
            &mut file,
        ),
        Cmd::Reentry(flags) => logged(
            std::env::current_exe()
                .and_then(|exe| Command::new(exe).args(*flags).current_dir(root).output()),
            &mut file,
        ),
        Cmd::Task(task) => match task(root) {
            Ok(said) => {
                let _ = file.write_all(said.as_bytes());
                Ok(true)
            }
            Err(e) => {
                let _ = writeln!(file, "{e}");
                Ok(false)
            }
        },
    };

    match outcome {
        // A bench script states its verdict in its output and exits 0 either way: `$finish` is
        // not a status. So the verdict is read rather than assumed — a bench that printed FAIL is
        // a failed step even when its shell was happy, which is the difference between a green
        // gate and a gate that has never been red.
        Ok(true) if !says_fail(log) => Ok(()),
        Ok(_) => Err(tail(log, 12)),
        Err(e) => Err(format!("{e}")),
    }
}

/// Whether a step's log carries a bench verdict of failure.
fn says_fail(log: &Path) -> bool {
    std::fs::read_to_string(log)
        .map(|text| text.lines().any(|line| line.starts_with("RESULT: FAIL")))
        .unwrap_or(false)
}

/// The one place a step's output reaches its log, so every kind of step is captured the same way.
fn logged(out: std::io::Result<std::process::Output>, file: &mut std::fs::File) -> std::io::Result<bool> {
    let out = out?;
    let _ = file.write_all(&out.stdout);
    let _ = file.write_all(&out.stderr);
    Ok(out.status.success())
}

fn reset(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for entry in std::fs::read_dir(dir)?.flatten() {
        if entry.path().extension().is_some_and(|e| e == "log") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    Ok(())
}

/// The bench verdicts, so a green run says what it proved instead of only that nothing was red.
fn passing_summary(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for line in text.lines().filter(|l| l.starts_with("RESULT:")) {
            out.push(line.to_string());
        }
    }
    out
}

fn tail(path: &Path, count: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}
