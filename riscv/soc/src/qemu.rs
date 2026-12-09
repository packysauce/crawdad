//! QEMU, asked questions instead of guessed at.
//!
//! Every one of these exists because the answer was guessed first and cost a run: the UART of the
//! HiFive is not the 16550 the table said, `sifive_u` has no test finisher, and a trap handler
//! that never re-arms its timer looks like a hang rather than a wrong answer. Each is one command
//! against the emulator's own view of the world:
//!
//! ```text
//! soc qemu map   sifive_u              # the memory map, from `info mtree`
//! soc qemu trace sifive_u image.elf 2  # what exception, where, how many times
//! soc elf image.elf                    # entry point, segments, is the entry loadable
//! ```

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

/// The machines this repository tests on, and the emulator that models each.
pub const MACHINES: &[(&str, &str)] = &[
    ("virt", "qemu-system-riscv32"),
    ("sifive_u", "qemu-system-riscv64"),
];

fn emulator(machine: &str) -> Option<&'static str> {
    MACHINES
        .iter()
        .find(|(name, _)| *name == machine)
        .map(|(_, exe)| *exe)
}

/// One line of `info mtree`: a mapped range and what answers in it.
#[derive(Debug, PartialEq, Eq)]
pub struct Mapped {
    pub start: u64,
    pub end: u64,
    pub kind: String,
    pub name: String,
}

/// Parse `0000000002000000-0000000002003fff (prio 0, i/o): riscv.aclint.swi`.
///
/// Containers and the root node are dropped: they cover everything and say nothing. A line that
/// does not match is not an error — `info mtree` prints headers and blank lines too — so this is a
/// filter as much as a parser, and the caller prints what survives.
pub fn parse_mtree(line: &str) -> Option<Mapped> {
    let line = line.trim();
    let (range, rest) = line.split_once(' ')?;
    let (start, end) = range.split_once('-')?;
    let start = u64::from_str_radix(start, 16).ok()?;
    let end = u64::from_str_radix(end, 16).ok()?;
    // `(prio 0, i/o):` then the name.
    let after = rest.split_once("): ").map(|(_, name)| name)?;
    let kind = rest
        .split_once(", ")
        .and_then(|(_, k)| k.split_once(')'))
        .map(|(k, _)| k.trim().to_string())
        .unwrap_or_default();
    if kind == "container" || is_root(start, end) {
        return None;
    }
    Some(Mapped {
        start,
        end,
        kind,
        name: after.trim().to_string(),
    })
}

fn is_root(start: u64, end: u64) -> bool {
    start == 0 && end == u64::MAX
}

/// Ask the emulator for its memory map and print it.
pub fn map(machine: &str) -> Result<(), String> {
    let exe = emulator(machine).ok_or_else(|| {
        format!(
            "unknown machine '{machine}'; known: {}",
            MACHINES.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")
        )
    })?;

    let mut child = Command::new(exe)
        .args([
            "-machine",
            machine,
            "-bios",
            "none",
            // `-S` leaves the CPUs stopped so the monitor is not competing with a booting image,
            // and `-serial none` keeps the map clean of anything the guest prints.
            "-S",
            "-monitor",
            "stdio",
            "-serial",
            "none",
            "-display",
            "none",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("running {exe}: {e}"))?;

    if let Some(stdin) = child.stdin.as_mut() {
        let _ = stdin.write_all(b"info mtree\nquit\n");
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("waiting for {exe}: {e}"))?;
    let text = String::from_utf8_lossy(&output.stdout);

    let mut mapped: Vec<Mapped> = text.lines().filter_map(parse_mtree).collect();
    mapped.sort_by_key(|m| m.start);
    if mapped.is_empty() {
        return Err(format!(
            "{machine} printed no memory map:\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    println!("{machine} ({exe}) — {} mapped ranges", mapped.len());
    println!("{:>12}  {:>10}  {:<6}  {}", "start", "size", "kind", "device");
    for m in &mapped {
        println!(
            "{:#012x}  {:>10}  {:<6}  {}",
            m.start,
            m.end - m.start + 1,
            m.kind,
            m.name
        );
    }
    Ok(())
}

/// One exception from `-d int`.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone)]
pub struct Trap {
    pub cause: u64,
    pub async_interrupt: bool,
    pub epc: u64,
    pub desc: String,
}

/// Parse `riscv_cpu_do_interrupt: hart:0, async:1, cause:00000007, epc:0x80000f50, tval:0x0, desc=m_timer`.
pub fn parse_trap(line: &str) -> Option<Trap> {
    if !line.starts_with("riscv_cpu_do_interrupt:") {
        return None;
    }
    let field = |key: &str| -> Option<&str> {
        line.split(key)
            .nth(1)
            .and_then(|rest| rest.split(',').next())
    };
    let cause = u64::from_str_radix(field("cause:")?.trim_start_matches("0x"), 16).ok()?;
    let epc = u64::from_str_radix(
        field("epc:")?.trim().trim_start_matches("0x"),
        16,
    )
    .ok()?;
    let async_interrupt = field("async:")?.trim() == "1";
    let desc = line
        .split("desc=")
        .nth(1)
        .unwrap_or("")
        .trim()
        .to_string();
    Some(Trap {
        cause,
        async_interrupt,
        epc,
        desc,
    })
}

/// Run an image for a bounded time and report what trapped, counted.
///
/// Bounded is the point: the failure this was written for repeats the same exception a million
/// times a second, and the answer is in the *histogram*, not in the millionth line.
pub fn trace(machine: &str, elf: &Path, seconds: u64) -> Result<(), String> {
    let exe = emulator(machine)
        .ok_or_else(|| format!("unknown machine '{machine}'"))?;
    if !elf.exists() {
        return Err(format!("no such image: {}", elf.display()));
    }
    let log = std::env::temp_dir().join(format!("soc-qemu-{}-{seconds}.log", std::process::id()));

    let mut child = Command::new(exe)
        .args([
            "-machine",
            machine,
            "-bios",
            "none",
            "-m",
            "128M",
            "-nographic",
            "-kernel",
        ])
        .arg(elf)
        .args(["-d", "int", "-D"])
        .arg(&log)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("running {exe}: {e}"))?;

    sleep(Duration::from_secs(seconds));
    let _ = child.kill();
    let _ = child.wait();

    let text = std::fs::read_to_string(&log).unwrap_or_default();
    let _ = std::fs::remove_file(&log);

    let mut counts: BTreeMap<Trap, usize> = BTreeMap::new();
    for line in text.lines() {
        if let Some(trap) = parse_trap(line) {
            *counts.entry(trap).or_default() += 1;
        }
    }

    if counts.is_empty() {
        println!("{machine}: no exceptions in {seconds}s — the image ran or is spinning cleanly");
        return Ok(());
    }

    let mut rows: Vec<(Trap, usize)> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    let total: usize = rows.iter().map(|(_, n)| n).sum();

    println!("{machine}: {total} exceptions in {seconds}s, {} distinct", rows.len());
    println!("{:>10}  {:<8}  {:>10}  {}", "count", "kind", "epc", "desc");
    for (trap, count) in rows.iter().take(6) {
        let kind = if trap.async_interrupt { "interrupt" } else { "exception" };
        println!("{:>10}  {:<9} {:#012x}  {}", count, kind, trap.epc, trap.desc);
    }

    // The verdict, because reading a histogram is still work.
    if let Some((worst, count)) = rows.first() {
        if *count > 100 {
            println!(
                "\nthe same trap repeats {count} times at {:#x} ({}): the source is never cleared — \
                 a timer that is not re-armed, or a handler that returns without fixing what \
                 raised it. A hang in this shape is not a slow build.",
                worst.epc, worst.desc
            );
        }
    }
    Ok(())
}

/// What an image says about itself.
#[derive(Debug, PartialEq, Eq)]
pub struct Image {
    pub bits: u8,
    pub entry: u64,
    pub segments: Vec<Segment>,
    /// Whether the entry point lies inside a segment the loader will actually copy in. An image
    /// whose entry is outside every `PT_LOAD` runs nothing, and the emulator says so only by
    /// doing nothing.
    pub entry_is_loadable: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Segment {
    pub offset: u64,
    pub vaddr: u64,
    pub filesz: u64,
    pub memsz: u64,
    pub executable: bool,
}

/// Read an ELF32 or ELF64 header and its program headers. No dependency, because this reads two
/// structures and the repository has survived on that.
pub fn parse_elf(bytes: &[u8]) -> Result<Image, String> {
    if bytes.len() < 52 || &bytes[0..4] != b"\x7fELF" {
        return Err("not an ELF file".to_string());
    }
    let bits = match bytes[4] {
        1 => 32u8,
        2 => 64u8,
        other => return Err(format!("unknown ELF class {other}")),
    };
    if bytes[5] != 1 {
        return Err("only little-endian images are read here".to_string());
    }
    let u16at = |o: usize| u16::from_le_bytes([bytes[o], bytes[o + 1]]);
    let u32at = |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    let u64at = |o: usize| {
        let mut v = [0u8; 8];
        v.copy_from_slice(&bytes[o..o + 8]);
        u64::from_le_bytes(v)
    };

    let (entry, phoff, phentsize, phnum) = if bits == 32 {
        (
            u32at(24) as u64,
            u32at(28) as usize,
            u16at(42) as usize,
            u16at(44) as usize,
        )
    } else {
        (u64at(24), u64at(32) as usize, u16at(54) as usize, u16at(56) as usize)
    };

    let mut segments = Vec::new();
    for i in 0..phnum {
        let at = phoff + i * phentsize;
        if at + phentsize > bytes.len() {
            return Err("a program header runs past the end of the file".to_string());
        }
        // PT_LOAD is 1 in both classes; the field layout differs by half.
        let (p_type, offset, vaddr, filesz, memsz, flags) = if bits == 32 {
            (
                u32at(at),
                u32at(at + 4) as u64,
                u32at(at + 8) as u64,
                u32at(at + 16) as u64,
                u32at(at + 20) as u64,
                u32at(at + 24),
            )
        } else {
            (
                u32at(at),
                u64at(at + 8),
                u64at(at + 16),
                u64at(at + 32),
                u64at(at + 40),
                u32at(at + 4),
            )
        };
        if p_type != 1 {
            continue;
        }
        segments.push(Segment {
            offset,
            vaddr,
            filesz,
            memsz,
            executable: flags & 1 != 0,
        });
    }

    let entry_is_loadable = segments.iter().any(|s| {
        entry >= s.vaddr && entry < s.vaddr + s.filesz.max(1)
    });

    Ok(Image {
        bits,
        entry,
        segments,
        entry_is_loadable,
    })
}

/// Print what an image says about itself, and the one verdict that matters before booting it.
pub fn elf_report(path: &Path) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
    let image = parse_elf(&bytes)?;

    println!("{} — ELF{}", path.display(), image.bits);
    println!("entry {:#x}", image.entry);
    println!("{:>12}  {:>10}  {:>10}  {:>8}  {}", "vaddr", "filesz", "memsz", "flags", "offset");
    for s in &image.segments {
        println!(
            "{:#012x}  {:>10}  {:>10}  {:>8}  {:#x}",
            s.vaddr,
            s.filesz,
            s.memsz,
            if s.executable { "r-x" } else { "rw-" },
            s.offset
        );
    }
    if image.segments.is_empty() {
        return Err("no PT_LOAD segments: nothing would be loaded".to_string());
    }
    if !image.entry_is_loadable {
        return Err(format!(
            "entry {:#x} is not inside any loadable segment — the image would run nothing",
            image.entry
        ));
    }
    println!("\nentry is inside a loadable segment");
    Ok(())
}

/// `soc qemu map <machine>` and `soc qemu trace <machine> <elf> [seconds]`.
pub fn run(args: &[String]) -> std::process::ExitCode {
    let code = match args {
        [what, machine] if what == "map" => map(machine),
        [what, machine, elf] if what == "trace" => trace(machine, Path::new(elf), 2),
        [what, machine, elf, seconds] if what == "trace" => match seconds.parse::<u64>() {
            Ok(seconds) => trace(machine, Path::new(elf), seconds),
            Err(_) => Err(format!("'{seconds}' is not a number of seconds")),
        },
        _ => {
            eprintln!(
                "usage: soc qemu map <machine>\n       soc qemu trace <machine> <elf> [seconds]\n\
                 machines: {}",
                MACHINES.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")
            );
            return std::process::ExitCode::FAILURE;
        }
    };
    report(code)
}

/// `soc elf <path>`.
pub fn elf(args: &[String]) -> std::process::ExitCode {
    let Some(path) = args.first() else {
        eprintln!("usage: soc elf <image>");
        return std::process::ExitCode::FAILURE;
    };
    report(elf_report(Path::new(path)))
}

fn report(result: Result<(), String>) -> std::process::ExitCode {
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_mtree_line_becomes_a_range_and_a_name() {
        let m = parse_mtree("    0000000002000000-0000000002003fff (prio 0, i/o): riscv.aclint.swi")
            .expect("a device line");
        assert_eq!(m.start, 0x200_0000);
        assert_eq!(m.end, 0x200_3fff);
        assert_eq!(m.kind, "i/o");
        assert_eq!(m.name, "riscv.aclint.swi");

        let r = parse_mtree("    0000000080000000-0000000087ffffff (prio 0, ram): riscv.sifive.u.ram")
            .expect("a ram line");
        assert_eq!(r.kind, "ram");
    }

    #[test]
    fn containers_and_junk_are_dropped() {
        assert!(parse_mtree("  0000000000000000-ffffffffffffffff (prio 0, container): system").is_none());
        assert!(parse_mtree("address-space: memory").is_none());
        assert!(parse_mtree("").is_none());
    }

    #[test]
    fn an_interrupt_line_keeps_the_cause_the_epc_and_the_name() {
        let line = "riscv_cpu_do_interrupt: hart:0, async:1, cause:00000007, epc:0x80000f50, \
                    tval:0x00000000, desc=m_timer";
        let trap = parse_trap(line).expect("an interrupt");
        assert_eq!(trap.cause, 7);
        assert!(trap.async_interrupt);
        assert_eq!(trap.epc, 0x8000_0f50);
        assert_eq!(trap.desc, "m_timer");

        let fault = parse_trap(
            "riscv_cpu_do_interrupt: hart:0, async:0, cause:00000005, epc:0x80000608, \
             tval:0x0000000010010005, desc=fault_load",
        )
        .expect("a fault");
        assert!(!fault.async_interrupt);
        assert_eq!(fault.desc, "fault_load");
    }

    /// A 64-bit header with one loadable segment, built here rather than checked in: a fixture
    /// file would be a fixture nobody reads.
    fn elf64(entry: u64, vaddr: u64, filesz: u64) -> Vec<u8> {
        let mut b = vec![0u8; 64 + 56];
        b[0..4].copy_from_slice(b"\x7fELF");
        b[4] = 2; // 64-bit
        b[5] = 1; // little-endian
        b[24..32].copy_from_slice(&entry.to_le_bytes());
        b[32..40].copy_from_slice(&64u64.to_le_bytes()); // e_phoff
        b[54..56].copy_from_slice(&56u16.to_le_bytes()); // e_phentsize
        b[56..58].copy_from_slice(&1u16.to_le_bytes()); // e_phnum
        let ph = 64;
        b[ph..ph + 4].copy_from_slice(&1u32.to_le_bytes()); // PT_LOAD
        b[ph + 4..ph + 8].copy_from_slice(&5u32.to_le_bytes()); // r-x
        b[ph + 8..ph + 16].copy_from_slice(&0x1000u64.to_le_bytes()); // p_offset
        b[ph + 16..ph + 24].copy_from_slice(&vaddr.to_le_bytes());
        b[ph + 32..ph + 40].copy_from_slice(&filesz.to_le_bytes());
        b[ph + 40..ph + 48].copy_from_slice(&filesz.to_le_bytes());
        b
    }

    #[test]
    fn an_entry_inside_a_segment_is_loadable_and_one_outside_is_not() {
        let good = parse_elf(&elf64(0x8000_0000, 0x8000_0000, 0x100)).expect("a header");
        assert_eq!(good.bits, 64);
        assert_eq!(good.entry, 0x8000_0000);
        assert!(good.entry_is_loadable);
        assert!(good.segments[0].executable);

        let bad = parse_elf(&elf64(0x0, 0x8000_0000, 0x100)).expect("a header");
        assert!(!bad.entry_is_loadable, "0 is not inside the segment");
    }

    #[test]
    fn something_that_is_not_an_elf_is_refused() {
        assert!(parse_elf(b"not an elf at all, definitely not").is_err());
    }
}
