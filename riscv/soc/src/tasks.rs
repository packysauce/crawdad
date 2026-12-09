//! The jobs that are not "render a view": build, simulate, verify, clean.
//!
//! Every one of these used to be a Makefile recipe, which meant `make` was the entry point and the
//! real command was one tab-indented line away from anything that could read it. They live here
//! so the repository has one front door, and so a task can be argued about in the same language as
//! the thing it builds.
//!
//! The scripts that remain — `board/*.sh`, `riscv/vsim/run.sh` — are spawned rather than
//! reimplemented. A docker invocation or a `tsc` pipeline is shell's job; what was wrong was that
//! you had to know they existed.

use std::io::{Error, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// Every job `soc` knows, in the order help prints them: the generator first, then the gate, then
/// the things that build or run what was generated.
pub const TASKS: &[(&str, &str)] = &[
    ("machine", "write the views, the kernel constants and the docs"),
    ("check", "fail if a committed view is stale"),
    ("report", "write only the progress page (it counts files on disk); --text prints it"),
    ("json", "print the report as JSON"),
    ("board", "the carrier's APF files, rendered from the machine (--check)"),
    ("verify", "the whole gate: kernel, unit tests, every bench, ALU equivalence"),
    ("bench", "only the hardware benches"),
    ("lint", "latches, drivers and widths in the generated Verilog"),
    ("sweep", "constrained-random programs against the simulator (SEEDS=, OPS=)"),
    ("tools", "what this box can build, and with which tool"),
    ("targets", "each machine's rustc target, against the ISA it declares"),
    ("roadmap", "what the instruction database defines and this machine does not"),
    ("spade", "the Spade revision: does the parser pin match swim.lock? (--pull moves both)"),
    ("map", "text maps: address space, opcode space, ISA coverage, the fit, the path graph, shapes, congestion, the cost of distance, a flow plan, typestate"),
    ("measure", "every number that decides a fit, on one screen: slack, fmax, area, CPI"),
    ("spans", "run a host harness traced — the scheduler, or --cpu; draw it (--ui in chat)"),
    ("figures", "the machine page's pictures, for a surface that draws them"),
    ("schematic", "the core as a block schematic, read out of core.spade"),
    ("graph", "the system's message graph: the table, the start order, and mermaid (--mermaid)"),
    ("kernel", "build the kernel to riscv/build/kernel.bin"),
    ("qemu", "ask the emulator: `map <machine>` for a memory map, `trace <machine> <elf> [secs]`"),
    ("elf", "an image's entry point and segments, and whether the entry is loadable"),
    ("kernel-check", "link the kernel for a specified Rust target"),
    ("build", "Spade -> Verilog -> Quartus project sources"),
    ("bitstream", "Quartus in a container -> .sof -> .rbf"),
    ("quartus-image", "fetch the Quartus container (about 19 GB, once)"),
    ("pkg", "the SD-card zip"),
    ("sim", "whole-core sim, writes board/sim/frame.png"),
    ("vsim", "the machine as a C++ model (Verilator)"),
    ("ui", "the window's components, headless"),
    ("vscode", "the extension: compile, check the manifest, drive the debugger"),
    ("clean", "remove build output"),
];

/// Run a named job. `None` means "not a job", so the caller can fall through to the generator's
/// own flags and to the text tools.
pub fn run(task: &str, args: &[String], root: &Path) -> Option<ExitCode> {
    Some(match task {
        "graph" => crate::graphpage::run(args),
        "qemu" => crate::qemu::run(args),
        "elf" => crate::qemu::elf(args),
        "board" => board(args, root),
        "verify" => crate::verify::run(args, root),
        "bench" => {
            let mut args = args.to_vec();
            args.push("--benches".to_string());
            crate::verify::run(&args, root)
        }
        "kernel" => report(kernel(root)),
        "kernel-check" => match args {
            [target] => report(build_kernel(root, target).map(|()| format!("kernel links for {target}\n"))),
            _ => {
                eprintln!("kernel-check: expected exactly one Rust target");
                ExitCode::FAILURE
            }
        },
        "lint" => script("riscv/verify/lint.sh", root),
        // Not `random`: that is the generator the sweep calls, one program at a time.
        "sweep" => script("riscv/verify/run_random.sh", root),
        "tools" => {
            // The box's tools, then the one question that has an answer: does each machine's
            // target agree with the ISA it declares. Composed here rather than in the shell
            // because `targets` is this binary, and a script calling back into `cargo run` would
            // contend for the build lock the outer run already holds.
            let report = script("board/tools.sh", root);
            let targets = crate::targets::run(root, &[]);
            if report == ExitCode::SUCCESS {
                targets
            } else {
                report
            }
        }
        "targets" => crate::targets::run(root, args),
        "roadmap" => roadmap(args),
        "spade" => spade(args, root),
        "map" => maps(args, root),
        "measure" => measure(args, root),
        "spans" => spans(args, root),
        "figures" => figures(args),
        "schematic" => schematic(args, root),
        "quartus-image" => quartus_image(),
        "build" => script("board/build.sh", root),
        "bitstream" => script("board/quartus.sh", root),
        "pkg" => script("board/package.sh", root),
        "sim" => script("board/sim/run_pocket.sh", root),
        "vsim" => script("riscv/vsim/run.sh", root),
        "ui" => ui(root),
        "vscode" => vscode(root),
        "clean" => clean(root),
        _ => return None,
    })
}

/// Every number that decides a fit, on one screen. `--fit <dir>` points at a Quartus output
/// directory other than the default; the CPI comes from whatever `make verify` last wrote.
fn measure(args: &[String], root: &Path) -> ExitCode {
    let directory = args
        .iter()
        .position(|a| a == "--fit")
        .and_then(|at| args.get(at + 1))
        .map(|d| root.join(d))
        .unwrap_or_else(|| root.join("board/pocket/src/fpga/output_files"));
    match soc::measure::report(&directory, &root.join("riscv/build/random")) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("measure: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `soc map [address|opcodes|isa|area|fit|memory|timing|path|graph|shapes|congestion|typestate]`
/// — the shapes a table cannot show, in a character cell.
///
/// Each of the first four is derived from something that already exists: the address map from the
/// machine's regions, the opcode map from the generated decoder, the coverage map from the
/// roadmap, the cell count from yosys. The rest read Quartus reports, which is a source this tree
/// does not carry and cannot invent: `fit`, `memory` and `timing` say what the fit cost; `path`,
/// `die`, `occupancy`, `cone` and `waterfall` read one path; `graph` is the union of every path as
/// nodes and links; `shapes` and `congestion` traverse it; `typestate` joins it to the phase graph.
/// `--json` is the machine-readable rendering; `map graph --html <path>` writes the animated page,
/// and `--splat` draws it as Gaussian splats with a flow-weighted layout.
fn maps(args: &[String], root: &Path) -> ExitCode {
    let which = args.iter().find(|a| !a.starts_with("--")).map(String::as_str);
    match which.unwrap_or("address") {
        "address" => print!("{}", soc::map::address::<soc::Built>()),
        "opcodes" => print!("{}", soc::map::opcodes()),
        "isa" => print!("{}", soc::map::isa_coverage()),
        "area" => {
            // The generated Verilog, and the top whose cost you want. Defaults to the machine.
            let top = args
                .iter()
                .skip_while(|arg| *arg != "area")
                .nth(1)
                .map(String::as_str)
                .unwrap_or("pocket");
            let verilog = root.join("riscv/build/spade.sv");
            match soc::map::area(&verilog, top) {
                Ok(text) => print!("{text}"),
                Err(e) => {
                    eprintln!("map area: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
        // Three views of one directory, one report each: what it cost, what it became, and how
        // fast it could run. They are the only maps whose input is not this repository.
        // Two fits side by side: what a change to the RTL bought. `--before` is a directory of
        // reports kept from the previous run; `--fit` is the one just written.
        "compare" => {
            let directory = args
                .iter()
                .position(|a| a == "--fit")
                .and_then(|at| args.get(at + 1))
                .map(String::as_str);
            let before = args
                .iter()
                .position(|a| a == "--before")
                .and_then(|at| args.get(at + 1))
                .map(String::as_str);
            let (Some(directory), Some(before)) = (directory, before) else {
                eprintln!("map compare: --before <old output directory> --fit <new output directory>");
                return ExitCode::FAILURE;
            };
            match soc::closure::compare(&root.join(before), &root.join(directory)) {
                Ok(text) => print!("{text}"),
                Err(e) => {
                    eprintln!("map compare: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
        "typestate" => {
            let directory = args
                .iter()
                .position(|a| a == "--fit")
                .and_then(|at| args.get(at + 1))
                .map(|d| root.join(d));
            let mermaid = args.iter().any(|a| a == "--mermaid");
            let json = args.iter().any(|a| a == "--json");
            match soc::typestate::map(directory.as_deref(), mermaid, json) {
                Ok(text) => print!("{text}"),
                Err(e) => {
                    eprintln!("map typestate: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
        "fit" | "memory" | "timing" | "path" | "die" | "occupancy" | "cone" | "waterfall"
        | "rate" | "graph" | "shapes" | "congestion" | "plan" => {
            let wanted = which.unwrap_or("fit");
            let directory = args
                .iter()
                .position(|a| a == "--fit")
                .and_then(|at| args.get(at + 1))
                .map(String::as_str);
            let Some(directory) = directory else {
                eprintln!("map {wanted}: --fit <quartus output directory>");
                eprintln!("         `make bitstream` writes board/pocket/src/fpga/output_files");
                return ExitCode::FAILURE;
            };
            let json = args.iter().any(|a| a == "--json");
            if wanted == "graph" {
                if let Some(path) = args
                    .iter()
                    .position(|a| a == "--html")
                    .and_then(|at| args.get(at + 1))
                {
                    let page = soc::graph::read(&root.join(directory)).map(|graph| {
                        if args.iter().any(|a| a == "--splat") {
                            soc::splat::render(&graph)
                        } else {
                            soc::graph_page::render(&graph)
                        }
                    });
                    match page.and_then(|page| {
                        let path = root.join(path);
                        std::fs::write(&path, page)
                            .map(|()| format!("{}\n", path.display()))
                            .map_err(|e| format!("{}: {e}", path.display()))
                    }) {
                        Ok(at) => {
                            print!("{at}");
                            return ExitCode::SUCCESS;
                        }
                        Err(e) => {
                            eprintln!("map graph: {e}");
                            return ExitCode::FAILURE;
                        }
                    }
                }
            }
            let report = match wanted {
                "fit" => soc::fit::occupancy(&root.join(directory)),
                "memory" => soc::fit::memory(&root.join(directory)),
                "timing" => soc::timing::clocks(&root.join(directory)),
                "die" => soc::paths::die(&root.join(directory)),
                "occupancy" => soc::paths::occupancy(&root.join(directory)),
                "cone" => soc::paths::cone(&root.join(directory)),
                "waterfall" => soc::paths::waterfall(&root.join(directory)),
                "rate" => soc::paths::rate(&root.join(directory)),
                "graph" => soc::graph::map(&root.join(directory), json),
                "shapes" => soc::shapes::map(&root.join(directory), json),
                "congestion" => soc::flow::map(&root.join(directory), json),
                // the congestion graph in the shape `carry flow --graph` reads, so the demand
                // push that walks the proof toolbox walks a fit too
                "plan" => soc::flow::plan(&root.join(directory)),
                _ => soc::paths::critical(&root.join(directory)),
            };
            match report {
                Ok(text) => print!("{text}"),
                Err(e) => {
                    eprintln!("map {wanted}: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
        other => {
            eprintln!("map: unknown map `{other}` (address, opcodes, isa, area, fit, memory, timing, path, die, occupancy, cone, waterfall, rate, graph, shapes, congestion, plan, typestate, compare)");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// `soc roadmap [--all]` — the gap between the database and this machine, by extension.
///
/// The list is generated: `riscv/isa/build.rs` reads every instruction in the downloaded database
/// and sorts each one into "this crate implements it" or "it is missing". So the roadmap is the
/// subtraction, not a second document — and a machine that grows an extension simply stops listing
/// it here.
fn roadmap(args: &[String]) -> ExitCode {
    let all = args.iter().any(|arg| arg == "--all");
    let width = isa::EXTENSIONS
        .iter()
        .map(|(name, _, _)| name.len())
        .max()
        .unwrap_or(0);
    println!(
        "{:<width$}  {:>7}  {:>8}  missing",
        "extension", "defined", "executed"
    );
    for (name, defined, done) in isa::EXTENSIONS {
        let missing = defined - done;
        let mark = if missing == 0 { "  —" } else { "" };
        println!("{name:<width$}  {defined:>7}  {done:>8}  {missing:>7}{mark}");
    }
    println!(
        "\n{} of {} instructions, in {} extensions",
        isa::IMPLEMENTED,
        isa::DEFINED,
        isa::EXTENSIONS.len()
    );
    println!(
        "{} mnemonics assemble: {} execute, the other {} trap by name",
        isa::ASSEMBLABLE.len(),
        isa::IMPLEMENTED,
        isa::ASSEMBLABLE.len() as u32 - isa::IMPLEMENTED
    );
    if all {
        println!();
        for row in isa::MISSING {
            println!("{:<18} {}", row.extension, row.mnemonic);
        }
    } else {
        println!("`soc roadmap --all` names every missing instruction.");
    }
    println!(
        "\n{} hint(s) execute under another name: {}, …",
        isa::HINTS.len(),
        isa::HINTS.first().map(|(name, _)| *name).unwrap_or("none")
    );
    ExitCode::SUCCESS
}

/// `soc board [--check]` — the carrier's APF files, rendered from the machine rather than typed
/// beside it. They are build outputs, like the bitstream they sit beside, so there is nothing to
/// commit and `--check` compares instead of writing.
fn board(args: &[String], root: &Path) -> ExitCode {
    let check = args.iter().any(|a| a == "--check");
    let mut stale = 0;
    for (name, text) in crate::carrier::files::<soc::Pocket>(&crate::carrier::CRAWDAD) {
        let path = root.join("board/pocket").join(name);
        if check {
            if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
                eprintln!("stale: board/pocket/{name}");
                stale += 1;
            }
        } else if let Err(e) = std::fs::write(&path, &text) {
            eprintln!("board: {name}: {e}");
            return ExitCode::FAILURE;
        } else {
            println!("ok: board/pocket/{name}");
        }
    }
    if stale == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// The kernel image the bram is loaded with. `RUSTFLAGS` carries the linker script, because the
/// kernel is the one crate here that must land at a fixed address.
pub fn kernel(root: &Path) -> Result<String> {
    // The target is the machine's declaration, not a string here: `riscv/src/core.spade` traps
    // `Op::Mul`..`Remu` and every atomic, so `Pocket::ISA` is RV32I + Zicsr and `riscv32im` would
    // put a `mul` in the image whose destination register the silicon never fills. `soc targets`
    // is what keeps the declaration and the triple from drifting apart.
    let target = kernel_target_of_the_machine();
    build_kernel(root, target)?;

    let elf = root.join(format!("os/kernel/target/{target}/release/kernel"));
    let image = root.join("riscv/build/kernel.bin");
    if let Some(dir) = image.parent() {
        std::fs::create_dir_all(dir)?;
    }

    let objcopy = llvm_objcopy().unwrap_or_else(|| PathBuf::from("llvm-objcopy"));
    let copied = Command::new(&objcopy)
        .args(["-O", "binary"])
        .arg(&elf)
        .arg(&image)
        .output()?;
    if !copied.status.success() {
        return Err(Error::other(
            format!(
                "{}: {}",
                objcopy.display(),
                String::from_utf8_lossy(&copied.stderr).trim()
            ),
        ));
    }

    let bytes = std::fs::metadata(&image).map(|m| m.len()).unwrap_or(0);
    Ok(format!("{bytes} bytes -> riscv/build/kernel.bin\n"))
}

fn build_kernel(root: &Path, target: &str) -> Result<()> {
    let linker = root.join("os/kernel/link.ld");
    let regions = <soc::Built as soc::Board>::REGIONS;
    let window = |key| regions.iter().find(|r| r.capability.key == key)
        .expect("kernel memory window missing from machine table");
    let code = window("memory");
    let data = window("dataram");
    let flags = format!(
        "-C link-arg=-T{} -C link-arg=--defsym=__code_base={} -C link-arg=--defsym=__code_size={} -C link-arg=--defsym=__data_base={} -C link-arg=--defsym=__data_size={} -C link-arg=--defsym=__stack_reserve={}",
        linker.display(), code.base.word(), code.size, data.base.word(), data.size,
        soc::machine::KERNEL_STACK_RESERVE
    );

    let built = Command::new("cargo")
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("os/kernel/target"))
        .env("RUSTFLAGS", flags)
        .args([
            "build",
            "--release",
            "--target",
            target,
            // Named, not discovered: the crate has a second image for machines that boot from RAM
            // (`--bin hifive`, RV64 only), and building everything would compile a 64-bit kernel
            // for a 32-bit target.
            "--bin",
            "kernel",
            "--manifest-path",
            "os/kernel/Cargo.toml",
        ])
        .output()?;
    if !built.status.success() {
        return Err(Error::other(
            String::from_utf8_lossy(&built.stderr).into_owned(),
        ));
    }

    Ok(())
}

/// The rustc target of the machine this repository builds, from its one declaration.
pub fn kernel_target_of_the_machine() -> &'static str {
    <soc::Built as soc::Machine>::TARGET
        .expect("the built machine is compiled by rustc, so it declares a target")
}

/// The library half of the kernel build: the machine crate with `std` off, for the declared
/// target. The kernel itself is the `kernel` job; this is what catches a `String` — or anything
/// else that needs an allocator — that drifted into something the kernel links.
pub fn kernel_target(root: &Path) -> Result<String> {
    let target = kernel_target_of_the_machine();
    let built = Command::new("cargo")
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("riscv/build/soc"))
        .args([
            "build",
            "--quiet",
            "--lib",
            "--no-default-features",
            "--target",
            target,
            "--manifest-path",
            "riscv/soc/Cargo.toml",
        ])
        .output()?;
    if !built.status.success() {
        return Err(Error::other(
            String::from_utf8_lossy(&built.stderr).into_owned(),
        ));
    }
    Ok(format!("soc builds for {target} with std off\n"))
}

/// Link the opt-in installer without an allocator; the harness never installs a policy.
pub fn pmp_target(root: &Path) -> Result<String> {
    let target = kernel_target_of_the_machine();
    let built = Command::new("cargo")
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("os/target"))
        .args([
            "build",
            "--quiet",
            "--release",
            "--target",
            target,
            "--manifest-path",
            "os/hal/tests/pmp-link/Cargo.toml",
        ])
        .output()?;
    if !built.status.success() {
        return Err(Error::other(
            String::from_utf8_lossy(&built.stderr).into_owned(),
        ));
    }
    Ok(format!("PMP installer links for {target} without an allocator\n"))
}

/// The toolchain's `llvm-objcopy`, which is the one that matches the linker that produced the ELF.
/// Discovered rather than assumed: `llvm-objcopy` on `PATH` may be a different version.
fn llvm_objcopy() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let toolchains = Path::new(&home).join(".rustup/toolchains");
    let mut found = Vec::new();
    for toolchain in std::fs::read_dir(toolchains).ok()?.flatten() {
        for target in std::fs::read_dir(toolchain.path().join("lib/rustlib"))
            .ok()
            .into_iter()
            .flatten()
            .flatten()
        {
            let candidate = target.path().join("bin/llvm-objcopy");
            if candidate.is_file() {
                found.push(candidate);
            }
        }
    }
    found.sort();
    found.into_iter().next()
}

/// The Quartus container is nineteen gigabytes, so fetching it is a job you ask for by name
/// rather than one that happens inside a build. Runtime and image are overridable for the boxes
/// where `docker` is `podman`, or the image is mirrored.
fn quartus_image() -> ExitCode {
    let runtime = std::env::var("QUARTUS_RUNTIME").unwrap_or_else(|_| "docker".to_string());
    let image = std::env::var("QUARTUS_IMAGE")
        .unwrap_or_else(|_| "didiermalenfant/quartus:22.1-apple-silicon".to_string());
    match Command::new(&runtime).args(["pull", &image]).status() {
        Ok(s) if s.success() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{runtime} pull {image}: {e}");
            ExitCode::FAILURE
        }
    }
}

/// A shell script that is still the best way to say what it says.
fn script(path: &str, root: &Path) -> ExitCode {
    match Command::new(root.join(path)).current_dir(root).status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{path}: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `sim/ui` is a standalone workspace: gpui is heavy and pre-1.0, so the gate does not pay for it.
fn ui(root: &Path) -> ExitCode {
    let dir = root.join("sim/ui");
    for args in [
        ["test", "--lib"].as_slice(),
        ["test", "--test", "theme"].as_slice(),
        ["test", "--test", "screenshot"].as_slice(),
    ] {
        match Command::new("cargo").args(args).current_dir(&dir).status() {
            Ok(s) if s.success() => {}
            Ok(_) => return ExitCode::FAILURE,
            Err(e) => {
                eprintln!("cargo {}: {e}", args.join(" "));
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

/// The extension compiles three ways and then runs five scripts. The scripts stay scripts: they are
/// the extension's own rig, and moving them would put TypeScript's build in Rust for no gain.
fn vscode(root: &Path) -> ExitCode {
    let dir = root.join("sim/vscode");
    let steps: [&[&str]; 10] = [
        &["node", "scripts/native.mjs"],
        &["npx", "tsc", "-p", "tsconfig.json"],
        &["npx", "tsc", "-p", "tsconfig.app.json"],
        &["npx", "tsc", "-p", "tsconfig.ir.json"],
        &["node", "scripts/check.mjs"],
        &["node", "scripts/matcher.mjs"],
        &["node", "scripts/activate.mjs"],
        &[
            "cargo",
            "build",
            "--quiet",
            "--manifest-path",
            "../dap/Cargo.toml",
        ],
        &["node", "scripts/dap-check.mjs"],
        &["node", "scripts/preview.mjs", "--dark"],
    ];
    for step in steps {
        match Command::new(step[0]).args(&step[1..]).current_dir(&dir).status() {
            Ok(s) if s.success() => {}
            Ok(_) => return ExitCode::FAILURE,
            Err(e) => {
                eprintln!("{}: {e}", step.join(" "));
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

fn clean(root: &Path) -> ExitCode {
    // The generated Spade modules are links in the tree the compiler reads; removing `build/`
    // without them leaves a directory of dangling symlinks.
    let linked = root.join("riscv/src/soc");
    if let Ok(entries) = std::fs::read_dir(&linked) {
        for entry in entries.flatten() {
            if entry.path().is_symlink() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    for path in [
        "riscv/build",
        "os/target",
        "board/sim/build",
        "pkg",
        "board/pocket/src/fpga/output_files",
        "board/pocket/src/fpga/db",
    ] {
        let path = root.join(path);
        let removed = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else if path.exists() {
            std::fs::remove_file(&path)
        } else {
            Ok(())
        };
        if let Err(e) = removed {
            eprintln!("clean: {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// Print what a task did, or why it did not.
fn report(outcome: Result<String>) -> ExitCode {
    match outcome {
        Ok(said) => {
            print!("{said}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// `soc spans [trace.json] [out.html] [--cpu] [--ui]` — run a host harness, then read what it
/// recorded.
///
/// With no arguments this is the whole loop: build and run the scheduler on the host with the
/// `trace` feature on, read the Chrome trace it wrote, and draw the page. The file is the same one
/// Perfetto opens, so the picture on the page and the timeline in a profiler cannot disagree.
fn spans(args: &[String], root: &Path) -> ExitCode {
    let positional: Vec<&String> = args.iter().filter(|arg| !arg.starts_with("--")).collect();

    // `--one` is the CPU harness with one step, which is the widget rather than the run: a single
    // instruction is a card, and a program is a chart.
    if args.iter().any(|arg| arg == "--one") {
        return one_instruction(root);
    }
    // `--cpu` records the machine instead of the scheduler. Same recorder, same file shape: what
    // reads the trace below does not need to know which ran.
    let cpu = args.iter().any(|arg| arg == "--cpu");
    let trace_path = positional.first().map(|path| (*path).clone()).unwrap_or_else(|| {
        if cpu {
            "riscv/build/trace/cpu.json".to_string()
        } else {
            "riscv/build/trace/scheduler.json".to_string()
        }
    });

    // No path given: record first. A path given: read what is there, because the caller may have
    // a trace from somewhere else entirely — a real run, another machine, a profiler export.
    if positional.is_empty() {
        if let Err(e) = record(root, &trace_path, cpu, &[]) {
            eprintln!("spans: {e}");
            return ExitCode::FAILURE;
        }
    }

    let path = root.join(&trace_path);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("spans: {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
    };
    let trace = crate::spans::parse(&text);

    // `--ui` is the chat surface: the same census as a block the Agents window renders in place.
    // A flag rather than a different job, because it reads the same file and answers the same
    // question — "what ran?" — in a place that is not a page.
    if args.iter().any(|arg| arg == "--ui") {
        println!("{}", crate::spans::ui(&trace));
        return ExitCode::SUCCESS;
    }
    // The model, for a renderer that is not this one.
    if args.iter().any(|arg| arg == "--json") {
        println!("{}", json(&[crate::spans::figure(&trace)]));
        return ExitCode::SUCCESS;
    }
    // The flamegraph: the same trace, aggregated by call path — "where did the time go" rather
    // than "what happened next". Written as an SVG when a path is given, printed otherwise.
    #[cfg(feature = "std")]
    if args.iter().any(|arg| arg == "--flame") {
        let title = format!(
            "{} — {}",
            trace.lanes.values().next().cloned().unwrap_or_default(),
            "folded by path"
        );
        match crate::spans::flame(&trace, &title) {
            Ok(svg) => match positional.get(1) {
                None => print!("{svg}"),
                Some(out) => {
                    let out = root.join(out);
                    if let Some(dir) = out.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    if let Err(e) = std::fs::write(&out, svg) {
                        eprintln!("spans: {}: {e}", out.display());
                        return ExitCode::FAILURE;
                    }
                    eprintln!("wrote {}", out.display());
                }
            },
            Err(e) => {
                eprintln!("spans: {e}");
                return ExitCode::FAILURE;
            }
        }
        return ExitCode::SUCCESS;
    }
    // The bus lines, for a surface that wants an analyser rather than a schedule.
    if args.iter().any(|arg| arg == "--wave") {
        // With an output path, the picture; without one, the card.
        match positional.get(1) {
            None => println!("{}", crate::spans::wave(&trace)),
            Some(out) => {
                let out = root.join(out);
                if let Some(dir) = out.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Err(e) = std::fs::write(&out, crate::spans::wave_page(&trace)) {
                    eprintln!("spans: {}: {e}", out.display());
                    return ExitCode::FAILURE;
                }
                eprintln!("wrote {}", out.display());
            }
        }
        return ExitCode::SUCCESS;
    }
    // Mermaid, for a surface that renders it: the same figure, in a notation chat already speaks.
    if args.iter().any(|arg| arg == "--mermaid") {
        println!("{}", crate::spans::mermaid(&trace));
        return ExitCode::SUCCESS;
    }

    // The page written when nothing is asked for is the scheduler's timeline. A CPU trace asked
    // for with `--cpu` is printed, not written over it.
    let out = args.get(1).cloned().unwrap_or_else(|| {
        if positional.is_empty() && !cpu {
            "docs/15-timeline.html".to_string()
        } else {
            String::new()
        }
    });
    if out.is_empty() {
        println!("{}", crate::spans::summary(&trace));
        return ExitCode::SUCCESS;
    }
    let out = root.join(out);
    if let Some(dir) = out.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&out, crate::spans::page(&trace)) {
        eprintln!("spans: {}: {e}", out.display());
        return ExitCode::FAILURE;
    }
    println!("{}", crate::spans::summary(&trace));
    eprintln!("wrote {}", out.display());
    ExitCode::SUCCESS
}

/// Run a harness under the recorder, writing the Chrome trace `spans` reads.
///
/// Two harnesses, one recorder: the scheduler on a thread, the CPU against a bus with wait states.
/// This is the only place that knows which manifest to build, so a new harness is a row here and
/// nothing else.
fn record(
    root: &Path,
    trace_path: &str,
    cpu: bool,
    extra: &[&str],
) -> std::result::Result<(), String> {
    // The row also says what has to be asked for: `isa`'s `trace` is a default, so the CPU
    // harness records without a flag, while `hal`'s is not — the kernel links `hal` and must not
    // pay for `tracing`, so the scheduler harness is the one that asks.
    let (manifest, target, example, features) = if cpu {
        ("riscv/isa/Cargo.toml", "riscv/build/isa", "run", &[][..])
    } else {
        ("os/hal/Cargo.toml", "os/target", "trace", &["trace"][..])
    };
    let mut args = vec![
        "run",
        "--quiet",
        "--manifest-path",
        manifest,
        "--example",
        example,
    ];
    if !features.is_empty() {
        args.push("--features");
        args.extend_from_slice(features);
    }
    args.push("--");
    args.push(trace_path);
    let status = std::process::Command::new("cargo")
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join(target))
        .args(args)
        .args(extra)
        .status()
        .map_err(|e| format!("could not run the harness: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("the harness exited with {status}"))
    }
}

/// `soc spade [--pull]` — the Spade revision, in the two places it is written.
///
/// `riscv/swim.lock` is the compiler the bitstream is built with; `riscv/soc/Cargo.toml` pins
/// `spade-parser` to the same commit so the parser the gate uses is the grammar that build
/// compiles. Two files, one fact — so one command moves them together.
///
/// `--pull` asks `swim update-spade` for whatever upstream is now, then rewrites the pin to
/// match. Spade moves; that is expected, and this is the seam that makes moving cheap.
fn spade(args: &[String], root: &Path) -> ExitCode {
    let lock = root.join("riscv/swim.lock");
    let manifest = root.join("riscv/soc/Cargo.toml");
    let before = spade_revision(&lock);
    let pinned = manifest_revision(&manifest);

    if !args.iter().any(|arg| arg == "--pull") {
        match (&before, &pinned) {
            (Some(lock), Some(pinned)) if lock == pinned => {
                println!("spade {lock}: swim.lock and the parser pin agree");
                return ExitCode::SUCCESS;
            }
            (lock, pinned) => {
                eprintln!(
                    "spade: swim.lock says {lock:?}, the parser pin says {pinned:?} — `soc spade --pull`"
                );
                return ExitCode::FAILURE;
            }
        }
    }

    let pulled = std::process::Command::new("swim")
        .current_dir(root.join("riscv"))
        .arg("update-spade")
        .status();
    match pulled {
        Ok(status) if status.success() => {}
        Ok(status) => {
            eprintln!("spade: swim update-spade exited with {status}");
            return ExitCode::FAILURE;
        }
        Err(e) => {
            eprintln!("spade: could not run swim: {e}");
            return ExitCode::FAILURE;
        }
    }

    let Some(after) = spade_revision(&lock) else {
        eprintln!("spade: swim.lock has no commit after the update");
        return ExitCode::FAILURE;
    };
    let text = std::fs::read_to_string(&manifest).expect("riscv/soc/Cargo.toml");
    let moved = match &pinned {
        Some(pinned) => text.replace(pinned, &after),
        None => text.clone(),
    };
    if moved == text && pinned.as_deref() != Some(&after) {
        eprintln!("spade: could not find the parser's rev in Cargo.toml");
        return ExitCode::FAILURE;
    }
    if let Err(e) = std::fs::write(&manifest, moved) {
        eprintln!("spade: {e}");
        return ExitCode::FAILURE;
    }
    // The lock file records the source, so it has to be re-resolved after the rev moves.
    let _ = std::process::Command::new("cargo")
        .current_dir(root.join("riscv/soc"))
        .args(["update", "-p", "spade-parser"])
        .status();

    println!("spade {} -> {after}", before.as_deref().unwrap_or("?"));
    println!("  riscv/swim.lock and riscv/soc/Cargo.toml moved together; run `make verify`");
    ExitCode::SUCCESS
}

fn spade_revision(lock: &Path) -> Option<String> {
    let text = std::fs::read_to_string(lock).ok()?;
    text.lines()
        .find_map(|line| line.trim().strip_prefix("commit"))
        .map(|rest| rest.trim_start_matches([' ', '=']).trim_matches('"').to_string())
}

fn manifest_revision(manifest: &Path) -> Option<String> {
    let text = std::fs::read_to_string(manifest).ok()?;
    let at = text.find("spade-parser")?;
    text[at..]
        .find("rev = \"")
        .map(|offset| {
            let rest = &text[at + offset + 7..];
            rest.split('"').next().unwrap_or_default().to_string()
        })
}

/// `soc figures [--mermaid|--ui]` — the machine page's pictures, for a surface that draws them.
///
/// The page draws them as SVG, chat as components, and Mermaid as a flowchart where the noun has
/// one. Same models in every case: a picture shown in a conversation is the picture on the page.
fn figures(args: &[String]) -> ExitCode {
    let mermaid = args.iter().any(|arg| arg == "--mermaid");
    let figures = crate::views::docs::figures::<soc::Built>();
    if args.iter().any(|arg| arg == "--json") {
        println!("{}", json(&figures));
        return ExitCode::SUCCESS;
    }
    if let Some(code) = standard(&figures, args) {
        return code;
    }
    for figure in figures {
        match (mermaid, soc::plot::mermaid(&figure)) {
            (true, Some(text)) => println!("```mermaid\n{text}```"),
            _ => println!("{}", soc::plot::native(&figure)),
        }
    }
    ExitCode::SUCCESS
}

/// The interchange formats, printed when a flag names one; `None` when no flag did.
///
/// A noun the chosen notation cannot say is skipped rather than drawn badly, and asking for a
/// notation that no figure in the set has is a failure: `soc figures --vcd` with no wave is a
/// question with no answer, and silence would look like an empty dump.
fn standard(figures: &[soc::plot::Figure], args: &[String]) -> Option<ExitCode> {
    let flag = |name: &str| args.iter().any(|arg| arg == name);
    let emitters: [(&str, fn(&soc::plot::Figure) -> Option<String>); 4] = [
        ("--wavedrom", soc::interchange::wavedrom),
        ("--vcd", soc::interchange::vcd),
        ("--trace", soc::interchange::trace_events),
        ("--dot", soc::interchange::dot),
    ];
    for (name, emit) in emitters {
        if !flag(name) {
            continue;
        }
        let mut printed = 0;
        for figure in figures {
            if let Some(text) = emit(figure) {
                println!("{text}");
                printed += 1;
            }
        }
        if printed == 0 {
            eprintln!(
                "{}: no figure here has that notation",
                name.trim_start_matches("--")
            );
            return Some(ExitCode::FAILURE);
        }
        return Some(ExitCode::SUCCESS);
    }
    if flag("--svg") {
        for figure in figures {
            println!("{}", soc::plot::svg(figure));
        }
        return Some(ExitCode::SUCCESS);
    }
    if flag("--markdown") {
        for figure in figures {
            println!("{}", soc::interchange::markdown(figure));
        }
        return Some(ExitCode::SUCCESS);
    }
    None
}

/// `soc schematic [--json|--ui|--svg|--dot]` — the core as a block diagram, read from its source.
///
/// The boxes are the core's and the counts are parsed out of `core.spade` and `isa`'s `Alu` table,
/// so a symbol that has gone missing is a failure rather than a smaller picture. It is a picture
/// first: with no flag it prints SVG.
fn schematic(args: &[String], root: &Path) -> ExitCode {
    let core = match std::fs::read_to_string(root.join("riscv/src/core.spade")) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("schematic: riscv/src/core.spade: {e}");
            return ExitCode::FAILURE;
        }
    };
    let figure = match soc::schematic::core(&soc::schematic::Sources { core: &core }) {
        Ok(figure) => figure,
        Err(e) => {
            eprintln!("schematic: {e}");
            return ExitCode::FAILURE;
        }
    };
    let figures = [figure];
    if args.iter().any(|arg| arg == "--json") {
        println!("{}", json(&figures));
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--ui") {
        println!("{}", soc::plot::native(&figures[0]));
        return ExitCode::SUCCESS;
    }
    if let Some(code) = standard(&figures, args) {
        return code;
    }
    println!("{}", soc::plot::svg(&figures[0]));
    ExitCode::SUCCESS
}

/// Figures as the model, for a renderer that is not this one: the canvas draws these, so a picture
/// in a panel is the same picture as on a page.
pub fn json(figures: &[soc::plot::Figure]) -> String {
    let mut out = String::from("{\"figures\":[");
    for (index, figure) in figures.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&soc::plot::to_json(figure).render());
    }
    out.push_str("]}");
    out
}

/// `soc spans --one` — one instruction, traced, as the card chat can draw.
fn one_instruction(root: &Path) -> ExitCode {
    if let Err(e) = record(root, "riscv/build/trace/one.json", true, &["--one"]) {
        eprintln!("spans: {e}");
        return ExitCode::FAILURE;
    }
    match std::fs::read_to_string(root.join("riscv/build/trace/one.json")) {
        Ok(text) => {
            println!("{}", crate::spans::ui(&crate::spans::parse(&text)));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("spans: the trace: {e}");
            ExitCode::FAILURE
        }
    }
}

