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

/// Write a byte and the machine halts with it as its exit code. How a testbench learns that a program finished, and whether it liked the answer.
pub const EXIT_BASE: u32 = 0x8000_1000;
pub const EXIT_SIZE: u32 = 0x0000_1000;

/// Sixteen shared 32-bit words. The first thing two cores will need from each other.
pub const MAILBOX_BASE: u32 = 0x8008_0000;
pub const MAILBOX_SIZE: u32 = 0x0000_1000;

/// 64 MiB behind the SDRAM controller: 4 banks x 8192 rows x 1024 columns x 16 bit.
pub const SDRAM_BASE: u32 = 0x9000_0000;
pub const SDRAM_SIZE: u32 = 0x0400_0000;

/// The CPU, the bus and every device on it run here.
pub const CLK_CORE_HZ: u32 = 74250000;

/// The video generator only. It talks to the CPU through the framebuffer.
pub const CLK_PIXEL_HZ: u32 = 12288000;

/// Machine timer interrupt; mcause reads 0x8000_0007.
pub const IRQ_TIMER: u32 = 7;
