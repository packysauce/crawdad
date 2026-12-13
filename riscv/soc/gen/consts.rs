// Generated from riscv/soc/src/machine.rs by the `machine` crate — do not edit.
//
// A 32-bit RISC-V machine on a Cyclone V. One address space, a handful of devices, no
// memory management: the kernel is trusted and so is everything it runs.

/// System memory: a window with no register map of its own.
pub const MEMORY0_BASE: u32 = 0x0000_0000;
pub const MEMORY0_SIZE: u32 = 0x0000_2000;
/// Requested policy; not evidence of hardware enforcement.
pub const MEMORY0_RIGHTS: crate::machine::Rights = crate::machine::Rights::new(true, false, true);

/// The text layer: the top 320x120 of the 320x240 picture, one bit per pixel, 40 bytes a row. Text, not a picture: 40 columns of 15 8x8 cells is 4,800 bytes, which fits the block RAM this machine has, where a 320x240 8bpp buffer (76,800 bytes) would have to live in the DRAM window nothing answers yet. The kernel draws the glyphs and the video reads one bit per pixel; a font in the pixel domain would be a ROM and a fetch per pixel that the kernel could not change. The bottom half of the picture stays the video's gradient, so a broken scanout cannot hide behind the text. Its own generated memory answers here and starts blank; what is missing is the other end, the video entity reading it, which is the next slice.
pub const FRAMEBUFFER0_BASE: u32 = 0x0000_2000;
pub const FRAMEBUFFER0_SIZE: u32 = 0x0000_2000;
/// Requested policy; not evidence of hardware enforcement.
pub const FRAMEBUFFER0_RIGHTS: crate::machine::Rights = crate::machine::Rights::new(false, true, false);

/// Writable kernel data and stack, physically separate from the program RAM.
pub const DATARAM0_BASE: u32 = 0x0000_4000;
pub const DATARAM0_SIZE: u32 = 0x0000_2000;
/// Requested policy; not evidence of hardware enforcement.
pub const DATARAM0_RIGHTS: crate::machine::Rights = crate::machine::Rights::new(true, true, false);

/// Console.
pub const CONSOLE0_BASE: u32 = 0x8000_0000;
pub const CONSOLE0_SIZE: u32 = 0x0000_1000;
/// Requested policy; not evidence of hardware enforcement.
pub const CONSOLE0_RIGHTS: crate::machine::Rights = crate::machine::Rights::new(false, true, false);

/// CLINT-shaped 64-bit counter and compare register.
pub const TIMER0_BASE: u32 = 0x8004_0000;
pub const TIMER0_SIZE: u32 = 0x0000_1000;
/// Requested policy; not evidence of hardware enforcement.
pub const TIMER0_RIGHTS: crate::machine::Rights = crate::machine::Rights::new(true, true, false);

/// Free-running counter, incremented every clock
pub const TIMER0_MTIME: u32 = 0x0000_0000;

/// The timer interrupts when mtime >= mtimecmp
pub const TIMER0_MTIMECMP: u32 = 0x0000_0008;

/// Write a byte and the machine halts with it as its exit code.
pub const EXIT0_BASE: u32 = 0x8000_1000;
pub const EXIT0_SIZE: u32 = 0x0000_1000;
/// Requested policy; not evidence of hardware enforcement.
pub const EXIT0_RIGHTS: crate::machine::Rights = crate::machine::Rights::new(false, true, false);

/// Sixteen shared 32-bit words.
pub const MAILBOX0_BASE: u32 = 0x8008_0000;
pub const MAILBOX0_SIZE: u32 = 0x0000_1000;
/// Requested policy; not evidence of hardware enforcement.
pub const MAILBOX0_RIGHTS: crate::machine::Rights = crate::machine::Rights::new(true, true, false);

/// The pad: which buttons a person is holding, and which ones they just pressed. The one device on this machine whose input does not come from the bus. `pocket` has a `keys` port, the carrier drives it from the APF's `cont1_key`, and the bus hands it to the device whose row says `pad` — this one. Everything else about it is a register, so a kernel reads it the way it reads anything: the word is the buttons pressed *since the last read*, and reading clears it. A press is an edge, not a level, because that is what a keyboard is: holding a key is not typing it again. The device keeps last cycle's word and ORs the rises into the pending register, which is also the interrupt — so a kernel that never reads the word is interrupted once per press rather than once per clock.
pub const INPUT0_BASE: u32 = 0x800C_0000;
pub const INPUT0_SIZE: u32 = 0x0000_1000;
/// Requested policy; not evidence of hardware enforcement.
pub const INPUT0_RIGHTS: crate::machine::Rights = crate::machine::Rights::new(true, false, false);

/// Buttons pressed since this was last read. Sixteen bits, one per button; reading clears it
pub const INPUT0_KEYS: u32 = 0x0000_0000;

/// System memory: a window with no register map of its own.
pub const MEMORY1_BASE: u32 = 0x9000_0000;
pub const MEMORY1_SIZE: u32 = 0x0400_0000;
/// Requested policy; not evidence of hardware enforcement.
pub const MEMORY1_RIGHTS: crate::machine::Rights = crate::machine::Rights::new(true, true, false);

/// The CPU, the bus and every device on it run here.
pub const CLK_CORE_HZ: u32 = 74250000;

/// The video generator only. It talks to the CPU through the framebuffer.
pub const CLK_PIXEL_HZ: u32 = 12288000;

/// Layout timer interrupt; mcause reads 0x8000_0007.
pub const IRQ_TIMER: u32 = 7;

/// A button was pressed: mcause reads 0x8000_000b, and the word says which.
pub const IRQ_INPUT: u32 = 11;
