//! The block RAM, generated because its initial contents are data.
//!
//! Spade wants memory initial values as literals at the instantiation site (there is no
//! `const`, and a function call is not known at compile time), so the one device whose
//! contents come from Rust is the one device the generator writes.

use std::fmt::Write as _;

use soc::{Layout, WORDS};

pub fn render<M: Layout>() -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/machine/src/rom.rs by the `machine` crate — do not edit."
    );
    let _ = writeln!(out, "//");
    let _ = writeln!(
        out,
        "// 16 KiB of block RAM as the bus sees it: {} words with byte enables,",
        WORDS
    );
    let _ = writeln!(
        out,
        "// preloaded with the program: {}.",
        crate::image::source()
    );
    let _ = writeln!(out, "//");
    let _ = writeln!(
        out,
        "// Four byte-wide memories rather than one word-wide one, because a byte store must not"
    );
    let _ = writeln!(out, "// read-modify-write: each lane has its own write enable straight from the strobe. The read");
    let _ = writeln!(
        out,
        "// is registered, so the device answers one cycle after it is asked."
    );

    let _ = writeln!(
        out,
        "\nuse std::mem::clocked_memory_init;\nuse std::mem::read_memory;\n\nuse super::DeviceOut;"
    );

    let _ = writeln!(out, "\n#[no_mangle]");
    let _ = writeln!(out, "pub entity bram(");
    let _ = writeln!(out, "    clk: clock,");
    let _ = writeln!(out, "    rst: bool,");
    let _ = writeln!(out, "    valid: bool,");
    let _ = writeln!(out, "    write: bool,");
    let _ = writeln!(out, "    addr: {},", crate::views::addr::<M>());
    let _ = writeln!(out, "    wdata: {},", crate::views::word::<M>());
    let lanes = M::LANES as usize;
    let _ = writeln!(out, "    strb: uint<{lanes}>,");
    let _ = writeln!(out, ") -> DeviceOut {{");
    let _ = writeln!(
        out,
        "    let word: uint<{}> = trunc(addr >> {});",
        WORDS.trailing_zeros(),
        M::DATA_ALIGN
    );
    for lane in 0..lanes {
        let _ = writeln!(out, "\n    let s{lane}: uint<1> = trunc(strb >> {lane});");
        let _ = writeln!(
            out,
            "    let b{lane}: uint<8> = trunc(wdata >> {});",
            lane * 8
        );
    }
    let _ = writeln!(
        out,
        "\n    // The program, as the memory's initial contents."
    );

    let bytes = crate::image::bytes(lanes);
    let stride = lanes.max(4);

    for lane in 0..lanes {
        let _ = writeln!(
            out,
            "    let lane{lane}: Memory<uint<8>, {WORDS}> = inst clocked_memory_init("
        );
        let _ = writeln!(out, "        clk,");
        let _ = writeln!(out, "        [(write && (s{lane} == 1), word, b{lane})],");
        let _ = write!(out, "        [");
        for w in 0..WORDS {
            if w > 0 {
                out.push_str(", ");
            }
            let _ = write!(out, "{}", bytes[w * stride + lane]);
        }
        let _ = writeln!(out, "],");
        let _ = writeln!(out, "    );");
    }

    // Combinational read: the acknowledge has to land in the same cycle as the data, which is
    // what picorv32 waits for. A registered read would put data a cycle after the request.
    for lane in 0..lanes {
        let _ = writeln!(
            out,
            "\n    let r{lane}: uint<8> = inst read_memory(lane{lane}, word);"
        );
    }
    let _ = writeln!(
        out,
        "\n    // the read completes one cycle after the request"
    );
    let _ = writeln!(
        out,
        "    // One cycle of acknowledge per request: picorv32 holds mem_valid until it sees ready,
    // so a level would make every subsequent cycle look like a fresh handshake."
    );
    let _ = writeln!(
        out,
        "    reg(clk) answered: bool reset(rst: false) = valid && !answered;"
    );
    let _ = writeln!(out, "\n    DeviceOut {{");
    let _ = writeln!(out, "        ready: valid,");
    let _ = writeln!(
        out,
        "        rdata: zext(r0) | (zext(r1) << 8) | (zext(r2) << 16) | (zext(r3) << 24),"
    );
    let _ = writeln!(out, "        irq: false,");
    let _ = writeln!(out, "        tx: None,");
    let _ = writeln!(out, "        halt: None,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out
}
