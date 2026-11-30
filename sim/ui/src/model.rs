//! What the workbench drives.
//!
//! The window talks to a [`Target`], not to Verilator directly: stepping it returns a
//! [`Snapshot`], and everything the panels draw comes from that. The real implementation is
//! the Verilator model (see `riscv/vsim`); [`Stub`] is the one the tests use, replaying what
//! the kernel does so the workbench can be developed and proven without a C++ build.

/// One step's worth of truth.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub cycles: u64,
    /// The byte the console emitted this step, if any.
    pub tx: Option<u8>,
    pub halted: bool,
    pub exit_code: u8,
    pub trap: bool,
}

/// A machine the workbench can clock.
pub trait Target {
    /// One clock cycle.
    fn step(&mut self) -> Snapshot;
    /// Start again from reset.
    fn reset(&mut self);
}

/// Replays the first program: `Hi\n`, then a halt with code 0 at cycle 73.
pub struct Stub {
    cycles: u64,
    script: &'static [Option<u8>],
    halted: bool,
}

impl Stub {
    pub fn new() -> Stub {
        // One byte every few cycles, roughly where the real machine emits them.
        Stub {
            cycles: 0,
            script: &[
                None,
                None,
                Some(b'H'),
                None,
                None,
                Some(b'i'),
                None,
                Some(b'\n'),
            ],
            halted: false,
        }
    }
}

impl Default for Stub {
    fn default() -> Self {
        Self::new()
    }
}

impl Target for Stub {
    fn step(&mut self) -> Snapshot {
        self.cycles += 1;
        if self.halted {
            return Snapshot {
                cycles: self.cycles,
                halted: true,
                ..Snapshot::default()
            };
        }
        if self.cycles >= 73 {
            self.halted = true;
            return Snapshot {
                cycles: self.cycles,
                halted: true,
                exit_code: 0,
                ..Snapshot::default()
            };
        }
        let tx = self.script.get(self.cycles as usize).copied().flatten();
        Snapshot {
            cycles: self.cycles,
            tx,
            ..Snapshot::default()
        }
    }

    fn reset(&mut self) {
        self.cycles = 0;
        self.halted = false;
    }
}
