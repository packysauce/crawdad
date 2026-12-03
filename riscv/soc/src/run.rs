//! The ISA simulator as a runner: a program in, the state it ends with out.
//!
//! Every bench that calls `riscv/isa` the reference goes through here, so a generated vector and a
//! random program cannot disagree about what *running* means. The memory comes back too: a
//! program with stores in it has left the only honest oracle for what landed.

use isa::{Addr, Bus, Cpu, Interrupt, Reply};

/// A flat memory: enough for a program, and an oracle for what was written.
pub struct Ram(pub Vec<u8>);

impl Bus for Ram {
    // One edge a transaction: this is a flat array, and the point of the buffer is the answer.
    fn read8(&mut self, a: Addr) -> Reply {
        Reply::now(self.0[a.get() as usize] as u32)
    }
    fn read16(&mut self, a: Addr) -> Reply {
        let a = a.get() as usize;
        Reply::now(u16::from_le_bytes([self.0[a], self.0[a + 1]]) as u32)
    }
    fn read32(&mut self, a: Addr) -> Reply {
        let a = a.get() as usize;
        Reply::now(u32::from_le_bytes(self.0[a..a + 4].try_into().unwrap()))
    }
    fn write8(&mut self, a: Addr, v: u32) -> u64 {
        self.0[a.get() as usize] = v as u8;
        1
    }
    fn write16(&mut self, a: Addr, v: u32) -> u64 {
        let a = a.get() as usize;
        self.0[a..a + 2].copy_from_slice(&(v as u16).to_le_bytes());
        1
    }
    fn write32(&mut self, a: Addr, v: u32) -> u64 {
        let a = a.get() as usize;
        self.0[a..a + 4].copy_from_slice(&v.to_le_bytes());
        1
    }
}

/// Step until the pc leaves the program, not a fixed number of times: a program with a loop in it
/// executes more instructions than it has words, and counting words would cut the tail off. The
/// budget is the guard against a program that never leaves.
///
/// `irq` holds the machine timer asserted from reset, which is what a device with a level output
/// does; the simulator's `mip` is a register, so it is set once and stays set until software
/// disarms `mie`.
pub struct Ended {
    pub regs: [u32; 32],
    pub bytes: Vec<u8>,
    /// Instructions retired, which is how many `rvfi_valid` pulses a correct core produces.
    pub retired: u64,
}

pub fn simulate(words: &[u32], irq: bool) -> Ended {
    let mut bytes = vec![0u8; 0x1000];
    for (i, w) in words.iter().enumerate() {
        bytes[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    let mut bus = Ram(bytes);
    let mut cpu = Cpu::new();
    if irq {
        cpu.raise(Interrupt::MachineTimer);
    }
    let end = (words.len() * 4) as u64;
    let mut budget = 10_000;
    while cpu.pc.get() < end {
        assert!(
            budget > 0,
            "the program never leaves its own words (stuck at {:#x})",
            cpu.pc.get()
        );
        cpu.step(&mut bus).expect("the program does not trap");
        budget -= 1;
    }
    Ended {
        regs: cpu.regs,
        bytes: bus.0,
        retired: cpu.retired,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The runner says what a program leaves behind, and refuses to run one that never ends.
    #[test]
    fn a_program_that_loops_forever_is_caught() {
        // `jal x0, 0` is a branch to itself.
        let forever = [0x0000_006fu32];
        let caught = std::panic::catch_unwind(|| simulate(&forever, false));
        assert!(caught.is_err(), "a self-branch must not run for ever");
    }

    #[test]
    fn a_program_that_writes_a_byte_leaves_it() {
        // addi x1, x0, 0x400; addi x2, x0, 0x7f; sb x2, 0(x1)
        let words = [0x4000_0093, 0x07f0_0113, 0x0020_8023];
        let ended = simulate(&words, false);
        assert_eq!(ended.bytes[0x400], 0x7f);
        assert_eq!(ended.retired, 3);
    }
}
