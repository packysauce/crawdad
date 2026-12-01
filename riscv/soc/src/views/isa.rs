//! The ISA, rendered for the hardware.
//!
//! `riscv/isa` is the declaration: families, members, and the encoding of each row. This view
//! turns it into two things that must agree with it — a Spade decoder, and the vectors that
//! prove the decoder right. Neither is allowed to know anything the table does not say.
//!
//! The Spade side gets the tag and the immediate. The tag answers "which instruction"; the
//! immediate is the format's shuffle, with the sign extended, because a datapath adds bit
//! patterns and should not have to know where a field lives.

use std::fmt::Write as _;

use isa::{Class, Format, Row, RV32IM};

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
pub(crate) fn variant(name: &str) -> String {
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
    // The instruction register stays thirty-two bits: every RISC-V instruction is one word of
    // thirty-two bits whatever the machine's word is, so this is the one width the table does
    // not get to choose.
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
    push_immediate(&mut out);
    out
}

/// The immediate, as Spade. One expression per format: the shuffle, then the sign copy.
///
/// Unsigned throughout. The result is the bit pattern of the sign-extended value, which is what
/// an adder wants — so the hardware never has to think about signedness, and the vectors compare
/// patterns.
fn imm_expr(format: Format) -> String {
    // `sign` is the index of the sign bit and `mask` the bits above it, so the copy is one `if`.
    let signed = |raw: &str, sign: u32, mask: &str| -> String {
        format!(
            "{{\n        let raw: uint<32> = {raw};\n        if ((raw >> {sign}) & 1) == 1 {{ raw | {mask} }} else {{ raw }}\n    }}"
        )
    };
    match format {
        Format::R => "0".to_string(),
        Format::I => signed("word >> 20", 11, "0xFFFF_F800"),
        Format::S => signed(
            "((word >> 25) << 5) | ((word >> 7) & 0x1F)",
            11,
            "0xFFFF_F800",
        ),
        Format::B => signed(
            "((word >> 31) << 12) | (((word >> 7) & 1) << 11) | (((word >> 25) & 0x3F) << 5) \
             | (((word >> 8) & 0xF) << 1)",
            12,
            "0xFFFF_E000",
        ),
        Format::U => "word & 0xFFFF_F000".to_string(),
        Format::J => signed(
            "((word >> 31) << 20) | (((word >> 12) & 0xFF) << 12) | (((word >> 20) & 1) << 11) \
             | (((word >> 21) & 0x3FF) << 1)",
            20,
            "0xFFF0_0000",
        ),
    }
}

/// The generator for [`imm_expr`], appended to the decode.
fn push_immediate(out: &mut String) {
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "// The immediate field of a word, in the low bits and sign-extended: the bit pattern,"
    );
    let _ = writeln!(
        out,
        "// which is what a datapath adds. The format belongs to the opcode, so one arm per class."
    );
    let _ = writeln!(out, "#[no_mangle]");
    let _ = writeln!(out, "pub fn immediate(word: uint<32>) -> uint<32> {{");
    let _ = writeln!(out, "    let opcode: uint<7> = trunc(word);");
    let mut first = true;
    for class in RV32IM {
        let keyword = if first { "if" } else { "} else if" };
        first = false;
        let _ = writeln!(
            out,
            "    {keyword} opcode == {} {{",
            hex(class.opcode)
        );
        let _ = writeln!(out, "        {}", imm_expr(class.format));
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    else {{ 0 }}");
    let _ = writeln!(out, "}}");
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

    // The immediate, one word per opcode class, with every bit of the field set. The expected
    // value comes from the ISA crate, so the bench is comparing two extractions and not a copy.
    push_immediates(&mut out);
    out
}

/// Every bit the format gives to the immediate, set. A word built this way is not a legal
/// instruction — its discriminators are overwritten — and it is not meant to be: it exists to
/// exercise the sign copy, so the field is all ones and the answer is the smallest negative.
fn imm_field(format: Format) -> u32 {
    match format {
        Format::R => 0,
        Format::I => 0xfff << 20,
        Format::S => (0x7f << 25) | (0x1f << 7),
        Format::B => (1 << 31) | (0x3f << 25) | (0xf << 8) | (1 << 7),
        Format::U => 0xffff_f000,
        Format::J => (1 << 31) | (0x3ff << 21) | (1 << 20) | (0xff << 12),
    }
}

fn push_immediates(out: &mut String) {
    let mut words = Vec::new();
    let mut values = Vec::new();
    for class in RV32IM {
        let word = class.opcode | imm_field(class.format);
        let expected = isa::immediate(word, class.format);
        // Named by its first row, which is the class's own mnemonic family.
        let sample = class.rows.first().map(|r| r.op.name()).unwrap_or("?");
        words.push(format!("// {sample} and its class\n    32'h{word:08x}"));
        values.push(format!("32'h{:08x}", expected as u32));
    }
    out.push('\n');
    let _ = writeln!(
        out,
        "// One word per opcode class with the immediate field full of ones, and what that field"
    );
    let _ = writeln!(
        out,
        "// means once extended. Half of these are not legal instructions on purpose."
    );
    let _ = writeln!(out, "localparam ISA_FORMATS = {};", words.len());
    let _ = writeln!(
        out,
        "localparam [31:0] ISA_IMM_WORD [0:ISA_FORMATS-1] = '{{"
    );
    let _ = writeln!(out, "    {}", words.join(",\n    "));
    let _ = writeln!(out, "}};");
    let _ = writeln!(
        out,
        "localparam [31:0] ISA_IMM [0:ISA_FORMATS-1] = '{{"
    );
    let _ = writeln!(out, "    {}", values.join(", "));
    let _ = writeln!(out, "}};");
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

#[cfg(test)]
mod names {
    //! The other half of a variant: its *name*.
    //!
    //! `variant` is a string transform over mnemonics, so the two ways it can go wrong are silent
    //! until Spade refuses the file: two mnemonics collapsing to one name (`lr.w` and a
    //! hypothetical `lr_w` both want `LrW`), or a name that is not an identifier. The parse check
    //! would catch the syntax, at byte 4000 of a generated file; this names the collision.

    use super::*;
    use crate::views::alu;

    /// `Op`'s variants: one per row, which is the decode's vocabulary.
    fn op_names() -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        for class in RV32IM {
            for row in class.rows {
                out.push((row.op.name(), variant(row.op.name())));
            }
        }
        out
    }

    /// `AluOp`'s variants: one per operator, which is a *different* vocabulary — `add` names a
    /// variant in both, and that is correct, because they are two enums.
    fn alu_names() -> Vec<(&'static str, String)> {
        alu::members()
            .into_iter()
            .map(|k| (k.name(), variant(k.name())))
            .collect()
    }

    fn assert_unique(what: &str, names: Vec<(&'static str, String)>) {
        let mut seen: Vec<(String, &'static str)> = Vec::new();
        for (mnemonic, name) in names {
            if let Some((_, first)) = seen.iter().find(|(n, _)| *n == name) {
                panic!("`{what}`: `{mnemonic}` and `{first}` both want the variant `{name}`");
            }
            seen.push((name, mnemonic));
        }
        assert!(!seen.is_empty(), "`{what}` named nothing");
    }

    #[test]
    fn every_variant_name_is_unique_within_its_vocabulary() {
        assert_unique("Op", op_names());
        assert_unique("AluOp", alu_names());
    }

    /// A Spade variant is a plain identifier, and it is PascalCase because `variant` raises the
    /// first letter — so no keyword can collide with one. Both halves are asserted rather than
    /// assumed, since the transform is the only thing keeping them true.
    #[test]
    fn every_variant_name_is_an_identifier() {
        for (mnemonic, name) in op_names().into_iter().chain(alu_names()) {
            assert!(
                !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()),
                "`{mnemonic}` became `{name}`, which does not start an identifier"
            );
            assert!(
                name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
                "`{mnemonic}` became `{name}`, which is not an identifier"
            );
            assert!(
                name.starts_with(|c: char| c.is_ascii_uppercase()),
                "`{mnemonic}` became `{name}`, which is not a variant"
            );
        }
    }
}
