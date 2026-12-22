//! The CSR file, as vectors: the `isa` crate's own `Csrs` is the oracle.
//!
//! The unit (`riscv/src/csr_file.spade`) owns the read mux, the six instructions' combine, the
//! write masks and the trap entry. Each row of the program below is one cycle's ask of the file,
//! and the expected answers come from running the same ask through `isa::Csrs` — `read` for the
//! old value, `CsrHow::apply` for the combine, `write` for the masked store, and
//! `Mstatus::enter_trap`/`leave_trap` for the transitions, which is what the simulator's own
//! trap entry calls. A row where a trap and a CSR instruction land together checks the ranking:
//! the trap wins.
//!
//! The one deliberate difference from the model: `mip` is not stored in the file, because a
//! device's line is level. The oracle answers a read of `mip` from the row's own input.

use std::fmt::Write as _;

use isa::{Csr, CsrHow, CsrOp, Csrs, Mstatus, Op, RV32IM, Word, CSRS};

/// One cycle's ask of the file.
struct Row {
    /// A CSR instruction completing, and which spelling of it.
    we: bool,
    op: Op,
    addr: Word,
    src: Word,
    /// A trap taken this cycle, and what it records.
    trap_now: bool,
    cause: Word,
    tval: Word,
    epc: Word,
    /// An `mret` completing this cycle.
    mret: bool,
    /// The bus's interrupt mask, which a read of `mip` answers with.
    mip: Word,
}

fn row(
    we: bool,
    op: Op,
    addr: Word,
    src: Word,
    trap_now: bool,
    cause: Word,
    tval: Word,
    epc: Word,
    mret: bool,
    mip: Word,
) -> Row {
    Row { we, op, addr, src, trap_now, cause, tval, epc, mret, mip }
}

/// The index of an op in the table's order, which is the wire value the decoder emits.
fn op_index(op: &Op) -> usize {
    let mut i = 0;
    for class in RV32IM {
        for r in class.rows {
            if &r.op == op {
                return i;
            }
            i += 1;
        }
    }
    panic!("the table has no row for {op:?}");
}

/// The file address of a CSR, or `None` for an address the machine does not name.
fn at(csr: Csr) -> Word {
    csr.address()
}

/// The program: every register written and read back, both masks caught in the act, a trap, a
/// return, and the ranking when a trap and a write land together.
fn program() -> Vec<Row> {
    let rw = Op::Csr(CsrOp::Rw);
    let rs = Op::Csr(CsrOp::Rs);
    let rc = Op::Csr(CsrOp::Rc);
    let rsi = Op::Csr(CsrOp::Rsi);
    let no = rw;
    vec![
        // Reads at reset: everything the file owns is zero, and it says so.
        row(false, no, at(Csr::Mstatus), 0, false, 0, 0, 0, false, 0),
        row(false, no, at(Csr::Mepc), 0, false, 0, 0, 0, false, 0),
        // An address the machine does not name: zero, and `known` low.
        row(false, no, 0x999, 0, false, 0, 0, 0, false, 0),
        // `mip` reads the live mask, not a stored value.
        row(false, no, at(Csr::Mip), 0, false, 0, 0, 0, false, 0x80),
        // Writes: every register holds what was written to it.
        row(true, rw, at(Csr::Mstatus), 0x1888, false, 0, 0, 0, false, 0),
        row(true, rw, at(Csr::Mie), 0x80, false, 0, 0, 0, false, 0),
        row(true, rw, at(Csr::Mtvec), 0x123, false, 0, 0, 0, false, 0),
        row(true, rw, at(Csr::Mscratch), 0x555, false, 0, 0, 0, false, 0),
        // `mepc` keeps its low two clear, so a return cannot land mid-instruction.
        row(true, rw, at(Csr::Mepc), 0x1001, false, 0, 0, 0, false, 0),
        row(true, rw, at(Csr::Mcause), 5, false, 0, 0, 0, false, 0),
        row(true, rw, at(Csr::Mtval), 0xabc, false, 0, 0, 0, false, 0),
        // `mstatus` keeps only its implemented bits: a set of an unimplemented bit reads back
        // zero, and the immediate spelling combines the same as the register one.
        row(true, rs, at(Csr::Mstatus), 0x40, false, 0, 0, 0, false, 0),
        row(true, rsi, at(Csr::Mstatus), 0x8, false, 0, 0, 0, false, 0),
        row(true, rc, at(Csr::Mstatus), 0x80, false, 0, 0, 0, false, 0),
        // A trap: the entry's three records, and the `mstatus` transition the model owns.
        row(
            false, no, 0, 0, true, 0x8000_0007, 0, 0x40, false, 0,
        ),
        // Reads after the trap: what the handler sees.
        row(false, no, at(Csr::Mepc), 0, false, 0, 0, 0, false, 0),
        row(false, no, at(Csr::Mcause), 0, false, 0, 0, 0, false, 0),
        row(false, no, at(Csr::Mstatus), 0, false, 0, 0, 0, false, 0),
        // The return: the exact inverse, with the saved enable left set.
        row(false, no, 0, 0, false, 0, 0, 0, true, 0),
        row(false, no, at(Csr::Mstatus), 0, false, 0, 0, 0, false, 0),
        // A trap and a CSR instruction in the same cycle: the trap outranks the write, so
        // `mie` keeps what it had and the trap's records land.
        row(
            true, rw, at(Csr::Mie), 0xff, true, 3, 0x11, 0x88, false, 0,
        ),
        row(false, no, at(Csr::Mie), 0, false, 0, 0, 0, false, 0),
    ]
}

/// What the model says the file answers, for one row, and what it holds afterwards.
struct Answer {
    old: Word,
    known: bool,
    new: Word,
    after: Csrs,
}

fn answer(csrs: &Csrs, r: &Row) -> Answer {
    let csr = CSRS.iter().copied().find(|c| c.address() == r.addr);
    let old = match csr {
        // `mip` is the live mask; the model's stored copy is not the file's answer.
        Some(Csr::Mip) => r.mip,
        Some(c) => csrs.read(c),
        None => 0,
    };
    let how = match r.op {
        Op::Csr(CsrOp::Rw) | Op::Csr(CsrOp::Rwi) => CsrHow::Replace,
        Op::Csr(CsrOp::Rs) | Op::Csr(CsrOp::Rsi) => CsrHow::Set,
        Op::Csr(CsrOp::Rc) | Op::Csr(CsrOp::Rci) => CsrHow::Clear,
        _ => CsrHow::Set,
    };
    let new = how.apply(old, r.src);

    let mut after = csrs.clone();
    if r.trap_now {
        // The simulator's own trap entry: three records and the `mstatus` transition.
        after.mepc = r.epc;
        after.mcause = r.cause;
        after.mtval = r.tval;
        after.mstatus = after.mstatus.enter_trap();
    } else if r.mret {
        after.mstatus = after.mstatus.leave_trap();
    } else if r.we {
        if let Some(c) = csr {
            after.write(c, new);
        }
    }
    Answer { old, known: csr.is_some(), new, after }
}

/// The vectors, as a bench include.
pub fn vectors() -> String {
    let rows = program();
    let op_width = {
        let variants: usize = RV32IM.iter().map(|c| c.rows.len()).sum::<usize>() + 1;
        let bits = usize::BITS - (variants - 1).leading_zeros();
        // `csr_io.vh` spells the `op` field's width as a number; if the table grows past it,
        // this is the failure that names the fix rather than a bench reading shifted bits.
        assert_eq!(bits, 7, "the table's Op no longer fits the io view's op field");
        bits
    };

    // The model runs the program once, exactly as the unit's registers do: each row's expected
    // answers are against the state the rows before it left.
    let mut csrs = Csrs::default();
    let answers: Vec<Answer> = rows
        .iter()
        .map(|r| {
            let a = answer(&csrs, r);
            csrs = a.after.clone();
            a
        })
        .collect();

    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/isa/src/lib.rs by the `machine` crate — do not edit."
    );
    let _ = writeln!(out, "//");
    let _ = writeln!(
        out,
        "// One program of asks of the CSR file, answered by the `isa` crate's own `Csrs` model:"
    );
    let _ = writeln!(
        out,
        "// `read` for the old value, `CsrHow::apply` for the combine, `write` for the masked"
    );
    let _ = writeln!(
        out,
        "// store, and `Mstatus::enter_trap`/`leave_trap` for the transitions. A row where a trap"
    );
    let _ = writeln!(out, "// and a write land together checks that the trap outranks the write.");
    out.push('\n');
    let _ = writeln!(out, "localparam CSR_OP_WIDTH = {op_width};");
    let _ = writeln!(out, "localparam CSR_ROWS = {};", rows.len());
    out.push('\n');

    let inputs: [(&str, Box<dyn Fn(&Row) -> String>); 10] = [
        ("OP", Box::new(|r: &Row| format!("{}", op_index(&r.op)))),
        ("ADDR", Box::new(|r: &Row| format!("32'h{:08x}", r.addr))),
        ("SRC", Box::new(|r: &Row| format!("32'h{:08x}", r.src))),
        ("WE", Box::new(|r: &Row| bit(r.we))),
        ("TRAP", Box::new(|r: &Row| bit(r.trap_now))),
        ("CAUSE", Box::new(|r: &Row| format!("32'h{:08x}", r.cause))),
        ("TVAL", Box::new(|r: &Row| format!("32'h{:08x}", r.tval))),
        ("EPC", Box::new(|r: &Row| format!("32'h{:08x}", r.epc))),
        ("MRET", Box::new(|r: &Row| bit(r.mret))),
        ("MIP", Box::new(|r: &Row| format!("32'h{:08x}", r.mip))),
    ];
    for (name, get) in inputs.iter() {
        let width = if *name == "OP" { "[CSR_OP_WIDTH-1:0]" } else { "[31:0]" };
        let _ = writeln!(out, "localparam {width} CSR_{name} [0:CSR_ROWS-1] = '{{");
        let _ = writeln!(
            out,
            "    {}",
            rows.iter().map(|r| get(r)).collect::<Vec<_>>().join(", ")
        );
        let _ = writeln!(out, "}};");
    }
    out.push('\n');

    let outputs: [(&str, Box<dyn Fn(&Answer) -> String>); 3] = [
        ("OLD", Box::new(|a: &Answer| hex(a.old))),
        ("KNOWN", Box::new(|a: &Answer| bit(a.known))),
        ("NEW", Box::new(|a: &Answer| hex(a.new))),
    ];
    for (name, get) in outputs.iter() {
        let _ = writeln!(out, "localparam [31:0] CSR_{name} [0:CSR_ROWS-1] = '{{");
        let _ = writeln!(
            out,
            "    {}",
            answers.iter().map(|a| get(a)).collect::<Vec<_>>().join(", ")
        );
        let _ = writeln!(out, "}};");
    }
    out.push('\n');

    // The file's state after each row, which the bench reads off the unit's output struct.
    let state: [(&str, Box<dyn Fn(&Csrs) -> String>); 7] = [
        ("MSTATUS", Box::new(|c: &Csrs| hex(c.mstatus.0))),
        ("MIE", Box::new(|c: &Csrs| hex(c.mie))),
        ("MTVEC", Box::new(|c: &Csrs| hex(c.mtvec))),
        ("MSCRATCH", Box::new(|c: &Csrs| hex(c.mscratch))),
        ("MEPC", Box::new(|c: &Csrs| hex(c.mepc))),
        ("MCAUSE", Box::new(|c: &Csrs| hex(c.mcause))),
        ("MTVAL", Box::new(|c: &Csrs| hex(c.mtval))),
    ];
    for (name, get) in state.iter() {
        let _ = writeln!(out, "localparam [31:0] CSR_AFTER_{name} [0:CSR_ROWS-1] = '{{");
        let _ = writeln!(
            out,
            "    {}",
            answers.iter().map(|a| get(&a.after)).collect::<Vec<_>>().join(", ")
        );
        let _ = writeln!(out, "}};");
    }
    out
}

fn bit(b: bool) -> String {
    if b { "32'h1".to_string() } else { "32'h0".to_string() }
}

fn hex(w: Word) -> String {
    format!("32'h{w:08x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every register the file owns is written and read back somewhere in the program, so the
    /// read mux has no arm the bench never takes.
    #[test]
    fn every_address_is_touched() {
        let rows = program();
        for csr in CSRS {
            let touched = rows.iter().any(|r| r.addr == csr.address());
            assert!(touched, "{csr:?} is never asked about");
        }
    }

    /// The trap entry and the return are a round trip for every state the program drives: the
    /// enable the entry saves is the one the return restores.
    #[test]
    fn trap_entry_and_return_round_trip() {
        for status in [0u32, Mstatus::MIE, Mstatus::MPIE, Mstatus::IMPLEMENTED] {
            let there = Mstatus(status).enter_trap();
            let back = there.leave_trap();
            assert_eq!(
                back.0 & Mstatus::MIE,
                status & Mstatus::MIE,
                "the return does not restore the enable {status:#x}"
            );
        }
    }
}
