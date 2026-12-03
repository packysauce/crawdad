//! Run the built kernel in the ISA simulator and interrupt a foreground console line.

use isa::{Addr, Bus, Cpu, Interrupt};
use soc::{
    CONSOLE0_BASE, DATARAM0_BASE, DATARAM0_SIZE, EXIT0_BASE, MEMORY0_SIZE, TIMER0_BASE,
    TIMER0_MTIME, TIMER0_MTIMECMP,
};

struct Machine {
    memory: Vec<u8>,
    time: u64,
    compare: u64,
    deliver_irq: bool,
    interrupts_taken: usize,
    compare_writes: Vec<(u32, u32)>,
    output: Vec<u8>,
    exit: Option<u8>,
    lowest_sp: u32,
}

impl Machine {
    fn new(image: &[u8]) -> Self {
        assert!(image.len() <= (DATARAM0_BASE + DATARAM0_SIZE) as usize);
        assert!(image.len() > DATARAM0_BASE as usize, "image must initialize data RAM");
        let mut memory = vec![0; (DATARAM0_BASE + DATARAM0_SIZE) as usize];
        memory[DATARAM0_BASE as usize..].fill(0xa5);
        memory[..MEMORY0_SIZE as usize].copy_from_slice(&image[..MEMORY0_SIZE as usize]);
        memory[DATARAM0_BASE as usize..image.len()]
            .copy_from_slice(&image[DATARAM0_BASE as usize..]);
        Self {
            memory,
            time: 0,
            compare: u64::MAX,
            deliver_irq: false,
            interrupts_taken: 0,
            compare_writes: Vec::new(),
            output: Vec::new(),
            exit: None,
            lowest_sp: u32::MAX,
        }
    }

    fn word(&self, address: u32) -> u32 {
        let at = address as usize;
        u32::from_le_bytes(self.memory[at..at + 4].try_into().unwrap())
    }

    fn step(&mut self, cpu: &mut Cpu) {
        if self.deliver_irq && self.time >= self.compare {
            cpu.raise(Interrupt::MachineTimer);
        } else {
            cpu.clear(Interrupt::MachineTimer);
        }
        if cpu.csrs.taken() == Some(Interrupt::MachineTimer) {
            self.interrupts_taken += 1;
        }
        cpu.step(self).expect("kernel instruction");
        if cpu.regs[2] != 0 {
            self.lowest_sp = self.lowest_sp.min(cpu.regs[2]);
        }
        self.time += 1;
    }
}

impl Bus for Machine {
    async fn read8(&mut self, address: Addr) -> u32 {
        self.memory[address.get() as usize] as u32
    }

    async fn read16(&mut self, address: Addr) -> u32 {
        let at = address.get() as usize;
        u16::from_le_bytes(self.memory[at..at + 2].try_into().unwrap()) as u32
    }

    async fn read32(&mut self, address: Addr) -> u32 {
        let a = address.word();
        match a.checked_sub(TIMER0_BASE) {
            Some(TIMER0_MTIME) => self.time as u32,
            Some(offset) if offset == TIMER0_MTIME + 4 => (self.time >> 32) as u32,
            Some(TIMER0_MTIMECMP) => self.compare as u32,
            Some(offset) if offset == TIMER0_MTIMECMP + 4 => (self.compare >> 32) as u32,
            _ => self.word(a),
        }
    }

    async fn write8(&mut self, address: Addr, value: u32) {
        match address.word() {
            CONSOLE0_BASE => self.output.push(value as u8),
            EXIT0_BASE => self.exit = Some(value as u8),
            a => self.memory[a as usize] = value as u8,
        }
    }

    async fn write16(&mut self, address: Addr, value: u32) {
        let at = address.get() as usize;
        self.memory[at..at + 2].copy_from_slice(&(value as u16).to_le_bytes());
    }

    async fn write32(&mut self, address: Addr, value: u32) {
        let a = address.word();
        match a.checked_sub(TIMER0_BASE) {
            Some(TIMER0_MTIMECMP) => {
                self.compare_writes.push((TIMER0_MTIMECMP, value));
                self.compare = (self.compare & !(u32::MAX as u64)) | value as u64
            }
            Some(offset) if offset == TIMER0_MTIMECMP + 4 => {
                self.compare_writes.push((offset, value));
                self.compare = (self.compare & u32::MAX as u64) | ((value as u64) << 32)
            }
            _ => {
                let at = a as usize;
                self.memory[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
    }
}

fn main() {
    let image = std::fs::read("riscv/build/kernel.bin").expect("build the kernel first");
    let mut machine = Machine::new(&image);
    let mut cpu = Cpu::new();
    let mut budget = 1_000_000;

    // Hold off the device line until a foreground byte has actually reached the console.
    while machine.output.is_empty() && machine.exit.is_none() && budget > 0 {
        machine.step(&mut cpu);
        budget -= 1;
    }
    assert_eq!(machine.output, b"H", "interrupt between foreground bytes");
    assert!(cpu.regs[2] > DATARAM0_BASE && cpu.regs[2] <= DATARAM0_BASE + DATARAM0_SIZE);
    assert!(cpu.csrs.mstatus.interrupts_enabled());
    let foreground = cpu.regs;
    for (index, register) in cpu.regs.iter_mut().enumerate().skip(1) {
        if index != 2 {
            *register = 0x1234_0000 | index as u32;
        }
    }
    let interrupted = cpu.regs;
    let pc = cpu.pc.word();
    let sp = interrupted[2];
    assert_eq!(sp & 15, 0, "interrupted stack alignment");
    machine.deliver_irq = true;
    machine.compare = machine.time;
    machine.step(&mut cpu);
    assert_eq!(
        cpu.pc.word(),
        cpu.csrs.mtvec,
        "entered the installed kernel vector"
    );
    assert_eq!(cpu.csrs.mepc, pc);
    assert_eq!(cpu.csrs.mcause, Interrupt::MachineTimer.cause());

    while machine.word(cpu.pc.word()) != 0x3020_0073 && budget > 0 {
        machine.step(&mut cpu);
        budget -= 1;
    }
    assert!(budget > 0, "kernel handler did not reach mret");
    assert_eq!(
        machine.output, b"H",
        "the interrupt must not split the foreground line"
    );
    let frame = sp - 144;
    for (index, expected) in interrupted.iter().enumerate() {
        assert_eq!(
            machine.word(frame + 4 * index as u32),
            *expected,
            "saved x{index}"
        );
    }
    assert_eq!(machine.word(frame + 128), pc, "saved mepc");
    machine.step(&mut cpu);
    assert_eq!(
        cpu.pc.word(),
        pc,
        "mret resumes the interrupted instruction"
    );
    assert_eq!(cpu.csrs.mepc, pc, "mepc survives the handler");
    for (index, expected) in interrupted.iter().enumerate() {
        assert_eq!(cpu.regs[index], *expected, "restored x{index}");
    }
    assert!(cpu.csrs.mstatus.interrupts_enabled(), "mret restores MIE");
    cpu.regs = foreground;

    // Interrupt again while the first queued heartbeat is being written. The first interrupt
    // landed between foreground bytes; its heartbeat must be delivered while tasks still run.
    while !machine.output.ends_with(b"\nt") && machine.exit.is_none() && budget > 0 {
        machine.step(&mut cpu);
        budget -= 1;
    }
    assert_eq!(
        machine.output, b"Hi\nt",
        "heartbeat must run before the next task line"
    );
    machine.compare = machine.time;
    machine.step(&mut cpu);
    assert_eq!(
        machine.interrupts_taken, 2,
        "interrupt during heartbeat output"
    );

    // Inject an interrupt immediately before shutdown masks MIE, then assert the timer line
    // again after the mask. The queued handler must be drained and no new handler may race exit.
    const DISABLE_MIE: u32 = 0x3004_7073;
    while !(machine.word(cpu.pc.word()) == DISABLE_MIE && cpu.csrs.mstatus.interrupts_enabled())
        && machine.exit.is_none()
        && budget > 0
    {
        machine.step(&mut cpu);
        budget -= 1;
    }
    assert!(
        budget > 0 && machine.exit.is_none(),
        "shutdown must mask interrupts"
    );
    let shutdown_pc = cpu.pc.word();
    machine.compare = machine.time;
    let taken_before_shutdown = machine.interrupts_taken;
    machine.step(&mut cpu);
    assert_eq!(machine.interrupts_taken, taken_before_shutdown + 1);
    while cpu.pc.word() != shutdown_pc && budget > 0 {
        machine.step(&mut cpu);
        budget -= 1;
    }
    assert!(budget > 0, "shutdown interrupt must return");
    machine.step(&mut cpu);
    assert!(
        !cpu.csrs.mstatus.interrupts_enabled(),
        "shutdown must keep MIE closed"
    );
    let taken_at_shutdown = machine.interrupts_taken;
    machine.compare = machine.time;
    while machine.exit.is_none() && budget > 0 {
        machine.step(&mut cpu);
        budget -= 1;
    }
    assert_eq!(machine.exit, Some(0), "kernel must exit normally");
    assert!(
        machine.lowest_sp >= DATARAM0_BASE + DATARAM0_SIZE - soc::machine::KERNEL_STACK_RESERVE,
        "kernel and trap stack exceeded the reserved stack range: {:#x}",
        machine.lowest_sp
    );
    assert_eq!(
        machine.interrupts_taken, taken_at_shutdown,
        "no interrupt may race final drain"
    );
    let output = std::str::from_utf8(&machine.output).expect("console UTF-8");
    assert!(
        output.starts_with("Hi\n"),
        "first line was split: {output:?}"
    );
    let lines: Vec<_> = output.lines().collect();
    let foreground: Vec<_> = lines
        .iter()
        .copied()
        .filter(|line| *line != "tick")
        .collect();
    assert_eq!(foreground.len(), 7, "unexpected console lines: {output:?}");
    assert_eq!(&foreground[..6], ["Hi", "beat", "Hi", "Hi", "beat", "beat"]);
    assert!(
        foreground[6].starts_with("ran ") && foreground[6].ends_with(" polls"),
        "{output:?}"
    );
    let report = lines
        .iter()
        .position(|line| line.starts_with("ran "))
        .unwrap();
    assert!(
        lines[..report]
            .iter()
            .filter(|line| **line == "tick")
            .count()
            >= 2,
        "both interrupts must be delivered during the workload: {output:?}"
    );
    assert!(output.ends_with('\n'), "partial console line: {output:?}");
    assert_eq!(
        lines.len() - 7,
        machine.interrupts_taken,
        "lost a heartbeat"
    );
    assert_eq!(
        machine.compare_writes.len(),
        3 * (machine.interrupts_taken + 1)
    );
    for writes in machine.compare_writes.chunks_exact(3) {
        assert_eq!(writes[0], (TIMER0_MTIMECMP + 4, u32::MAX));
        assert_eq!(writes[1].0, TIMER0_MTIMECMP);
        assert_eq!(writes[2].0, TIMER0_MTIMECMP + 4);
    }
    println!("--- console: {output:?}");
    println!("RESULT: PASS - kernel trap frame, mret and serialized heartbeat");
}
