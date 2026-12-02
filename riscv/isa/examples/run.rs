//! The CPU on the host, against a bus with wait states, with the spans on.
//!
//! The microcode is already a Rust type: `Instr` is the term language, `encode` packs it, and
//! `Cpu::step_async` is the composition with its bus suspensions left to a driver. So the same
//! trick the scheduler uses works here — `#[cfg_attr(feature = "trace", instrument)]` on the
//! translation steps, and a `Bus` implementation whose transactions are spans — and the run is a
//! timeline of one instruction's fetch, its bus transactions, and the wait states between them.
//!
//! A kernel build has none of this: `trace` is a host feature, and `tracing` is not in its graph.
//!
//! ```sh
//! cargo run --example run --features trace -- riscv/build/trace/cpu.json
//! ```

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use isa::asm::Body;
use isa::{Addr, Alu, AluImm, Cpu, Instr, Load, Simm, Store, Word, Xreg, Bus};

/// Where the device window is. A store there is not memory: it has wait states, and that is the
/// thing a timeline is for.
const DEVICE: u32 = 0x8000_0000;

/// Wait states, as a future that is simply not ready yet. The CPU's own driver counts the polls,
/// which is what `step_cycles` means by edges, so a bus needs no executor of its own.
struct Wait(u32);

impl Future for Wait {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if self.0 == 0 {
            Poll::Ready(())
        } else {
            self.0 -= 1;
            Poll::Pending
        }
    }
}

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
}

impl Bus for HostBus {
    #[cfg_attr(
        feature = "trace",
        tracing::instrument(name = "bus.read8", skip_all, fields(detail = %format_args!("{:#010x}", addr.get())))
    )]
    async fn read8(&mut self, addr: Addr) -> Word {
        Wait(if Self::is_device(addr) { 3 } else { 1 }).await;
        if Self::is_device(addr) {
            return self.device & 0xff;
        }
        Word::from(self.ram[Self::ram_index(addr)])
    }

    #[cfg_attr(
        feature = "trace",
        tracing::instrument(name = "bus.read16", skip_all, fields(detail = %format_args!("{:#010x}", addr.get())))
    )]
    async fn read16(&mut self, addr: Addr) -> Word {
        Wait(if Self::is_device(addr) { 3 } else { 1 }).await;
        if Self::is_device(addr) {
            return self.device & 0xffff;
        }
        let i = Self::ram_index(addr);
        Word::from(u16::from_le_bytes([self.ram[i], self.ram[i + 1]]))
    }

    #[cfg_attr(
        feature = "trace",
        tracing::instrument(name = "bus.read32", skip_all, fields(detail = %format_args!("{:#010x}", addr.get())))
    )]
    async fn read32(&mut self, addr: Addr) -> Word {
        Wait(if Self::is_device(addr) { 3 } else { 1 }).await;
        if Self::is_device(addr) {
            return self.device;
        }
        let i = Self::ram_index(addr);
        Word::from(u32::from_le_bytes([
            self.ram[i],
            self.ram[i + 1],
            self.ram[i + 2],
            self.ram[i + 3],
        ]))
    }

    #[cfg_attr(
        feature = "trace",
        tracing::instrument(name = "bus.write8", skip_all, fields(detail = %format_args!("{:#010x}", addr.get())))
    )]
    async fn write8(&mut self, addr: Addr, value: Word) -> () {
        Wait(if Self::is_device(addr) { 3 } else { 1 }).await;
        if Self::is_device(addr) {
            self.device = value;
            return;
        }
        let i = Self::ram_index(addr);
        self.ram[i] = value as u8;
    }

    #[cfg_attr(
        feature = "trace",
        tracing::instrument(name = "bus.write16", skip_all, fields(detail = %format_args!("{:#010x}", addr.get())))
    )]
    async fn write16(&mut self, addr: Addr, value: Word) -> () {
        Wait(if Self::is_device(addr) { 3 } else { 1 }).await;
        if Self::is_device(addr) {
            self.device = value;
            return;
        }
        let i = Self::ram_index(addr);
        self.ram[i..i + 2].copy_from_slice(&(value as u16).to_le_bytes());
    }

    #[cfg_attr(
        feature = "trace",
        tracing::instrument(name = "bus.write32", skip_all, fields(detail = %format_args!("{:#010x} <- {:#010x}", addr.get(), value)))
    )]
    async fn write32(&mut self, addr: Addr, value: Word) -> () {
        Wait(if Self::is_device(addr) { 3 } else { 1 }).await;
        if Self::is_device(addr) {
            self.device = value;
            return;
        }
        let i = Self::ram_index(addr);
        self.ram[i..i + 4].copy_from_slice(&(value as u32).to_le_bytes());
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
        .push(Instr::Alu {
            k: Alu::Add,
            rd: a2,
            rs1: a0,
            rs2: a1,
        })
        .li(a3, DEVICE)
        .push(Instr::Store {
            k: Store::W,
            base: a3,
            src: a2,
            offset: Simm(0),
        })
        .push(Instr::Load {
            k: Load::W,
            rd: a4,
            base: a3,
            offset: Simm(0),
        })
        .push(Instr::Jump {
            rd: Xreg::ZERO,
            target: isa::Offset(-4),
        })
        .push(Instr::AluImm {
            k: AluImm::Add,
            rd: Xreg::ZERO,
            rs1: Xreg::ZERO,
            imm: Simm(0),
        })
        .finish()
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "riscv/build/trace/cpu.json".to_string());
    let recorder = tracing_host::Trace::start_named("cpu");

    let mut bus = HostBus::new();
    let mut cpu = Cpu::new();
    for (index, word) in program().iter().enumerate() {
        let at = index * 4;
        let bytes = (*word as u32).to_le_bytes();
        bus.ram[at..at + 4].copy_from_slice(&bytes);
    }

    // `--one` steps a single instruction: the trace of one instruction is the small widget, and
    // a trace of six is a run.
    let steps = if std::env::args().any(|arg| arg == "--one") {
        1
    } else {
        6
    };
    // Six instructions: three that only touch the register file, a store, a load, and no spin — a
    // spin is what a real program does, and would draw as a bar with no end.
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
