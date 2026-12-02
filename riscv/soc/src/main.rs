//! The machine's generator, and the way into every other job in this repository.
//!
//! ```text
//! soc                  # write the views
//! soc help             # every job, one per line
//! soc verify           # the whole gate
//! soc verify alu       # just the ALU checks
//! soc trace <file>     # read a bench trace
//! ```
//!
//! `make <task>` is a one-line shim onto this, for muscle memory and for scripts that already say
//! `make`. The list of jobs lives in [`tasks`]; the gate's steps live in [`verify`].

mod diagram;
mod emit;
mod platform;
mod expr;
mod tasks;
mod text;
mod trace;
mod verify;
mod views;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use soc::{Pocket, Invalid, Irq, Layout, Region};

use soc::facts::Facts;
// The image is the library's now — the block RAM and the debugger must start from one definition.
pub use soc::image;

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

    // `random` writes one generated program and the state the simulator says it ends with, and
    // prints the word count the bench needs for its `+WORDS=`. Two files rather than one because
    // `$readmemh` reads a file, and a bench that has to parse its own hex is a bench with a bug.
    if tool == "random" {
        return Some(match paths {
            [seed, ops, program, want] => {
                let (seed, ops) = match (
                    seed.to_string_lossy().parse::<u64>(),
                    ops.to_string_lossy().parse::<usize>(),
                ) {
                    (Ok(seed), Ok(ops)) => (seed, ops),
                    _ => {
                        eprintln!("usage: soc random <seed> <ops> <program.hex> <want.hex>");
                        return Some(ExitCode::FAILURE);
                    }
                };
                let case = soc::random::case(seed, ops);
                let written = std::fs::write(program, case.program_hex())
                    .and_then(|()| std::fs::write(want, case.want_hex()));
                match written {
                    Ok(()) => {
                        // The count, and nothing else on stdout: the bench's `+WORDS=` reads it.
                        println!("{}", case.program.len());
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("random: {e}");
                        ExitCode::FAILURE
                    }
                }
            }
            _ => {
                eprintln!("usage: soc random <seed> <ops> <program.hex> <want.hex>");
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
    let root = repo_root();

    // One front door: every job is a subcommand. `soc` with no arguments still renders the views,
    // so the old habit — and `make machine` — keeps working.
    if let Some(first) = args.first().map(String::as_str) {
        if matches!(first, "help" | "--help" | "-h") {
            return help();
        }
        if first == "diagram" {
            let page = diagram::mermaid(&diagram::model::<Pocket>(&views::all::<Pocket>()));
            match args.get(1) {
                Some(path) => {
                    if let Err(e) = std::fs::write(path, page) {
                        eprintln!("diagram: {path}: {e}");
                        return ExitCode::FAILURE;
                    }
                    eprintln!("wrote {path}");
                }
                None => print!("{page}"),
            }
            return ExitCode::SUCCESS;
        }
        if let Some(done) = tasks::run(first, &args[1..], &root) {
            return done;
        }
    }

    // The three text tools the platform scripts call, so the repository needs one language.
    if let Some(tool) = args.first().map(String::as_str) {
        let paths: Vec<&Path> = args[1..].iter().map(Path::new).collect();
        if let Some(done) = run_tool(tool, &paths) {
            return done;
        }
    }

    // `soc platform [--check]` — the carrier's files, rendered from the machine.
    if args.first().map(String::as_str) == Some("platform") {
        let check = args.iter().any(|a| a == "--check");
        let mut stale = 0;
        for (name, text) in platform::files::<Pocket>(&platform::CRAWDAD) {
            let path = root.join("platform/pocket").join(name);
            if check {
                if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
                    eprintln!("stale: platform/pocket/{name}");
                    stale += 1;
                }
            } else if let Err(e) = std::fs::write(&path, &text) {
                eprintln!("platform: {name}: {e}");
                return ExitCode::FAILURE;
            } else {
                println!("ok: platform/pocket/{name}");
            }
        }
        return if stale == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }

    // `soc clocks [machine]` — the clock tree of a machine, or of all three, as Mermaid. Fenced,
    // because the file it is written to is a document.
    if args.first().map(String::as_str) == Some("clocks") {
        let want = args.get(1).map(String::as_str);
        let mut out = String::new();
        for (name, text) in [
            ("crawdad", diagram::clocks::<Pocket>()),
            ("hifive", diagram::clocks::<soc::Hifive>()),
            ("mos", diagram::clocks::<soc::Mos>()),
        ] {
            if want.is_some_and(|w| w != name) {
                continue;
            }
            out.push_str("```mermaid\n");
            out.push_str(&text);
            out.push_str("```\n\n");
        }
        print!("{out}");
        return ExitCode::SUCCESS;
    }

    // `soc alu <op> <a> <b>` — the two readings of one operator, for a UI that must not
    // reimplement either of them. Field-per-line, because a caller parsing this should not need a
    // JSON parser and the values are hex.
    if args.first().map(String::as_str) == Some("alu") {
        return match alu_report(&args[1..]) {
            Ok(text) => {
                print!("{text}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("alu: {e}");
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
    // The generator's own flags, and the task names that mean the same thing, so `soc check` and
    // `soc --check` cannot drift apart.
    let named = args.first().map(String::as_str);
    let check = named == Some("check") || args.iter().any(|a| a == "--check");
    // `--json` prints the report for a renderer that is not Rust: a webview reads stdout.
    let json = named == Some("json") || args.iter().any(|a| a == "--json");
    // `--report` writes only the page that reads the world (the file tree).
    let report_only = named == Some("report") || args.iter().any(|a| a == "--report");

    let which = match machine_arg(&args) {
        Ok(which) => which,
        Err(e) => {
            eprintln!("machine: {e}");
            return ExitCode::FAILURE;
        }
    };
    match which {
        Which::Pocket => run_machine::<soc::Built>(&root, true, check, json, report_only),
        Which::Hifive => run_machine::<soc::Hifive>(&root, false, check, json, report_only),
        Which::Mos => run_machine::<soc::Mos>(&root, false, check, json, report_only),
    }
}

/// A machine the generator knows, by the name in its `Layout`.
#[derive(Clone, Copy)]
enum Which {
    Pocket,
    Hifive,
    Mos,
}

impl Which {
    fn parse(name: &str) -> Option<Which> {
        match name {
            // `crawdad` is the project; the board is the Pocket.
            "pocket" | "crawdad" => Some(Which::Pocket),
            "hifive" => Some(Which::Hifive),
            "mos" => Some(Which::Mos),
            _ => None,
        }
    }
}

/// `soc check hifive`, `soc machine mos`, or `--machine <name>`; `pocket` when absent.
fn machine_arg(args: &[String]) -> Result<Which, String> {
    let mut want: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--machine" {
            want = args.get(i + 1).cloned();
            i += 2;
            continue;
        }
        if let Some(value) = args[i].strip_prefix("--machine=") {
            want = Some(value.to_string());
        }
        i += 1;
    }
    if want.is_none() {
        let named = args.first().map(String::as_str);
        if matches!(named, Some("machine" | "check" | "json" | "report")) {
            if let Some(second) = args.get(1) {
                if !second.starts_with('-') && Which::parse(second).is_some() {
                    want = Some(second.clone());
                }
            }
        }
    }
    match want {
        None => Ok(Which::Pocket),
        Some(name) => Which::parse(&name)
            .ok_or_else(|| format!("unknown machine `{name}` (known: pocket, hifive, mos)")),
    }
}

/// Render or check one machine's views. The built machine owns the canonical paths; a sketch
/// renders into `riscv/build/machines/<name>/`, and `check` there validates the table and proves
/// every view renders rather than comparing files nobody committed.
fn run_machine<M: Layout>(
    root: &Path,
    canonical: bool,
    check: bool,
    json: bool,
    report_only: bool,
) -> ExitCode {
    if let Err(invalid) = soc::check::<M>() {
        eprintln!("machine: {}", describe(invalid, M::REGIONS, M::IRQS));
        return ExitCode::FAILURE;
    }

    let views = views::all::<M>();

    if json {
        print!("{}", soc::json::render::<M>(&Facts::collect(root)));
        return ExitCode::SUCCESS;
    }

    if check && !canonical {
        for view in &views {
            let _ = (view.render)(&Facts::empty());
        }
        println!("machine: {} table is valid", M::NAME);
        return ExitCode::SUCCESS;
    }

    let out = if canonical {
        root.to_path_buf()
    } else {
        root.join("riscv/build/machines").join(M::NAME)
    };

    // The progress page counts files on disk, so it is regenerated but never compared.
    let facts = if check && views.iter().all(|view| view.stable) {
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
        let path = out.join(view.path);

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
        let stable = views.iter().filter(|view| view.stable).count();
        println!("machine: {stable} stable views up to date for {}", M::NAME);
        return ExitCode::SUCCESS;
    }
    for path in &stale {
        eprintln!("stale: {path}");
    }
    eprintln!("run `soc machine` to regenerate");
    ExitCode::FAILURE
}

/// Everything this binary can be asked to do. One list, printed from the same array the dispatcher
/// matches, so help cannot describe a job that does not exist.
fn help() -> ExitCode {
    println!("soc — the machine's generator, and the way into every other job here");
    println!();
    println!("usage: soc <task> [args…]        (make <task> is a one-line shim onto this)");
    println!();
    for (name, what) in tasks::TASKS {
        println!("  {name:<14} {what}");
    }
    println!();
    println!("  verify --list   every step in the gate, one per line");
    println!("  verify <tag>…   only the steps whose tag or name matches (`soc verify alu`)");
    println!("  trace <file>    read a bench trace written with +TRACEFILE=");
    println!("  sanitize|hoist|pads|ppm2png|field   the text tools the platform scripts call");
    ExitCode::SUCCESS
}

/// One operator, evaluated and printed.
fn alu_report(args: &[String]) -> Result<String, String> {
    use isa::word::{Arena, Sym};
    use std::fmt::Write as _;

    let [op, a, b] = args else {
        return Err("usage: soc alu <op> <a> <b>  (operands as hex or decimal)".into());
    };
    let k = views::alu::members()
        .into_iter()
        .find(|k| k.name() == op.as_str())
        .ok_or_else(|| format!("no operator {op:?}"))?;
    let hex = |s: &str| -> Result<u32, String> {
        let s = s.trim_start_matches("0x").replace('_', "");
        u32::from_str_radix(&s, 16).map_err(|_| format!("{s:?} is not a 32-bit hex operand"))
    };
    let (a, b) = (hex(a)?, hex(b)?);

    let arena = Arena::default();
    let x = Sym::<isa::Riscv<32>>::new(&arena, arena.var("a"));
    let y = Sym::<isa::Riscv<32>>::new(&arena, arena.var("b"));
    let body = crate::expr::body(&arena, isa::alu(k, x, y).id(), "uint<32>");

    let mut out = String::new();
    let _ = writeln!(out, "op\t{}", k.name());
    let _ = writeln!(out, "a\t0x{a:08X}");
    let _ = writeln!(out, "b\t0x{b:08X}");
    let _ = writeln!(out, "val\t0x{:08X}", isa::alu32(k, a, b));
    for line in body.lines() {
        let line = line.trim();
        if !line.is_empty() {
            let _ = writeln!(out, "spade\t{line}");
        }
    }
    Ok(out)
}

/// The problem spelled out with the names the table uses. Runtime only: the const evaluator
/// cannot format, which is why the library checks the table but cannot explain it.
fn describe(bad: Invalid, regions: &[Region], irqs: &[Irq]) -> String {
    let mut out = String::from(bad.what);
    if let Some(align) = bad.align {
        out.push_str(&format!(" ({} alignment)", align.as_str()));
    }
    if let Some(i) = bad.region {
        let r = regions[i];
        out.push_str(&format!(" in region {} at {:#010x}", r.name(), r.base.get()));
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
