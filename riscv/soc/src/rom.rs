//! The program the machine runs first.
//!
//! Hand-assembled RV32I, because the machine has no loaders yet and the ROM is baked into the
//! bitstream. It writes a greeting to the console and then halts with an exit code, which is
//! the smallest thing that proves the CPU, the bus and two devices agree.

/// RV32I encodings, spelled out so the program below reads like assembly.
const fn lui(rd: u32, imm20: u32) -> u32 {
    (imm20 << 12) | (rd << 7) | 0x37
}

const fn addi(rd: u32, rs1: u32, imm: i32) -> u32 {
    ((imm as u32 & 0xfff) << 20) | (rs1 << 15) | (rd << 7) | 0x13
}

const fn sb(rs2: u32, rs1: u32, imm: i32) -> u32 {
    let imm = imm as u32 & 0xfff;
    ((imm >> 5) << 25) | (rs2 << 20) | (rs1 << 15) | ((imm & 0x1f) << 7) | 0x23
}

/// Branch to self: the program's last resort when nothing halted it.
const SPIN: u32 = 0x0000_0063;

/// Console at 0x8000_0000, exit at 0x8000_1000 — the table's addresses, spelled once in code.
const CONSOLE: u32 = 0x8000_0000 >> 12;
const EXIT: u32 = 0x8000_1000 >> 12;

pub const PROGRAM: &[u32] = &[
    lui(1, CONSOLE),
    addi(2, 0, b'H' as i32),
    sb(2, 1, 0),
    addi(2, 0, b'i' as i32),
    sb(2, 1, 0),
    addi(2, 0, b'\n' as i32),
    sb(2, 1, 0),
    lui(1, EXIT),
    sb(0, 1, 0),
    SPIN,
];

/// Words of a 16 KiB block RAM.
pub const WORDS: usize = 4096;
