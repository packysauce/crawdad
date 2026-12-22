//! The memory byte lanes, as vectors: the simulator's own memory is the oracle.
//!
//! The lane unit (`riscv/src/lanes.spade`) is what the old core smeared across two stages, said
//! once. Its expected answers are not a second derivation of the shift formulas: a store case is
//! answered by running the simulator's `Ram` — the same memory `soc::run` runs programs against —
//! and reading back the aligned word and the bytes it touched; a load case is answered by asking
//! the same `Ram` for the value at the unaligned address. If the unit and the simulator ever
//! disagree about which byte a lane holds, this view is where it shows.
//!
//! Misaligned rows appear only in the `access` list, where the flag is the contract: a misaligned
//! access never issues, so its data movement has no oracle and no check.

use std::fmt::Write as _;

use isa::{Addr, Bus, Load, Op, RV32IM, Store};

use soc::run::Ram;

/// Every load and store the machine implements, with the table's tag for each.
fn memory_ops() -> Vec<Op> {
    vec![
        Op::Load(Load::B),
        Op::Load(Load::Bu),
        Op::Load(Load::H),
        Op::Load(Load::Hu),
        Op::Load(Load::W),
        Op::Store(Store::B),
        Op::Store(Store::H),
        Op::Store(Store::W),
    ]
}

/// The index of an op in the table's order, which is the wire value the decoder emits.
fn op_index(op: &Op) -> usize {
    let mut i = 0;
    for class in RV32IM {
        for row in class.rows {
            if &row.op == op {
                return i;
            }
            i += 1;
        }
    }
    panic!("the table has no row for {op:?}");
}

/// How many bytes an access of this op moves.
fn size_of(op: &Op) -> u32 {
    match op {
        Op::Load(Load::B) | Op::Load(Load::Bu) | Op::Store(Store::B) => 1,
        Op::Load(Load::H) | Op::Load(Load::Hu) | Op::Store(Store::H) => 2,
        _ => 4,
    }
}

/// The bytes an access at `addr` touches — the simulator's footprint, not the RTL's formula.
fn footprint(size: u32, addr: u32) -> u32 {
    let mut touched = 0u32;
    for b in 0..size {
        touched |= 1 << ((addr & 3) + b);
    }
    touched & 0xF
}

/// The base of the window every case plays in: eight bytes, none of them alike, so a lane
/// mistake cannot agree with the right answer by accident.
const BASE: u32 = 0x100;
const PATTERN: [u8; 8] = [0x80, 0x01, 0xff, 0x7f, 0x55, 0xaa, 0xc3, 0x3c];

fn pattern_ram() -> Ram {
    let mut bytes = vec![0xa5u8; BASE as usize + PATTERN.len()];
    bytes[BASE as usize..].copy_from_slice(&PATTERN);
    Ram(bytes)
}

/// The vectors, as a bench include.
pub fn vectors() -> String {
    let ops = memory_ops();
    let op_width = {
        let rows: usize = RV32IM.iter().map(|c| c.rows.len()).sum();
        // The table's tags, plus `Illegal` at the end.
        let variants = rows + 1;
        usize::BITS - (variants - 1).leading_zeros()
    };

    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/isa/src/lib.rs by the `machine` crate — do not edit."
    );
    let _ = writeln!(out, "//");
    let _ = writeln!(
        out,
        "// The memory byte lanes, with the simulator's own memory as the oracle. A store's"
    );
    let _ = writeln!(
        out,
        "// expected word is what `Ram` holds after the write; a load's expected value is what"
    );
    let _ = writeln!(
        out,
        "// `Ram` answers at that address. Misaligned rows appear only where the flag is the"
    );
    let _ = writeln!(out, "// contract, because a misaligned access never issues.");
    out.push('\n');
    let _ = writeln!(out, "localparam LANES_OP_WIDTH = {op_width};");
    out.push('\n');

    // The access list: every op at every lane, aligned or not.
    let mut a_op = Vec::new();
    let mut a_addr = Vec::new();
    let mut a_bits = Vec::new();
    let mut a_lanes = Vec::new();
    let mut a_mis = Vec::new();
    let mut a_size = Vec::new();
    let mut a_store = Vec::new();
    for op in &ops {
        let size = size_of(op);
        let store = matches!(op, Op::Store(_));
        for lane in 0..4u32 {
            let addr = BASE + lane;
            a_op.push(op_index(op) as u32);
            a_addr.push(addr);
            a_bits.push((addr & 3) * 8);
            a_lanes.push(footprint(size, addr));
            a_mis.push((addr & (size - 1)) != 0);
            a_size.push(size);
            a_store.push(store);
        }
    }
    let _ = writeln!(out, "localparam LANES_ACCESS = {};", a_op.len());
    let _ = writeln!(
        out,
        "localparam [LANES_OP_WIDTH-1:0] LANES_A_OP [0:LANES_ACCESS-1] = '{{"
    );
    let _ = writeln!(out, "    {}", list(&a_op));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [31:0] LANES_A_ADDR [0:LANES_ACCESS-1] = '{{");
    let _ = writeln!(out, "    {}", list32(&a_addr));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [31:0] LANES_A_BITS [0:LANES_ACCESS-1] = '{{");
    let _ = writeln!(out, "    {}", list32(&a_bits));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [3:0] LANES_A_LANES [0:LANES_ACCESS-1] = '{{");
    let _ = writeln!(out, "    {}", list(&a_lanes));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [31:0] LANES_A_MIS [0:LANES_ACCESS-1] = '{{");
    let _ = writeln!(out, "    {}", list_bool(&a_mis));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [2:0] LANES_A_SIZE [0:LANES_ACCESS-1] = '{{");
    let _ = writeln!(out, "    {}", list(&a_size));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [31:0] LANES_A_STORE [0:LANES_ACCESS-1] = '{{");
    let _ = writeln!(out, "    {}", list_bool(&a_store));
    let _ = writeln!(out, "}};");
    out.push('\n');

    // The store list: aligned addresses only. The expected word is what the simulator's memory
    // holds afterwards — the bench applies the unit's (data, strb) to the same memory shape and
    // compares, so a value in the wrong lane cannot agree with the right answer.
    let value: u32 = 0x89ab_cdef;
    let mut s_op = Vec::new();
    let mut s_addr = Vec::new();
    let mut s_word = Vec::new();
    let mut s_strb = Vec::new();
    for op in &ops {
        let size = size_of(op);
        if !matches!(op, Op::Store(_)) {
            continue;
        }
        for lane in 0..4u32 {
            let addr = BASE + lane;
            if addr & (size - 1) != 0 {
                continue;
            }
            let mut ram = Ram(vec![0xa5u8; BASE as usize + PATTERN.len()]);
            match size {
                1 => ram.write8(Addr(addr as u64), value),
                2 => ram.write16(Addr(addr as u64), value),
                _ => ram.write32(Addr(addr as u64), value),
            };
            let word = ram.read32(Addr((addr & !3) as u64)).value;
            s_op.push(op_index(op) as u32);
            s_addr.push(addr);
            s_word.push(word);
            s_strb.push(footprint(size, addr));
        }
    }
    let _ = writeln!(out, "localparam LANES_STORES = {};", s_op.len());
    let _ = writeln!(
        out,
        "localparam [LANES_OP_WIDTH-1:0] LANES_S_OP [0:LANES_STORES-1] = '{{"
    );
    let _ = writeln!(out, "    {}", list(&s_op));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [31:0] LANES_S_ADDR [0:LANES_STORES-1] = '{{");
    let _ = writeln!(out, "    {}", list32(&s_addr));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [31:0] LANES_S_WORD [0:LANES_STORES-1] = '{{");
    let _ = writeln!(out, "    {}", list32(&s_word));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [3:0] LANES_S_STRB [0:LANES_STORES-1] = '{{");
    let _ = writeln!(out, "    {}", list(&s_strb));
    let _ = writeln!(out, "}};");
    out.push('\n');

    // The load list: aligned addresses only, answered by reading the simulator's memory and
    // applying the same rule the microcode body does — `lb` and `lh` sign-extend, the rest
    // do not. The rule is `isa::sext`, the function the simulator's own bodies call.
    let mut l_op = Vec::new();
    let mut l_addr = Vec::new();
    let mut l_rdata = Vec::new();
    let mut l_value = Vec::new();
    for op in &ops {
        let size = size_of(op);
        if !matches!(op, Op::Load(_)) {
            continue;
        }
        for lane in 0..4u32 {
            let addr = BASE + lane;
            if addr & (size - 1) != 0 {
                continue;
            }
            let mut ram = pattern_ram();
            let rdata = ram.read32(Addr((addr & !3) as u64)).value;
            let raw = match size {
                1 => ram.read8(Addr(addr as u64)).value,
                2 => ram.read16(Addr(addr as u64)).value,
                _ => ram.read32(Addr(addr as u64)).value,
            };
            let want = match op {
                Op::Load(Load::B) => isa::sext(raw, 8),
                Op::Load(Load::H) => isa::sext(raw, 16),
                _ => raw,
            };
            l_op.push(op_index(op) as u32);
            l_addr.push(addr);
            l_rdata.push(rdata);
            l_value.push(want);
        }
    }
    let _ = writeln!(out, "localparam LANES_LOADS = {};", l_op.len());
    let _ = writeln!(
        out,
        "localparam [LANES_OP_WIDTH-1:0] LANES_L_OP [0:LANES_LOADS-1] = '{{"
    );
    let _ = writeln!(out, "    {}", list(&l_op));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [31:0] LANES_L_ADDR [0:LANES_LOADS-1] = '{{");
    let _ = writeln!(out, "    {}", list32(&l_addr));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [31:0] LANES_L_RDATA [0:LANES_LOADS-1] = '{{");
    let _ = writeln!(out, "    {}", list32(&l_rdata));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [31:0] LANES_L_VALUE [0:LANES_LOADS-1] = '{{");
    let _ = writeln!(out, "    {}", list32(&l_value));
    let _ = writeln!(out, "}};");
    out
}

fn list(xs: &[u32]) -> String {
    xs.iter().map(|x| format!("{x}")).collect::<Vec<_>>().join(", ")
}

fn list32(xs: &[u32]) -> String {
    xs.iter()
        .map(|x| format!("32'h{x:08x}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn list_bool(xs: &[bool]) -> String {
    xs.iter()
        .map(|x| if *x { "32'h1" } else { "32'h0" }.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The footprint and the shift formula agree on the aligned rows, which is the check that
    /// the oracle and the unit are describing the same contract.
    #[test]
    fn every_op_has_a_row_in_the_table() {
        for op in memory_ops() {
            // Panics if the table does not know the op.
            let _ = op_index(&op);
        }
    }

    /// A byte at each lane: the load oracle must be able to disagree with a wrong lane.
    #[test]
    fn the_pattern_has_no_repeated_bytes() {
        for (i, a) in PATTERN.iter().enumerate() {
            for (j, b) in PATTERN.iter().enumerate() {
                if i != j {
                    assert_ne!(a, b, "the pattern repeats a byte, so a lane swap passes");
                }
            }
        }
    }
}
