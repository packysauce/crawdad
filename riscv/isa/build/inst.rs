//! The instruction layer, emitted from the spec.
//!
//! One row of `riscv-opcodes` becomes: a trait method (the interface), an `Instr` variant (the
//! decoded form), a decode arm, an encode arm, a disassembly, and a dispatch arm. The names and
//! the operand order are the spec's; the only thing this file decides is Rust spelling.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::{Group, Spec, FAMILIES};

/// The six shapes an instruction's operands can take.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    R,
    I,
    S,
    B,
    U,
    J,
}

impl Format {
    fn name(self) -> &'static str {
        match self {
            Format::R => "R",
            Format::I => "I",
            Format::S => "S",
            Format::B => "B",
            Format::U => "U",
            Format::J => "J",
        }
    }
}

/// One operand of one instruction, as the spec spells it and as Rust wants it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    pub ty: &'static str,
}

/// One instruction, from the spec to every artefact it produces.
pub struct Inst {
    pub mnemonic: String,
    pub variant: String,
    pub family: &'static str,
    pub member: &'static str,
    pub opcode: u32,
    pub funct3: u32,
    pub funct7: u32,
    pub imm12: u32,
    pub format: Format,
    pub fields: Vec<Field>,
    /// The database's one-line name: "Add immediate".
    pub long_name: String,
    /// Its prose, cut to the first sentence.
    pub summary: String,
}

impl Inst {
    fn op(&self) -> String {
        format!("Op::{}({}::{})", op_variant(self.family), self.family, self.member)
    }




    fn has(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }
}

/// `CsrOp` is `Op::Csr`; every other family is its own name.
fn op_variant(family: &str) -> &str {
    match family {
        "CsrOp" => "Csr",
        other => other,
    }
}

pub fn collect(sources: &BTreeMap<&str, Vec<Spec>>, groups: &[Group]) -> Vec<Inst> {
    let mut rows: BTreeMap<&str, (&Spec, u32, u32, &str)> = BTreeMap::new();
    for group in groups {
        for source in group.sources {
            for row in &sources[*source] {
                if row.opcode != group.opcode {
                    continue;
                }
                rows.entry(row.name.as_str())
                    .or_insert((row, group.opcode, group.xlen, group.format));
            }
        }
    }

    let mut out = Vec::new();
    for family in FAMILIES {
        for (member, mnemonic) in family.members {
            let (row, opcode, xlen, format) = rows
                .get(mnemonic)
                .unwrap_or_else(|| panic!("{mnemonic}: no spec row"));
            out.push(one(family.name, member, mnemonic, row, *opcode, *xlen, format));
        }
    }
    out
}

fn one(
    family: &'static str,
    member: &'static str,
    mnemonic: &str,
    row: &Spec,
    opcode: u32,
    xlen: u32,
    format: &str,
) -> Inst {
    // The class says the format: a CSR instruction has no immediate operand but its address
    // rides in the immediate field, which is exactly what `I` means here.
    let format = match format {
        "I" => Format::I,
        "S" => Format::S,
        "B" => Format::B,
        "U" => Format::U,
        "J" => Format::J,
        _ => Format::R,
    };
    let fields = operands(mnemonic, &row.operands, format);
    Inst {
        mnemonic: mnemonic.to_string(),
        variant: pascal(mnemonic),
        family,
        member,
        opcode,
        funct3: row.funct3.unwrap_or(0),
        // A shift row pins `31..26` because a sixty-four-bit machine shifts by six bits; at
        // thirty-two the amount is five, so bit 25 belongs to `funct7`.
        funct7: row.funct7.unwrap_or_else(|| match row.funct5 {
            // An atomic splits on `funct5` (bits 31..27), which `pack` writes through `funct7`
            // (bits 31..25): the two low bits of `funct7` are the free `aq`/`rl` flags.
            Some(funct5) => funct5 << 2,
            None => {
            let upper = 0x3f << 26;
                if xlen == 32 && row.mask & upper == upper {
                    (row.bits >> 25) & 0x7f
                } else {
                    0
                }
            }
        }),
        imm12: row.imm12.unwrap_or(0),
        format,
        fields,
        long_name: row.long_name.clone(),
        summary: row.summary.clone(),
    }
}

/// The fields a variant carries, from the database's operand names and the class's format.
///
/// The names are canonical by now (`rd`, `rs1`, `rs2`, `csr`, `shamt`, `imm`), so the only thing
/// the format decides is what the immediate *is*: a word in the upper twenty bits, a displacement,
/// or a sign-extended value.
pub fn operands(mnemonic: &str, tokens: &[String], format: Format) -> Vec<Field> {
    // `fence` says `pred succ`; both land inside the immediate field, so the instruction is
    // modelled as the word it carries.
    if mnemonic == "fence" {
        return vec![Field {
            name: "imm",
            ty: "Simm",
        }];
    }
    let mut fields: Vec<Field> = Vec::new();
    for token in tokens {
        let field = match token.as_str() {
            "rd" => Field {
                name: "rd",
                ty: "Xreg",
            },
            "rs1" => Field {
                name: "rs1",
                ty: "Xreg",
            },
            "rs2" => Field {
                name: "rs2",
                ty: "Xreg",
            },
            "csr" => Field {
                name: "csr",
                ty: "Csr",
            },
            "shamt" => Field {
                name: "shamt",
                ty: "Shamt",
            },
            // The `i` forms of the CSR instructions carry a five-bit zero-extended value where
            // the others carry a register; the database calls both `imm`, the ISA does not.
            "imm" if matches!(mnemonic, "csrrwi" | "csrrsi" | "csrrci") => Field {
                name: "zimm",
                ty: "u8",
            },
            "imm" => match format {
                Format::U => Field {
                    name: "imm",
                    ty: "UImm",
                },
                Format::J | Format::B => Field {
                    name: "target",
                    ty: "Offset",
                },
                _ => Field {
                    name: "imm",
                    ty: "Simm",
                },
            },
            other => panic!("{other}: no field for this operand"),
        };
        if !fields.iter().any(|f| f.name == field.name) {
            fields.push(field);
        }
    }
    // Canonical order, so a signature does not depend on where the assembly put things.
    const ORDER: &[&str] = &["rd", "rs1", "rs2", "csr", "zimm", "shamt", "imm", "target"];
    fields.sort_by_key(|f| ORDER.iter().position(|n| *n == f.name).unwrap_or(ORDER.len()));
    fields
}



/// `amoswap.w` → `AmoswapW`, `lr.d` → `LrD`.
pub fn pascal(mnemonic: &str) -> String {
    mnemonic
        .split('.')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}


// ---------------------------------------------------------------------------------------------
// Emission
//
// One instruction is a *value*: a struct that carries the operands the encoding has, and an
// `impl Instruction` that says what running it does. `Instr` is the enum of those values, so a
// decoded word is an instruction you can call — `Instr::Addi(..).exec(core, next)` — rather than a
// method on the machine.

pub fn emit(out: &mut String, insts: &[Inst]) {
    instr_types(out, insts);
    instr_enum(out, insts);
    impl_instr(out, insts);
    exec(out, insts);
    build(out, insts);
    decode(out);
    of(out, insts);
    display(out, insts);
    mnemonic(out, insts);
}

/// The database's prose as a doc line: its name in bold, then its description.
///
/// The brackets are escaped because rustdoc reads `[4:0]` as a link, and a database full of bit
/// ranges would otherwise fail the doc build.
fn prose(inst: &Inst) -> String {
    let text = format!("**{}.** {}", inst.long_name, inst.summary);
    text.replace('[', "\\[").replace(']', "\\]")
}

/// A register operand's number, as a `const` expression.
fn reg_bits(ty: &str, field: &str) -> String {
    match ty {
        "Xreg" => format!("{field}.number() as Word"),
        _ => "0".to_string(),
    }
}

/// An operand's immediate value, as a `const` expression.
fn imm_bits(ty: &str, field: &str) -> String {
    match ty {
        "Simm" | "Shamt" => format!("{field}.0 as Word"),
        "UImm" => format!("{field}.0"),
        _ => "0".to_string(),
    }
}

/// The same two, for `operands()` — which wants a register *and* an immediate, not the bits.
fn reg_of(ty: &str, field: &str) -> String {
    match ty {
        "Xreg" => field.to_string(),
        _ => "Xreg::ZERO".to_string(),
    }
}

fn imm_of(ty: &str, field: &str) -> String {
    match ty {
        "Simm" => format!("{field}.0"),
        "Shamt" => format!("{field}.0 as i32"),
        "UImm" => format!("{field}.0 as i32"),
        _ => "0".to_string(),
    }
}

/// The operator a value instruction computes with, as a `const` expression.
fn algebra(inst: &Inst) -> String {
    let member = match inst.family {
        "AluImm" => match inst.member {
            "Addw" => "Addw".to_string(),
            other => other.to_string(),
        },
        "Shift" => match inst.member {
            "Sllw" => "Sllw".to_string(),
            "Srlw" => "Srlw".to_string(),
            "Sraw" => "Sraw".to_string(),
            other => other.to_string(),
        },
        _ => inst.member.to_string(),
    };
    if inst.family == "MulDiv" {
        format!("MulDiv::{member}")
    } else {
        format!("Alu::{member}")
    }
}

/// The generic type a value instruction is an instance of, and its operand types.
///
/// `add` and `addi` differ in where the second operand comes from and in nothing else, so they are
/// the same struct at two types. Everything with a different shape — a load's address, a branch's
/// displacement, an atomic's three registers — keeps its own.
fn generic(inst: &Inst) -> Option<(&'static str, &'static str, &'static str)> {
    let operand = |name: &str| inst.has(name).map(|field| field.ty);
    match inst.family {
        "Alu" => Some(("AluOp", "Xreg", operand("rs2").unwrap_or("Xreg"))),
        "AluImm" | "Shift" => Some(("AluOp", "Xreg", operand("imm").or_else(|| operand("shamt"))?)),
        "MulDiv" => Some(("MulOp", "Xreg", operand("rs2").unwrap_or("Xreg"))),
        _ => None,
    }
}

fn instr_types(out: &mut String, insts: &[Inst]) {
    for inst in insts {
        if let Some((generic, a, b)) = generic(inst) {
            let _ = writeln!(out, "/// {}", prose(inst));
            let _ = writeln!(
                out,
                "pub type {} = {generic}<{a}, {b}>;\n",
                inst.variant
            );
            continue;
        }
        let _ = writeln!(out, "/// {}", prose(inst));
        let _ = writeln!(out, "#[derive(Clone, Copy, PartialEq, Eq, Debug)]");
        if inst.fields.is_empty() {
            let _ = writeln!(out, "pub struct {};", inst.variant);
        } else {
            let _ = writeln!(out, "pub struct {} {{", inst.variant);
            for field in &inst.fields {
                let _ = writeln!(out, "    pub {}: {},", field.name, field.ty);
            }
            let _ = writeln!(out, "}}");
        }
        let _ = writeln!(out);
    }
}

fn instr_enum(out: &mut String, insts: &[Inst]) {
    let _ = writeln!(
        out,
        "/// A decoded instruction: one variant per instruction, carrying that instruction's own\n\
         /// operands. `exec` runs whichever one it is.\n\
         #[derive(Clone, Copy, PartialEq, Eq, Debug)]\npub enum Instr {{"
    );
    for inst in insts {
        let _ = writeln!(out, "    /// {}", prose(inst));
        let _ = writeln!(out, "    {}({}),", inst.variant, inst.variant);
    }
    let _ = writeln!(out, "}}\n");
}

/// The expression for a field inside a matched instruction, or a fallback where it has none.
fn get(field: &str, inst: &Inst, fallback: &str) -> String {
    if inst.has(field).is_some() {
        format!("i.{field}")
    } else {
        fallback.to_string()
    }
}

fn impl_instr(out: &mut String, insts: &[Inst]) {
    let _ = writeln!(
        out,
        "impl Instr {{\n    /// The family member this instruction is, for the tables and the views.\n    pub const fn op(&self) -> Op {{\n        match self {{"
    );
    for inst in insts {
        let _ = writeln!(out, "            Instr::{}(_) => {},", inst.variant, inst.op());
    }
    let _ = writeln!(out, "        }}\n    }}\n");

    let _ = writeln!(
        out,
        "    /// The word this instruction encodes to.\n    pub const fn encode(self) -> Word {{\n        match self {{"
    );
    for inst in insts {
        if let Some((_, a_ty, b_ty)) = generic(inst) {
            let rs1 = reg_bits(a_ty, "i.a");
            let (rs2, imm) = if inst.format == Format::R {
                (reg_bits(b_ty, "i.b"), "0".to_string())
            } else {
                ("0".to_string(), imm_bits(b_ty, "i.b"))
            };
            let _ = writeln!(
                out,
                "            Instr::{}(i) => pack(0b{:07b}, Format::{}, {}, 0b{:07b}, i.rd.number() as Word, {rs1}, {rs2}, {imm}),",
                inst.variant,
                inst.opcode,
                inst.format.name(),
                inst.funct3,
                inst.funct7,
            );
            continue;
        }
        let rd = get("rd", inst, "0");
        let rd = if inst.has("rd").is_some() {
            format!("{rd}.number() as Word")
        } else {
            rd
        };
        let rs1 = if inst.has("rs1").is_some() {
            "i.rs1.number() as Word".to_string()
        } else if inst.has("zimm").is_some() {
            "i.zimm as Word".to_string()
        } else {
            "0".to_string()
        };
        let rs2 = if inst.has("rs2").is_some() {
            "i.rs2.number() as Word".to_string()
        } else {
            "0".to_string()
        };
        let imm = if inst.has("csr").is_some() {
            "i.csr.address()".to_string()
        } else if let Some(field) = inst.has("imm") {
            match field.ty {
                "UImm" => "i.imm.0".to_string(),
                _ => "i.imm.0 as Word".to_string(),
            }
        } else if inst.has("target").is_some() {
            "i.target.0 as Word".to_string()
        } else if inst.has("shamt").is_some() {
            "i.shamt.0 as Word".to_string()
        } else {
            format!("{}", inst.imm12)
        };
        let binding = if inst.fields.is_empty() { "_" } else { "i" };
        let _ = writeln!(
            out,
            "            Instr::{}({binding}) => pack(0b{:07b}, Format::{}, {}, 0b{:07b}, {rd}, {rs1}, {rs2}, {imm}),",
            inst.variant,
            inst.opcode,
            inst.format.name(),
            inst.funct3,
            inst.funct7
        );
    }
    let _ = writeln!(out, "        }}\n    }}\n");

    let _ = writeln!(
        out,
        "    /// The operands this instruction carries, whoever reads them — the Spade decoder\n    /// generator and the tests both ask.\n    pub const fn operands(self) -> Operands {{\n        match self {{"
    );
    for inst in insts {
        let binding = if inst.fields.is_empty() { "_" } else { "i" };
        if let Some((_, a_ty, b_ty)) = generic(inst) {
            let _ = writeln!(
                out,
                "            Instr::{}(i) => operands_of(i.rd, {}, {}, {}),",
                inst.variant,
                reg_of(a_ty, "i.a"),
                reg_of(b_ty, "i.b"),
                imm_of(b_ty, "i.b")
            );
            continue;
        }
        let rd = get("rd", inst, "Xreg::ZERO");
        let rs1 = if inst.has("rs1").is_some() {
            "i.rs1".to_string()
        } else if inst.has("zimm").is_some() {
            "Xreg::new(i.zimm)".to_string()
        } else {
            "Xreg::ZERO".to_string()
        };
        let rs2 = get("rs2", inst, "Xreg::ZERO");
        let imm = if let Some(field) = inst.has("imm") {
            match field.ty {
                "UImm" => "i.imm.0 as i32".to_string(),
                _ => "i.imm.0".to_string(),
            }
        } else if inst.has("target").is_some() {
            "i.target.0".to_string()
        } else if inst.has("shamt").is_some() {
            "i.shamt.0 as i32".to_string()
        } else if inst.has("csr").is_some() {
            "i.csr.address() as i32".to_string()
        } else {
            "0".to_string()
        };
        let _ = writeln!(
            out,
            "            Instr::{}({binding}) => operands_of({rd}, {rs1}, {rs2}, {imm}),",
            inst.variant
        );
    }
    let _ = writeln!(out, "        }}\n    }}\n}}\n");
}

/// The one dispatch: a decoded instruction runs its own body.
fn exec(out: &mut String, insts: &[Inst]) {
    let _ = writeln!(
        out,
        "impl Instr {{\n    /// Run it: the instruction's own `exec`, inside a span named by the mnemonic.\n    pub fn exec<B: Bus>(self, core: &mut Core<'_, B>, next: Addr) -> Outcome {{\n        match self {{"
    );
    for inst in insts {
        let _ = writeln!(
            out,
            "            Instr::{0}(i) => traced!(\"{1}\", self, i.exec(core, next)),",
            inst.variant, inst.mnemonic
        );
    }
    let _ = writeln!(out, "        }}\n    }}\n}}\n");
}

fn build(out: &mut String, insts: &[Inst]) {
    let _ = writeln!(
        out,
        "/// The decoded form of a matched row. `None` where the encoding names a CSR this machine\n\
         /// does not have, which is an illegal instruction.\n\
         const fn build(op: Op, word: Word, rd: Xreg, rs1: Xreg, rs2: Xreg) -> Option<Instr> {{\n    \
         match op {{"
    );
    for inst in insts {
        let Some(ctor) = construct(inst) else {
            continue;
        };
        let _ = writeln!(out, "        {} => Some({ctor}),", inst.op());
    }
    let _ = writeln!(out, "    }}\n}}\n");
}

/// The `Instr` constructor for one instruction, with each field read from `word`.
/// One initialiser: `rd: rd` is the shorthand `rd`, and 224 of them across the generated decoder
/// is a hundred warnings nobody reads.
fn field_arg(name: &str, value: &str) -> String {
    if name == value {
        name.to_string()
    } else {
        format!("{name}: {value}")
    }
}

fn construct(inst: &Inst) -> Option<String> {
    let wrapped = |body: String| format!("Instr::{}({body})", inst.variant);
    if let Some((generic, _, _)) = generic(inst) {
        let a = "rs1".to_string();
        let b = if inst.format == Format::R {
            "rs2".to_string()
        } else if let Some(field) = inst.has("imm") {
            match field.ty {
                "UImm" => "UImm(imm_u(word))".to_string(),
                _ => "Simm(imm_i(word) as i32)".to_string(),
            }
        } else {
            "Shamt(((word >> 20) & Shamt::MASK) as u8)".to_string()
        };
        return Some(wrapped(format!(
            "{generic} {{ k: {}, rd, a: {a}, b: {b} }}",
            algebra(inst)
        )));
    }
    if inst.fields.is_empty() {
        return Some(wrapped(inst.variant.to_string()));
    }
    let mut args = Vec::new();
    for field in &inst.fields {
        let value = match (field.name, field.ty) {
            ("rd", _) => "rd".to_string(),
            ("rs1", _) => "rs1".to_string(),
            ("rs2", _) => "rs2".to_string(),
            ("csr", _) => {
                "match Csr::from_address(word >> 20) { Some(csr) => csr, None => return None }"
                    .to_string()
            }
            ("zimm", _) => "rs1.number()".to_string(),
            ("shamt", _) => "Shamt(((word >> 20) & Shamt::MASK) as u8)".to_string(),
            ("imm", "UImm") => "UImm(imm_u(word))".to_string(),
            ("imm", _) => match inst.format {
                Format::S => "Simm(imm_s(word) as i32)".to_string(),
                _ => "Simm(imm_i(word) as i32)".to_string(),
            },
            ("target", _) => match inst.format {
                Format::B => "Offset(imm_b(word) as i32)".to_string(),
                _ => "Offset(imm_j(word) as i32)".to_string(),
            },
            (other, _) => panic!("{}: field {other}", inst.mnemonic),
        };
        args.push(field_arg(field.name, &value));
    }
    Some(wrapped(format!(
        "{} {{ {} }}",
        inst.variant,
        args.join(", ")
    )))
}

fn decode(out: &mut String) {
    let _ = writeln!(
        out,
        r#"/// Decode one word against a table. Unrecognised encodings are an illegal instruction trap.
///
/// The table is a parameter so an extension can be decoded — or a test can decode a smaller
/// world — without the decoder knowing about either.
pub const fn decode_in(table: &[Class], word: Word) -> Result<Instr, Trap> {{
    let opcode = word & 0x7f;
    let funct3 = (word >> 12) & 0x7;
    let funct7 = word >> 25;
    let funct5 = word >> 27;
    let imm_field = (word >> 20) & 0x1f;
    let rd = Xreg::new(((word >> 7) & 0x1f) as u8);
    let rs1 = Xreg::new(((word >> 15) & 0x1f) as u8);
    let rs2 = Xreg::new(((word >> 20) & 0x1f) as u8);

    let mut c = 0;
    while c < table.len() {{
        let class = table[c];
        if class.opcode == opcode {{
            let mut r = 0;
            while r < class.rows.len() {{
                let row = class.rows[r];
                if matches_opt(row.funct3, funct3)
                    && matches_opt(row.funct5, funct5)
                    && matches_opt(row.funct7, funct7)
                    && matches_opt(row.imm, imm_field)
                {{
                    return match build(row.op, word, rd, rs1, rs2) {{
                        Some(instr) => Ok(instr),
                        None => Err(Trap::Illegal(word)),
                    }};
                }}
                r += 1;
            }}
        }}
        c += 1;
    }}
    Err(Trap::Illegal(word))
}}

/// Decode against the set this machine implements.
///
/// A word the table cannot place is not automatically nonsense: the database may know it, and
/// naming it makes the trap useful. `decode_in` stays the pure table scan — a test needs the
/// unnamed answer to ask whether a row is really implemented.
pub const fn decode(word: Word) -> Result<Instr, Trap> {{
    match decode_in(RV32IM, word) {{
        Ok(instr) => Ok(instr),
        Err(_) => Err(crate::unexplained(word)),
    }}
}}
"#
    );
}

fn of(out: &mut String, insts: &[Inst]) {
    let _ = writeln!(
        out,
        "impl Instr {{\n    /// The instruction an `Op` and its operands name, without a word. `imm` is the\n    /// instruction's immediate, shift amount, or CSR address, whichever it reads.\n    pub const fn of(op: Op, rd: Xreg, rs1: Xreg, rs2: Xreg, imm: i32) -> Instr {{\n        match op {{"
    );
    for inst in insts {
        if let Some((generic, _, _)) = generic(inst) {
            let b = if inst.format == Format::R {
                "rs2".to_string()
            } else if inst.has("imm").is_some() {
                "Simm(imm)".to_string()
            } else {
                "Shamt((imm & 0x1f) as u8)".to_string()
            };
            let _ = writeln!(
                out,
                "            {} => Instr::{}({generic} {{ k: {}, rd, a: rs1, b: {b} }}),",
                inst.op(),
                inst.variant,
                algebra(inst)
            );
            continue;
        }
        let mut args = Vec::new();
        for field in &inst.fields {
            let value = match (field.name, field.ty) {
                ("rd", _) => "rd",
                ("rs1", _) => "rs1",
                ("rs2", _) => "rs2",
                ("csr", _) => {
                    "match Csr::from_address(imm as u32) { Some(csr) => csr, None => panic!(\"not a CSR this machine has\") }"
                }
                ("zimm", _) => "rs1.number()",
                ("shamt", _) => "Shamt((imm & 0x1f) as u8)",
                ("imm", "UImm") => "UImm(imm as u32)",
                ("imm", _) => "Simm(imm)",
                ("target", _) => "Offset(imm)",
                (other, _) => panic!("{}: field {other}", inst.mnemonic),
            };
            args.push(field_arg(field.name, value));
        }
        let body = if args.is_empty() {
            format!("Instr::{}({})", inst.variant, inst.variant)
        } else {
            format!(
                "Instr::{}({} {{ {} }})",
                inst.variant,
                inst.variant,
                args.join(", ")
            )
        };
        let _ = writeln!(out, "            {} => {body},", inst.op());
    }
    let _ = writeln!(out, "        }}\n    }}\n}}\n");
}

fn display(out: &mut String, insts: &[Inst]) {
    let _ = writeln!(
        out,
        "impl core::fmt::Display for Instr {{\n    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{\n        match *self {{"
    );
    for inst in insts {
        let binding = if inst.fields.is_empty() || inst.mnemonic == "fence" {
            "_"
        } else {
            "i"
        };
        let arm = format!("            Instr::{}({binding}) => ", inst.variant);
        let body = disassembly(inst);
        let _ = writeln!(out, "{arm}{body}");
    }
    let _ = writeln!(out, "        }}\n    }}\n}}\n");
}

fn disassembly(inst: &Inst) -> String {
    let name = &inst.mnemonic;
    if inst.fields.is_empty() {
        return format!("f.write_str(\"{name}\"),");
    }
    if inst.mnemonic == "fence" {
        return "f.write_str(\"fence\"),".to_string();
    }
    if generic(inst).is_some() {
        return format!(
            "write!(f, \"{name} {{}}, {{}}, {{}}\", i.rd, i.a, i.b),"
        );
    }
    let f = |n: &str| inst.has(n).is_some();
    match inst.format {
        Format::U => format!("write!(f, \"{name} {{}}, {{:#x}}\", i.rd, i.imm.0 >> 12),"),
        Format::J => format!("write!(f, \"{name} {{}}, {{}}\", i.rd, i.target.0),"),
        Format::B => format!("write!(f, \"{name} {{}}, {{}}, {{}}\", i.rs1, i.rs2, i.target.0),"),
        Format::S => format!("write!(f, \"{name} {{}}, {{}}({{}})\", i.rs2, i.imm.0, i.rs1),"),
        _ => {
            if f("csr") && f("zimm") {
                format!("write!(f, \"{name} {{}}, {{}}, {{}}\", i.rd, i.csr.name(), i.zimm),")
            } else if f("csr") {
                format!("write!(f, \"{name} {{}}, {{}}, {{}}\", i.rd, i.csr.name(), i.rs1),")
            } else if f("shamt") {
                format!("write!(f, \"{name} {{}}, {{}}, {{}}\", i.rd, i.rs1, i.shamt.0),")
            } else if f("imm") && f("rs1") && f("rd") && inst.family == "Load" {
                format!("write!(f, \"{name} {{}}, {{}}({{}})\", i.rd, i.imm.0, i.rs1),")
            } else if f("imm") {
                format!("write!(f, \"{name} {{}}, {{}}, {{}}\", i.rd, i.rs1, i.imm.0),")
            } else if inst.family == "Amo" && !f("rs2") {
                format!("write!(f, \"{name} {{}}, ({{}})\", i.rd, i.rs1),")
            } else if inst.family == "Amo" {
                format!("write!(f, \"{name} {{}}, {{}}, ({{}})\", i.rd, i.rs2, i.rs1),")
            } else {
                format!("write!(f, \"{name} {{}}, {{}}, {{}}\", i.rd, i.rs1, i.rs2),")
            }
        }
    }
}

fn mnemonic(out: &mut String, insts: &[Inst]) {
    let _ = writeln!(
        out,
        "/// Every mnemonic, as a value: `\"addi\".parse()`, iteration, and `Into<&'static str>`.\n\
         #[derive(Clone, Copy, PartialEq, Eq, Debug, strum::IntoStaticStr, strum::EnumString, strum::EnumIter, strum::VariantArray)]\npub enum Mnemonic {{"
    );
    for inst in insts {
        let _ = writeln!(out, "    /// {}", prose(inst));
        let _ = writeln!(out, "    #[strum(serialize = \"{}\")]", inst.mnemonic);
        let _ = writeln!(out, "    {},", inst.variant);
    }
    let _ = writeln!(
        out,
        "}}\n\nimpl Instr {{\n    /// What this instruction is called.\n    pub fn mnemonic(self) -> Mnemonic {{\n        match self {{"
    );
    for inst in insts {
        let _ = writeln!(
            out,
            "            Instr::{}(_) => Mnemonic::{},",
            inst.variant, inst.variant
        );
    }
    let _ = writeln!(out, "        }}\n    }}\n}}\n");
}
