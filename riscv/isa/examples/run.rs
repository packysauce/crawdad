//! The CPU on the host, against a bus with wait states, with the spans on.
//!
//! The microcode is already a Rust type: `Instr` is the term language, `encode` packs it, and
//! `Cpu::step` is the composition with a bus that charges its cycles. So the same trick the
//! scheduler uses works here — `#[cfg_attr(feature = "trace", instrument)]` on the translation
//! steps, and a `Bus` implementation whose transactions are spans — and the run is a timeline of
//! one instruction's fetch, its bus transactions, and the edges each one cost.
//!
//! `trace` is a default feature, so this needs no flag. A kernel build still has none of it: it
//! links the crate with `default-features = false`, and `tracing` is not in its graph.
//!
//! ```sh
//! cargo run --example run -- riscv/build/trace/cpu.json
//! ```

use isa::asm::Body;
use isa::{Addr, Alu, AluOp, Bus, Cpu, Instr, Jal, Lw, Reply, Simm, Sw, Word, Xreg};

/// Where the device window is. A store there is not memory: it has wait states, and that is the
/// thing a timeline is for.
const DEVICE: u32 = 0x8000_0000;

/// Memory, a device, and the wait each one answers in.
struct HostBus {
    ram: Vec<u8>,
    /// What the device last held, so a load can see what a store put there.
    device: Word,
}

impl HostBus {
    fn new() -> HostBus {
        HostBus {
            ram: vec![0; 0x1000],
            device: 0,
        }
    }

    fn ram_index(addr: Addr) -> usize {
        (addr.get() as usize) & 0xfff
    }

    fn is_device(addr: Addr) -> bool {
        addr.get() as u32 >= DEVICE
    }

    /// The device answers in three edges, memory in one.
    fn edge_cost(addr: Addr) -> u64 {
        if Self::is_device(addr) {
            3
        } else {
            1
        }
    }
}

impl Bus for HostBus {
    #[cfg_attr(
        feature = "trace",
        tracing::instrument(name = "bus.read8", skip_all, fields(detail = %format_args!("{:#010x}", addr.get())))
    )]
    fn read8(&mut self, addr: Addr) -> Reply {
        let edges = Self::edge_cost(addr);
        let value = if Self::is_device(addr) {
            self.device & 0xff
        } else {
            Word::from(self.ram[Self::ram_index(addr)])
        };
        Reply::after(value, edges)
    }

    #[cfg_attr(
        feature = "trace",
        tracing::instrument(name = "bus.read16", skip_all, fields(detail = %format_args!("{:#010x}", addr.get())))
    )]
    fn read16(&mut self, addr: Addr) -> Reply {
        let edges = Self::edge_cost(addr);
        let value = if Self::is_device(addr) {
            self.device & 0xffff
        } else {
            let i = Self::ram_index(addr);
            Word::from(u16::from_le_bytes([self.ram[i], self.ram[i + 1]]))
        };
        Reply::after(value, edges)
    }

    #[cfg_attr(
        feature = "trace",
        tracing::instrument(name = "bus.read32", skip_all, fields(detail = %format_args!("{:#010x}", addr.get())))
    )]
    fn read32(&mut self, addr: Addr) -> Reply {
        let edges = Self::edge_cost(addr);
        let value = if Self::is_device(addr) {
            self.device
        } else {
            let i = Self::ram_index(addr);
            Word::from(u32::from_le_bytes([
                self.ram[i],
                self.ram[i + 1],
                self.ram[i + 2],
                self.ram[i + 3],
            ]))
        };
        Reply::after(value, edges)
    }

    #[cfg_attr(
        feature = "trace",
        tracing::instrument(name = "bus.write8", skip_all, fields(detail = %format_args!("{:#010x}", addr.get())))
    )]
    fn write8(&mut self, addr: Addr, value: Word) -> u64 {
        if Self::is_device(addr) {
            self.device = value;
            return Self::edge_cost(addr);
        }
        let i = Self::ram_index(addr);
        self.ram[i] = value as u8;
        Self::edge_cost(addr)
    }

    #[cfg_attr(
        feature = "trace",
        tracing::instrument(name = "bus.write16", skip_all, fields(detail = %format_args!("{:#010x}", addr.get())))
    )]
    fn write16(&mut self, addr: Addr, value: Word) -> u64 {
        if Self::is_device(addr) {
            self.device = value;
            return Self::edge_cost(addr);
        }
        let i = Self::ram_index(addr);
        self.ram[i..i + 2].copy_from_slice(&(value as u16).to_le_bytes());
        Self::edge_cost(addr)
    }

    #[cfg_attr(
        feature = "trace",
        tracing::instrument(name = "bus.write32", skip_all, fields(detail = %format_args!("{:#010x} <- {:#010x}", addr.get(), value)))
    )]
    fn write32(&mut self, addr: Addr, value: Word) -> u64 {
        if Self::is_device(addr) {
            self.device = value;
            return Self::edge_cost(addr);
        }
        let i = Self::ram_index(addr);
        self.ram[i..i + 4].copy_from_slice(&value.to_le_bytes());
        Self::edge_cost(addr)
    }
}

/// The program: a sum, a store to the device, a load back, then spin.
///
/// Written with the assembler the kernel uses, so the words below are the words the machine runs.
fn program() -> [Word; 9] {
    let a0 = Xreg::new(10);
    let a1 = Xreg::new(11);
    let a2 = Xreg::new(12);
    let a3 = Xreg::new(13);
    let a4 = Xreg::new(14);
    Body::at(0)
        .li(a0, 1)
        .li(a1, 2)
        .push(Instr::Add(AluOp { k: Alu::Add, rd: a2, a: a0, b: a1 }))
        .li(a3, DEVICE)
        .push(Instr::Sw(Sw { rs1: a3, rs2: a2, imm: Simm(0) }))
        .push(Instr::Lw(Lw { rd: a4, rs1: a3, imm: Simm(0) }))
        .push(Instr::Jal(Jal { rd: Xreg::ZERO, target: isa::Offset(-4) }))
        .push(Instr::Addi(AluOp { k: Alu::Add, rd: Xreg::ZERO, a: Xreg::ZERO, b: Simm(0) }))
        .finish()
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let path = argv
        .get(1)
        .filter(|arg| !arg.starts_with("--"))
        .cloned()
        .unwrap_or_else(|| "riscv/build/trace/cpu.json".to_string());
    let recorder = tracing_host::Trace::start_named("cpu");

    let mut bus = HostBus::new();
    let mut cpu = Cpu::new();
    for (index, word) in program().iter().enumerate() {
        let at = index * 4;
        let bytes = (*word).to_le_bytes();
        bus.ram[at..at + 4].copy_from_slice(&bytes);
    }

    // `--one` steps a single instruction: the trace of one instruction is the small widget, and
    // a trace of six is a run.
    // `--steps N` runs the program N times round its loop, which is what makes the trace long
    // enough to say something about the machine rather than about one instruction.
    let steps = argv
        .iter()
        .position(|arg| arg == "--steps")
        .and_then(|at| argv.get(at + 1))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| if argv.iter().any(|arg| arg == "--one") { 1 } else { 7 });
    // Seven instructions by default: one that only touches the register file, a store, and a load.
    // Not the `jal` after them — a spin is what a real program does, and would draw as a bar with
    // no end.
    for _ in 0..steps {
        match cpu.step(&mut bus) {
            Ok(()) => {}
            Err(trap) => {
                eprintln!("trap: {trap:?}");
                break;
            }
        }
    }

    recorder.write(&path).expect("the trace file");
    println!(
        "{} instructions retired, device holds {:#x} -> {path}",
        cpu.retired, bus.device
    );
}
