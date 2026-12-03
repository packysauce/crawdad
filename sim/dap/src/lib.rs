//! The machine, one instruction at a time, behind a line protocol.
//!
//! A debugger needs three things a waveform does not give it: the architectural state (the
//! register file and the pc), the ability to stop and resume, and something to show. This crate
//! is the engine of that: the ROM the SoC boots runs on the ISA simulator from `soc`, the devices
//! are the same addresses the table declares, and every command answers with one JSON line.
//!
//! The protocol is deliberately a line protocol, not DAP: the adapter in `sim/vscode` speaks DAP
//! to the editor and this to the engine, so the engine can be driven by hand with `echo`.

use isa::{disassemble, Bus, Cpu, Interrupt, Trap};
use soc::{image, Built, Board};

/// The windows this machine's table declares, found by capability key.
///
/// Not one address is written here. A device that moves, gains a rank (`timer0`) or is renamed is a
/// change in `machine.rs` and nothing else — which is the point of the table, and the reason this file
/// went stale the last time a region was renamed.
#[derive(Clone, Copy, Debug)]
pub struct Windows {
    ram: (u32, u32),
    data: (u32, u32),
    framebuffer: (u32, u32),
    console: (u32, u32),
    timer: (u32, u32),
    exit: (u32, u32),
    mailbox: Option<(u32, u32)>,
    mtime: u32,
    mtimecmp: u32,
}

/// The mailbox words this engine models. The table's window is a region; the debug view is sixteen
/// words of it, which is what the device documents and what `Machine::mailbox` holds.
const MAILBOX_WORDS: usize = 16;

impl Windows {
    /// The windows of `M`, or the first missing device by name.
    pub fn of<M: Board>() -> Result<Windows, &'static str> {
        let region = |key: &'static str| {
            M::REGIONS
                .iter()
                .find(|region| region.capability.key == key)
                .map(|region| (region.base.get() as u32, region.size))
        };
        let register = |key: &'static str, name: &'static str| {
            M::REGIONS
                .iter()
                .find(|region| region.capability.key == key)
                .and_then(|region| region.registers.iter().find(|held| held.name == name))
                .map(|held| held.offset)
        };
        Ok(Windows {
            ram: region("memory").ok_or("memory")?,
            data: region("dataram").ok_or("dataram")?,
            framebuffer: region("framebuffer").ok_or("framebuffer")?,
            console: region("console").ok_or("console")?,
            timer: region("timer").ok_or("timer")?,
            exit: region("exit").ok_or("exit")?,
            mailbox: region("mailbox").map(|(base, size)| (base, size.min(MAILBOX_WORDS as u32 * 4))),
            mtime: register("timer", "mtime").ok_or("timer.mtime")?,
            mtimecmp: register("timer", "mtimecmp").ok_or("timer.mtimecmp")?,
        })
    }

    fn holds(window: (u32, u32), addr: u32) -> bool {
        addr >= window.0 && addr < window.0 + window.1
    }

    fn memory(self, addr: u32) -> bool {
        [self.ram, self.data, self.framebuffer].into_iter().any(|w| Self::holds(w, addr))
    }
}

/// How many instructions the trace keeps. A window, not a log: enough to see the shape of the
/// last few hundred cycles and no reason to grow.
pub const TRACE: usize = 256;

/// One instruction as it was executed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub pc: u32,
    /// The fetched instruction, or `None` when no complete fetch occurred.
    pub word: Option<u32>,
    pub cycle: u64,
    /// The instruction was a store: the bus changed under the program.
    pub wrote: bool,
    /// The instruction changed the pc by something other than four.
    pub jumped: bool,
}

pub struct Machine {
    pub cpu: Cpu,
    /// Where the devices are, from the table rather than from a copy of it.
    pub windows: Windows,
    /// The block RAM, as bytes so a `sb` and a `sw` land in the same memory.
    ram: Vec<u8>,
    image: Option<Vec<u8>>,
    pub cycles: u64,
    /// Console output, in order. The window shows the tail.
    pub out: Vec<u8>,
    pub halted: Option<u8>,
    pub trap: Option<Trap>,
    fetched: Option<u32>,
    mtimecmp: u64,
    mailbox: [u32; 16],
    pub steps: Vec<Step>,
}

impl Default for Machine {
    fn default() -> Self {
        Machine::new()
    }
}

impl Machine {
    /// The machine at reset: the image in place, the registers zero, nothing halted.
    ///
    /// The image is `soc::image` — the same bytes the block RAM is loaded with, built from
    /// `os/kernel` — so the debugger debugs what the hardware runs. Before this, the engine ran the
    /// built-in `PROGRAM` and the two could differ without anything saying so.
    pub fn new() -> Machine {
        let mut machine = Machine::with_image(&image::bytes(4));
        machine.image = None;
        machine
    }

    /// Start with an explicit ROM image, padded to the machine's RAM size.
    pub fn with_image(image: &[u8]) -> Machine {
        let windows = Windows::of::<Built>()
            .unwrap_or_else(|missing| panic!("the machine table declares no {missing}"));
        let end = [windows.ram, windows.data, windows.framebuffer]
            .into_iter().map(|(base, size)| base + size).max().unwrap() as usize;
        assert!(image.len() <= end, "image exceeds physical memory");
        let mut ram = vec![0u8; end];
        for window in [windows.ram, windows.data] {
            let start = window.0 as usize;
            let end = (window.0 + window.1) as usize;
            if start < image.len() {
                let end = end.min(image.len());
                ram[start..end].copy_from_slice(&image[start..end]);
            }
        }
        Machine {
            cpu: Cpu::new(),
            windows,
            ram,
            image: Some(image.to_vec()),
            cycles: 0,
            out: Vec::new(),
            halted: None,
            trap: None,
            fetched: None,
            mtimecmp: u64::MAX,
            mailbox: [0; 16],
            steps: Vec::with_capacity(TRACE),
        }
    }

    /// Back to reset, keeping nothing but the ROM.
    pub fn reset(&mut self) {
        *self = match &self.image {
            Some(image) => Machine::with_image(image),
            None => Machine::new(),
        };
    }

    pub fn done(&self) -> bool {
        self.halted.is_some() || self.trap.is_some()
    }

    /// One instruction. `Ok` when the machine can keep going.
    pub fn step(&mut self) -> Result<(), Trap> {
        if self.done() {
            return Ok(());
        }
        let pc = self.cpu.pc;
        self.fetched = None;
        let retired = self.cpu.retired;
        let before = self.cycles;
        self.cycles += 1;

        // The bus is `self`, so the register file is lifted out for the call and put back.
        let mut cpu = std::mem::replace(&mut self.cpu, Cpu::new());
        if self.cycles >= self.mtimecmp {
            cpu.raise(Interrupt::MachineTimer);
        } else {
            cpu.clear(Interrupt::MachineTimer);
        }
        let result = cpu.step(self);
        self.cpu = cpu;
        let word = self.fetched;
        let jumped = self.cpu.pc != pc.add(4);
        self.record(Step {
            pc: pc.get() as u32,
            word,
            cycle: before,
            wrote: self.cpu.retired != retired && word.is_some_and(is_store),
            jumped,
        });
        if let Err(trap) = result {
            self.trap = Some(trap);
        }
        result
    }

    /// Run until the machine stops, a breakpoint is reached, or `budget` instructions pass.
    ///
    /// Returns the number of instructions executed.
    pub fn run(&mut self, budget: u64, breakpoints: &[u32]) -> u64 {
        let mut done = 0;
        while done < budget && !self.done() {
            if breakpoints.contains(&(self.cpu.pc.get() as u32)) {
                break;
            }
            let before = self.cpu.pc;
            self.step().ok();
            done += 1;
            if self.cpu.pc == before && self.halted.is_none() && self.trap.is_none() {
                // A branch to self: the program spins. One instruction is enough to know.
                break;
            }
        }
        done
    }

    fn record(&mut self, step: Step) {
        if self.steps.len() == TRACE {
            self.steps.remove(0);
        }
        self.steps.push(step);
    }

    /// The word at `addr`, for the memory panel.
    pub fn peek(&mut self, addr: u32) -> u32 {
        self.read32_at(addr)
    }

    fn instruction_at_pc(&self) -> Option<u32> {
        let pc = self.cpu.pc.get();
        if pc & 1 != 0 || !self.windows.memory(u32::try_from(pc).ok()?) {
            return None;
        }
        let permitted = |size| match self.cpu.csrs.pmp.check(isa::pmp::Access::Execute, pc, size) {
            Ok(isa::pmp::Decision::Allow) => true,
            Ok(isa::pmp::Decision::Deny(_)) | Err(isa::pmp::Invalid::AccessRange) => false,
            other => panic!("invalid Pocket PMP state: {other:?}"),
        };
        if !permitted(2) {
            return None;
        }
        let at = usize::try_from(pc).ok()?;
        let half = u16::from_le_bytes(self.ram.get(at..at.checked_add(2)?)?.try_into().ok()?);
        if half & 3 != 3 {
            return Some(u32::from(half));
        }
        if !permitted(4) {
            return None;
        }
        Some(u32::from_le_bytes(self.ram.get(at..at.checked_add(4)?)?.try_into().ok()?))
    }

    /// What the console has said, as text.
    pub fn console(&self) -> String {
        String::from_utf8_lossy(&self.out).into_owned()
    }
}

impl Bus for Machine {
    async fn read8(&mut self, addr: isa::Addr) -> u32 {
        self.read8_at(addr.get() as u32)
    }

    async fn read16(&mut self, addr: isa::Addr) -> u32 {
        self.read16_at(addr.get() as u32)
    }

    async fn read32(&mut self, addr: isa::Addr) -> u32 {
        self.read32_at(addr.get() as u32)
    }

    async fn write8(&mut self, addr: isa::Addr, value: u32) {
        self.write8_at(addr.get() as u32, value)
    }

    async fn write16(&mut self, addr: isa::Addr, value: u32) {
        self.write16_at(addr.get() as u32, value)
    }

    async fn write32(&mut self, addr: isa::Addr, value: u32) {
        self.write32_at(addr.get() as u32, value)
    }

    fn fetched(&mut self, word: u32) {
        self.fetched = Some(word);
    }
}

/// The machine's own memory map, in the plain numbers a bus impl is written in. The ISA's
/// `Bus` is the same three widths behind an [`isa::Addr`]; this is where the address becomes an
/// offset into a `Vec`.
impl Machine {
    fn read8_at(&mut self, addr: u32) -> u32 {
        self.read32_at(addr & !3) >> (8 * (addr & 3)) & 0xff
    }

    fn read16_at(&mut self, addr: u32) -> u32 {
        let word = self.read32_at(addr & !3);
        (word >> (8 * (addr & 2))) & 0xffff
    }

    fn read32_at(&mut self, addr: u32) -> u32 {
        let windows = self.windows;
        if windows.memory(addr) {
            let at = addr as usize;
            return u32::from_le_bytes([
                self.ram[at],
                self.ram[at + 1],
                self.ram[at + 2],
                self.ram[at + 3],
            ]);
        }
        if Windows::holds(windows.timer, addr) {
            // 64-bit mtime, read as two words like the device does.
            let mtime = self.cycles;
            let at = addr - windows.timer.0;
            return if at == windows.mtime {
                mtime as u32
            } else if at == windows.mtime + 4 {
                (mtime >> 32) as u32
            } else if at == windows.mtimecmp {
                self.mtimecmp as u32
            } else if at == windows.mtimecmp + 4 {
                (self.mtimecmp >> 32) as u32
            } else {
                0
            };
        }
        if let Some(mailbox) = windows.mailbox {
            if Windows::holds(mailbox, addr) {
                return self.mailbox[((addr - mailbox.0) / 4) as usize];
            }
        }
        0
    }

    fn write8_at(&mut self, addr: u32, value: u32) {
        let windows = self.windows;
        let byte = (value & 0xff) as u8;
        if windows.memory(addr) {
            self.ram[addr as usize] = byte;
        } else if Windows::holds(windows.exit, addr) {
            self.halted = Some(byte);
        } else if Windows::holds(windows.console, addr) {
            // The console: a write is output, and the only device whose write is visible.
            self.out.push(byte);
        }
    }

    fn write16_at(&mut self, addr: u32, value: u32) {
        self.write8_at(addr, value);
        self.write8_at(addr + 1, value >> 8);
    }

    fn write32_at(&mut self, addr: u32, value: u32) {
        let windows = self.windows;
        let in_mailbox = windows
            .mailbox
            .is_some_and(|mailbox| Windows::holds(mailbox, addr));
        if windows.memory(addr) {
            self.ram[addr as usize..addr as usize + 4].copy_from_slice(&value.to_le_bytes());
        } else if in_mailbox {
            let mailbox = windows.mailbox.unwrap_or((0, 0));
            self.mailbox[((addr - mailbox.0) / 4) as usize] = value;
        } else if Windows::holds(windows.timer, addr) {
            if addr - windows.timer.0 == windows.mtimecmp {
                self.mtimecmp = (self.mtimecmp & !0xffff_ffff) | value as u64;
            } else if addr - windows.timer.0 == windows.mtimecmp + 4 {
                self.mtimecmp = (self.mtimecmp & 0xffff_ffff) | ((value as u64) << 32);
            }
        } else {
            self.write_bytewise(addr, value);
        }
    }

    /// A word written to a device that takes bytes: the exit device and the console.
    fn write_bytewise(&mut self, addr: u32, value: u32) {
        self.write8_at(addr, value);
        self.write8_at(addr + 1, value >> 8);
        self.write8_at(addr + 2, value >> 16);
        self.write8_at(addr + 3, value >> 24);
    }
}

// --- the protocol ---------------------------------------------------------------------------

/// One command line in, one JSON line out.
///
/// `step 3`, `run 1000 0x8000_0010`, `state`, `reset`, `mem 0x8000_0000`, `trace`,
/// `disasm 0x0 8`.
pub fn command(machine: &mut Machine, line: &str) -> String {
    let mut words = line.split_whitespace();
    let verb = words.next().unwrap_or("");
    match verb {
        "reset" => {
            machine.reset();
            state(machine, None)
        }
        "step" => {
            let n: u64 = words.next().and_then(|n| n.parse().ok()).unwrap_or(1);
            for _ in 0..n {
                if machine.done() {
                    break;
                }
                machine.step().ok();
            }
            state(machine, None)
        }
        "run" => {
            let budget: u64 = words.next().and_then(|n| n.parse().ok()).unwrap_or(10_000);
            let breakpoints: Vec<u32> = words.filter_map(hex).collect();
            let ran = machine.run(budget, &breakpoints);
            state(machine, Some(ran))
        }
        "set" => {
            // A register is written by the debugger, not by the program: `set 5 0x2a`. x0 is
            // not a register, it is the number zero, and writing it is a no-op by definition.
            let register = words.next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
            let value = words.next().and_then(hex).unwrap_or(0);
            if register < 32 && register != 0 {
                machine.cpu.regs[register] = value;
            }
            state(machine, None)
        }
        "mem" => {
            let addr = words.next().and_then(hex).unwrap_or(0);
            let word = machine.peek(addr);
            format!("{{\"addr\":{addr},\"word\":{word},\"hex\":\"0x{addr:08x}\",\"wordHex\":\"0x{word:08x}\"}}\n")
        }
        "trace" => trace(machine),
        "disasm" => {
            let addr = words.next().and_then(hex).unwrap_or(0);
            let count: u32 = words
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(8)
                .min(DISASM_MAX);
            disasm(machine, addr, count)
        }
        _ => state(machine, None),
    }
}

fn state(machine: &mut Machine, ran: Option<u64>) -> String {
    let mut out = String::with_capacity(1024);
    out.push('{');
    out.push_str(&format!(
        "\"pc\":{},\"pcHex\":\"0x{:08x}\"",
        machine.cpu.pc.get(),
        machine.cpu.pc.get()
    ));
    out.push_str(",\"regs\":[");
    for (i, value) in machine.cpu.regs.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&value.to_string());
    }
    out.push_str("],\"cycles\":");
    out.push_str(&machine.cycles.to_string());
    out.push_str(",\"retired\":");
    out.push_str(&machine.cpu.retired.to_string());
    out.push_str(",\"halted\":");
    match machine.halted {
        Some(code) => out.push_str(&format!("{code}")),
        None => out.push_str("null"),
    }
    out.push_str(",\"trap\":");
    match machine.trap {
        Some(trap) => out.push_str(&quote(&format!("{trap:?}"))),
        None => out.push_str("null"),
    }
    out.push_str(",\"console\":");
    out.push_str(&quote(&machine.console()));
    let instr = instruction_text(machine.instruction_at_pc());
    out.push_str(",\"instr\":");
    out.push_str(&quote(&instr));
    out.push_str(",\"breakpoint\":false");
    if let Some(ran) = ran {
        out.push_str(&format!(",\"ran\":{ran}"));
    }
    out.push_str("}\n");
    out
}

/// How many instructions one `disasm` may answer with. A window, not a listing.
pub const DISASM_MAX: u32 = 256;

/// The words at `addr`, decoded by the table's own decoder: what the trace would have said had
/// the machine run them. This is the only place a page can see ahead of the pc.
fn disasm(machine: &mut Machine, addr: u32, count: u32) -> String {
    let mut out = String::with_capacity(256);
    out.push_str(&format!(
        "{{\"addr\":{addr},\"addrHex\":\"0x{addr:08x}\",\"instructions\":["
    ));
    for i in 0..count {
        let at = addr.wrapping_add(i * 4);
        let word = machine.peek(at);
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"addr\":{at},\"addrHex\":\"0x{at:08x}\",\"word\":{word},\"wordHex\":\"0x{word:08x}\",\"text\":{}}}",
            quote(&disassemble(word))
        ));
    }
    out.push_str("]}\n");
    out
}

fn trace(machine: &Machine) -> String {
    let mut out = String::from("{\"steps\":[");
    for (i, step) in machine.steps.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"pc\":{},\"pcHex\":\"0x{:08x}\",\"cycle\":{},\"instr\":{},\"wrote\":{},\"jumped\":{}}}",
            step.pc,
            step.pc,
            step.cycle,
            quote(&instruction_text(step.word)),
            step.wrote,
            step.jumped
        ));
    }
    out.push_str("]}\n");
    out
}

fn instruction_text(word: Option<u32>) -> String {
    match word {
        None => "<unknown>".to_string(),
        Some(word) if word & 3 != 3 => match isa::expand(word as u16) {
            Some(instr) => instr.to_string(),
            None => format!("{word:04x} .hword"),
        },
        Some(word) => disassemble(word),
    }
}

fn is_store(word: u32) -> bool {
    if word & 3 != 3 {
        matches!(isa::expand(word as u16), Some(isa::Instr::Store { .. }))
    } else {
        word & 0x7f == 0x23
    }
}

fn hex(text: &str) -> Option<u32> {
    let text = text.trim_start_matches("0x");
    u32::from_str_radix(text, 16).ok()
}

fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many instructions a test may run before it gives up on the image. A debugger test says
    /// nothing about *which* program is in the RAM, so this is only a guard against a hang.
    const BUDGET: u64 = 1_000_000;

    #[test]
    fn the_image_runs_to_its_end() {
        let mut machine = Machine::new();
        machine.run(BUDGET, &[]);
        assert!(machine.trap.is_none(), "the image does not trap");
        assert_eq!(
            machine.halted,
            Some(0),
            "the image ends by writing the exit device, which is the kernel's contract"
        );
        assert!(
            !machine.console().is_empty(),
            "and it says something on the way"
        );
    }

    #[test]
    fn a_breakpoint_stops_before_the_instruction() {
        let mut machine = Machine::new();
        // One word in, whichever program is in the image: the point is the *stop*, not the address.
        let target = 4;
        let ran = machine.run(BUDGET, &[target]);
        assert_eq!(machine.cpu.pc.get(), target as u64);
        assert_eq!(ran, 1, "the instruction at zero ran, and nothing else");
    }

    #[test]
    fn reset_clears_the_registers_and_the_console() {
        let mut machine = Machine::new();
        machine.run(10_000, &[]);
        machine.reset();
        assert_eq!(machine.cpu.pc.get(), 0);
        assert_eq!(machine.cpu.regs, [0; 32]);
        assert_eq!(machine.console(), "");
        assert_eq!(machine.halted, None);
    }

    #[test]
    fn explicit_image_is_loaded_and_padded() {
        let mut machine = Machine::with_image(&[0x13, 0, 0, 0]);
        assert_eq!(machine.peek(0), 0x13);
        assert_eq!(machine.peek(4), 0);
        machine.step().unwrap();
        machine.reset();
        assert_eq!(machine.cpu.pc.get(), 0);
        assert_eq!(machine.peek(0), 0x13);
    }

    #[test]
    fn machine_code_and_data_ranges_can_be_enforced_separately() {
        use hal::protection::{pmp, PolicyRequest, Region};
        let regions: Vec<_> = ["memory", "dataram"].into_iter().map(|key| {
            let r = Built::REGIONS.iter().find(|r| r.capability.key == key).unwrap();
            PolicyRequest {
                region: Region::new(r.base.get(), r.size as u64).unwrap(),
                rights: r.rights.unwrap(),
                context: pmp::Context::MachineLocked,
            }
        }).collect();
        let policy = pmp::encode(&regions, isa::pmp::ENTRIES, true).unwrap();
        assert_eq!(policy.len, 2);
        let store = isa::Instr::Store {
            k: isa::Store::W,
            base: isa::Xreg::new(1),
            src: isa::Xreg::new(2),
            offset: isa::Simm(0),
        }.encode();
        let mut machine = Machine::with_image(&store.to_le_bytes());
        for (i, entry) in policy.entries[..policy.len].iter().enumerate() {
            machine.cpu.csrs.write(isa::Csr::from_address(isa::pmp::ADDRESS_BASE + i as u32).unwrap(), entry.addr as u32);
        }
        let cfg = u32::from(policy.entries[0].cfg) | (u32::from(policy.entries[1].cfg) << 8);
        machine.cpu.csrs.write(isa::Csr::from_address(isa::pmp::CONFIG_BASE).unwrap(), cfg);
        machine.cpu.regs[1] = machine.windows.data.0;
        machine.cpu.regs[2] = 0x1234_5678;
        machine.step().unwrap();
        assert_eq!(machine.peek(machine.windows.data.0), 0x1234_5678);
        machine.cpu.pc = isa::Addr(0);
        machine.cpu.regs[1] = machine.windows.ram.0;
        assert_eq!(machine.step(), Err(Trap::StoreAccessFault(isa::Addr(u64::from(machine.windows.ram.0)))));
        assert_eq!(machine.peek(machine.windows.ram.0), store);
        machine.trap = None;
        machine.cpu.pc = isa::Addr(u64::from(machine.windows.data.0));
        assert_eq!(machine.step(), Err(Trap::InstructionAccessFault(isa::Addr(u64::from(machine.windows.data.0)))));
    }

    #[test]
    fn denied_console_store_reports_fault_without_output_or_write_trace() {
        let store = isa::Instr::Store {
            k: isa::Store::B,
            base: isa::Xreg::new(1),
            src: isa::Xreg::new(2),
            offset: isa::Simm(0),
        }.encode();
        let mut machine = Machine::with_image(&store.to_le_bytes());
        let addr = machine.windows.console.0;
        machine.cpu.regs[1] = addr;
        machine.cpu.regs[2] = b'X' as u32;
        machine.cpu.csrs.write(
            isa::Csr::from_address(isa::pmp::ADDRESS_BASE).unwrap(), addr >> 2,
        );
        machine.cpu.csrs.write(
            isa::Csr::from_address(isa::pmp::CONFIG_BASE).unwrap(), 0x90,
        );
        assert_eq!(machine.step(), Err(Trap::StoreAccessFault(isa::Addr(u64::from(addr)))));
        assert!(machine.console().is_empty());
        assert!(!machine.steps.last().unwrap().wrote);
        let state = command(&mut machine, "state");
        assert!(state.contains("StoreAccessFault"), "{state}");
    }

    #[test]
    fn denied_fetch_at_end_of_ram_has_no_instruction() {
        let mut machine = Machine::with_image(&[]);
        let pc = machine.windows.ram.0 + machine.windows.ram.1 - 2;
        machine.cpu.pc = isa::Addr(u64::from(pc));
        machine.cpu.csrs.write(
            isa::Csr::from_address(isa::pmp::ADDRESS_BASE).unwrap(),
            (pc & !3) >> 2,
        );
        machine.cpu.csrs.write(
            isa::Csr::from_address(isa::pmp::CONFIG_BASE).unwrap(),
            0x90,
        );
        assert_eq!(
            machine.step(),
            Err(Trap::InstructionAccessFault(isa::Addr(u64::from(pc))))
        );
        assert_eq!(machine.cpu.pc.word(), pc);
        assert_eq!(machine.cpu.retired, 0);
        assert!(!machine.steps.last().unwrap().wrote);
        assert!(trace(&machine).contains("\"instr\":\"<unknown>\""));
        assert!(command(&mut machine, "state").contains("\"instr\":\"<unknown>\""));
    }

    #[test]
    fn trace_records_only_complete_fetches() {
        let mut machine = Machine::with_image(&0x0010_0093u32.to_le_bytes());
        assert!(command(&mut machine, "state").contains("addi x1, x0, 1"));
        machine.step().unwrap();
        assert_eq!(machine.steps[0].word, Some(0x0010_0093));
        assert!(trace(&machine).contains("addi x1, x0, 1"));

        let pc = machine.windows.ram.0 + machine.windows.ram.1 - 2;
        let mut machine = Machine::with_image(&[]);
        machine.ram[pc as usize..pc as usize + 2].copy_from_slice(&0x0001u16.to_le_bytes());
        machine.cpu.pc = isa::Addr(u64::from(pc));
        machine.step().unwrap();
        assert_eq!(machine.steps[0].word, Some(1));
        assert!(trace(&machine).contains("addi"));

        let mut machine = Machine::with_image(&[]);
        machine.ram[pc as usize..pc as usize + 2].copy_from_slice(&0x0013u16.to_le_bytes());
        machine.cpu.pc = isa::Addr(u64::from(pc));
        machine.cpu.csrs.write(
            isa::Csr::from_address(isa::pmp::ADDRESS_BASE).unwrap(),
            (pc & !3) >> 2,
        );
        machine.cpu.csrs.write(
            isa::Csr::from_address(isa::pmp::CONFIG_BASE).unwrap(),
            0x94,
        );
        assert!(command(&mut machine, "state").contains("\"instr\":\"<unknown>\""));
        machine.cpu.csrs.mtvec = 0x100;
        machine.step().unwrap();
        assert_eq!((machine.cpu.csrs.mcause, machine.cpu.csrs.mtval, machine.cpu.csrs.mepc), (1, pc, pc));
        assert_eq!(machine.steps[0].word, None);
        assert!(trace(&machine).contains("\"instr\":\"<unknown>\""));
    }

    #[test]
    fn automatic_instruction_preview_does_not_read_devices() {
        let mut machine = Machine::with_image(&[]);
        machine.cpu.pc = isa::Addr(u64::from(machine.windows.timer.0));
        assert!(command(&mut machine, "state").contains("\"instr\":\"<unknown>\""));
        assert!(machine.steps.is_empty());
    }

    #[test]
    fn the_trace_is_a_window_of_consecutive_instructions() {
        let mut machine = Machine::new();
        machine.run(BUDGET, &[]);
        assert!(machine.steps.len() <= TRACE);
        assert!(!machine.steps.is_empty(), "the image ran something");
        // A window, not a log: every step is the one before it plus a cycle, and the last is the
        // instruction the machine stopped on. That holds for any image.
        for pair in machine.steps.windows(2) {
            assert_eq!(pair[0].cycle + 1, pair[1].cycle);
        }
        assert_eq!(
            machine.steps.last().map(|step| step.cycle + 1),
            Some(machine.cycles),
            "the window ends on the last instruction that ran"
        );
    }

    #[test]
    fn the_debugger_can_write_a_register_and_not_x0() {
        let mut machine = Machine::new();
        command(&mut machine, "set 5 0x2a");
        assert_eq!(machine.cpu.regs[5], 42);
        command(&mut machine, "set 0 0xffff_ffff");
        assert_eq!(machine.cpu.regs[0], 0, "x0 is the number zero");
    }

    #[test]
    fn a_mailbox_word_survives_a_round_trip() {
        let mut machine = Machine::new();
        let base = machine
            .windows
            .mailbox
            .expect("the machine declares a mailbox")
            .0;
        machine.write32_at(base + 8, 0xdead_beef);
        assert_eq!(machine.read32_at(base + 8), 0xdead_beef);
    }

    #[test]
    fn every_command_answers_with_one_line_of_json() {
        let mut machine = Machine::new();
        for line in [
            "state",
            "step 3",
            "run 100",
            "mem 0x0",
            "set 5 0x2a",
            "trace",
            "disasm 0x0 3",
            "reset",
        ] {
            let out = command(&mut machine, line);
            assert_eq!(out.matches('\n').count(), 1, "{line} answered with {out:?}");
            assert!(out.starts_with('{') && out.trim_end().ends_with('}'));
        }
    }

    #[test]
    fn a_disassembly_window_reads_ahead_of_the_pc() {
        let mut machine = Machine::new();
        // The expectation is the image and the decoder, not a copy of either: whatever word is at
        // address 0 is the word the window must show, spelled the way the ISA spells it.
        let first = machine.peek(0);
        let out = command(&mut machine, "disasm 0x0 3");
        assert!(
            out.contains(&format!("\"text\":\"{}\"", disassemble(first))),
            "{out}"
        );
        assert!(out.contains("\"addrHex\":\"0x00000008\""), "{out}");
        assert!(out.contains(&format!("\"wordHex\":\"0x{:08x}\"", machine.peek(8))));
        // A window is capped, so one request cannot ask for the whole address space.
        let capped = command(&mut machine, "disasm 0 100000");
        assert_eq!(capped.matches("\"addrHex\":").count(), DISASM_MAX as usize + 1);
    }
}
