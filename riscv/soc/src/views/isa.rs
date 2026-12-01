//! The ISA, rendered for the hardware.
//!
//! `riscv/isa` is the declaration: families, members, and the encoding of each row. This view
//! turns it into two things that must agree with it — a Spade decoder, and the vectors that
//! prove the decoder right. Neither is allowed to know anything the table does not say.
//!
//! The Spade side gets the opcode tag and nothing else yet: enough to answer "is this word
//! legal, and which instruction is it", which is the part a datapath needs before it needs
//! immediates.

use std::fmt::Write as _;

use isa::{Class, Row, RV32IM};

/// Every op in table order, so an index is a stable wire value.
fn ops() -> Vec<&'static str> {
    let mut out = Vec::new();
    for class in RV32IM {
        for row in class.rows {
            out.push(row.op.name());
        }
    }
    out
}

/// `beq` -> `Beq`, `lr.w` -> `LrW`: the Spade enum is Rust-cased, and a mnemonic's dot is not
/// an identifier character. The mnemonics themselves stay in the comments beside each tag.
fn variant(name: &str) -> String {
    let mut s = String::new();
    let mut up = true;
    for ch in name.chars() {
        if ch == '.' {
            up = true;
            continue;
        }
        if up {
            s.extend(ch.to_uppercase());
            up = false;
        } else {
            s.push(ch);
        }
    }
    s
}

/// The decoder, as Spade.
pub fn spade() -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/isa/src/lib.rs by the `machine` crate — do not edit."
    );
    let _ = writeln!(out, "//");
    let _ = writeln!(
        out,
        "// Which instruction a word is. The table in riscv/isa is the source; this is the"
    );
    let _ = writeln!(
        out,
        "// same rows spelled for the hardware, and tb_isa checks the two agree."
    );
    out.push('\n');

    let _ = writeln!(
        out,
        "// One tag per instruction, in table order, plus the illegal word."
    );
    let _ = writeln!(out, "pub enum Op {{");
    for class in RV32IM {
        for row in class.rows {
            let _ = writeln!(out, "    {}, // {}", variant(row.op.name()), row.op.name());
        }
    }
    let _ = writeln!(
        out,
        "    Illegal, // an encoding the table does not describe"
    );
    let _ = writeln!(out, "}}");
    out.push('\n');

    let _ = writeln!(out, "// The instruction a word is, or `Illegal`.");
    let _ = writeln!(out, "#[no_mangle]");
    let _ = writeln!(out, "pub fn decode(word: uint<32>) -> Op {{");
    let _ = writeln!(out, "    let opcode: uint<7> = trunc(word);");
    let _ = writeln!(out, "    let funct3: uint<3> = trunc(word >> 12);");
    let _ = writeln!(out, "    let funct7: uint<7> = trunc(word >> 25);");
    let _ = writeln!(out, "    let funct5: uint<5> = trunc(word >> 27);");
    let _ = writeln!(out, "    let imm5: uint<5> = trunc(word >> 20);");
    out.push('\n');

    // One branch per opcode class, and inside it one arm per row. Rows are chained with
    // `else if` because Spade treats `if` as an expression and wants it total.
    let mut first = true;
    for class in RV32IM {
        let keyword = if first { "if" } else { "} else if" };
        first = false;
        let _ = writeln!(out, "    {keyword} opcode == {} {{", hex(class.opcode));

        let conditional: Vec<_> = class
            .rows
            .iter()
            .filter(|row| {
                row.funct3.is_some()
                    || row.funct5.is_some()
                    || row.funct7.is_some()
                    || row.imm.is_some()
            })
            .collect();

        if conditional.is_empty() {
            // The opcode alone decides.
            for row in class.rows {
                let _ = writeln!(out, "        Op::{}", variant(row.op.name()));
            }
        } else {
            for (i, row) in conditional.iter().enumerate() {
                let mut test = Vec::new();
                if let Some(f3) = row.funct3 {
                    test.push(format!("funct3 == {f3}"));
                }
                if let Some(f5) = row.funct5 {
                    test.push(format!("funct5 == {}", bits(f5)));
                }
                if let Some(f7) = row.funct7 {
                    test.push(format!("funct7 == {}", bits(f7)));
                }
                if let Some(imm) = row.imm {
                    test.push(format!("imm5 == {imm}"));
                }
                let lead = if i == 0 { "if" } else { "else if" };
                let _ = writeln!(
                    out,
                    "        {lead} {} {{ Op::{} }}",
                    test.join(" && "),
                    variant(row.op.name())
                );
            }
            let _ = writeln!(out, "        else {{ Op::Illegal }}");
        }
    }
    // Close the last class, then the fall-through for an opcode the table does not know.
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    else {{ Op::Illegal }}");
    let _ = writeln!(out, "}}");
    out
}

/// The vectors: one legal word per row, its tag index, and a handful of illegal ones.
///
/// Generated, so the bench cannot drift from the table it is checking.
pub fn vectors() -> String {
    let names = ops();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from riscv/isa/src/lib.rs by the `machine` crate — do not edit."
    );
    let _ = writeln!(out, "//");
    let _ = writeln!(
        out,
        "// One word per instruction, with the Spade tag it must decode to."
    );
    out.push('\n');
    let _ = writeln!(out, "localparam ISA_LEGAL = {};", names.len());
    out.push('\n');

    let _ = writeln!(out, "// {{word, tag}}");
    let _ = writeln!(out, "localparam [31:0] ISA_WORD [0:ISA_LEGAL-1] = '{{");
    let mut words = Vec::new();
    for class in RV32IM {
        for row in class.rows {
            words.push(format!("32'h{}", word_of(class, row)));
        }
    }
    let _ = writeln!(out, "    {}", words.join(",\n    "));
    let _ = writeln!(out, "}};");
    out.push('\n');

    let _ = writeln!(out, "localparam [7:0] ISA_TAG [0:ISA_LEGAL-1] = '{{");
    let tags: Vec<String> = (0..names.len()).map(|i| format!("8'd{i}")).collect();
    let _ = writeln!(out, "    {}", tags.join(", "));
    let _ = writeln!(out, "}};");

    // A few words the table must reject.
    let illegal = [
        0x0000_0002u32,
        0xffff_ffff,
        0x0000_0000,
        0x0000_0073 & !0x7f, // opcode 0, not a system call
    ];
    out.push('\n');
    let _ = writeln!(out, "localparam ISA_ILLEGAL = {};", illegal.len());
    let _ = writeln!(out, "localparam [31:0] ISA_BAD [0:ISA_ILLEGAL-1] = '{{");
    let bad: Vec<String> = illegal.iter().map(|w| format!("32'h{w:08x}")).collect();
    let _ = writeln!(out, "    {}", bad.join(", "));
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "localparam [7:0] ISA_TAG_ILLEGAL = {};", names.len());
    out
}

fn hex(v: u32) -> String {
    format!("{v:#b}")
}

/// A field as binary, which is how an encoding reads in the manual.
fn bits(v: u32) -> String {
    format!("{v:#b}")
}

/// The canonical word for a row: its discriminators, one register, and a zero immediate.
fn word_of(class: &Class, row: &Row) -> String {
    let f3 = row.funct3.unwrap_or(0);
    // The row knows how its high bits are formed — funct5, funct7, or the discriminator — so
    // ask it rather than reassembling them here. A CSR row is the one exception: its "immediate"
    // is an address, and only addresses the machine has will decode.
    let high = match row.op {
        isa::Op::Csr(_) => 0x340,
        _ => row.high(),
    };
    let word = (high << 20) | (2 << 15) | (f3 << 12) | (1 << 7) | class.opcode;
    // The instruction the word decodes to, so the vector builder is checked by the table too.
    match isa::decode(word) {
        Ok(_) => format!("{word:08x}"),
        Err(_) => panic!("{} word does not decode", row.op.name()),
    }
}
