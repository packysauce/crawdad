// Generated from riscv/machine/src/spec.rs by the `machine` crate — do not edit.
//
// A 32-bit RISC-V machine on a Cyclone V. One address space, a handful of devices, no
// memory management: the kernel is trusted and so is everything it runs.

/// 16 KiB of block RAM. Reset vector, stacks, and the first programs.
pub const BRAM_BASE: u32 = 0x0000_0000;
pub const BRAM_SIZE: u32 = 0x0000_4000;

/// Write a byte, the testbench prints it. The only output device until the framebuffer console exists.
pub const CONSOLE_BASE: u32 = 0x8000_0000;
pub const CONSOLE_SIZE: u32 = 0x0000_1000;

/// CLINT-shaped 64-bit counter and compare register.
pub const TIMER_BASE: u32 = 0x8004_0000;
pub const TIMER_SIZE: u32 = 0x0000_1000;

/// Free-running counter, incremented every clock.
pub const TIMER_MTIME: u32 = 0x0000_0000;

/// The timer interrupts when mtime >= mtimecmp.
pub const TIMER_MTIMECMP: u32 = 0x0000_0008;

/// 64 MiB behind the SDRAM controller: 4 banks x 8192 rows x 1024 columns x 16 bit.
pub const SDRAM_BASE: u32 = 0x9000_0000;
pub const SDRAM_SIZE: u32 = 0x0400_0000;

/// Machine timer interrupt; mcause reads 0x8000_0007.
pub const IRQ_TIMER: u32 = 7;
