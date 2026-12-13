//! The instruction layer, generated from the RISC-V unified database.
//!
//! `spec/fetch.sh` downloads the database's instruction definitions (`spec/udb/`, pinned to a
//! commit, ignored by git); this reads them and emits the trait, the `Instr` enum, the decoder, the
//! encoder, the disassembly, the mnemonic table and the dispatch. Transcribing those bits by hand
//! is a place a wrong instruction hides until a vector happens to cover it.
//!
//! The database supplies what no encoding file does: each instruction's `long_name`, its
//! `description`, and its `assembly` spelling — which is what the generated documentation says.
//!
//! What stays hand-written here is the *grouping*: which opcode class an instruction belongs to,
//! which extension trait it joins, and the family tag the Spade views read. Adding an extension is
//! a `Group` and its mnemonics in `FAMILIES`.

use std::collections::BTreeMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "build/codes.rs"]
mod codes;
#[path = "build/bytefield.rs"]
mod bytefield;
#[path = "build/csr.rs"]
mod csr;
#[path = "build/plic.rs"]
mod plic;
#[path = "build/inst.rs"]
mod inst;

/// One line of an extension file, as the decoder wants it.
struct Spec {
    name: String,
    opcode: u32,
    funct3: Option<u32>,
    /// The five bits an atomic splits on, without the `aq`/`rl` flags above them: this core does
    /// not reorder memory, and a program may set them.
    funct5: Option<u32>,
    funct7: Option<u32>,
    /// Bits `31..20`, for the privileged instructions told apart by the whole field.
    imm12: Option<u32>,
    bits: u32,
    mask: u32,
    /// The operand tokens, in the order the assembly names them: `rd`, `rs1`, `imm`.
    operands: Vec<String>,
    /// The database's one-line name: "Add immediate".
    long_name: String,
    /// Its prose, cut to the first sentence, for a hover.
    summary: String,
    /// True where the database requires a sixty-four-bit machine (`xlen: 64`).
    wide: bool,
}

/// One opcode class: what the table says it is, and which files contribute its rows.
struct Group {
    name: &'static str,
    opcode: u32,
    format: &'static str,
    /// The word the class is decoded at. A shift's `funct7` ends where the shift amount begins,
    /// so a thirty-two-bit class masks one bit more than the same row in a sixty-four-bit file.
    xlen: u32,
    sources: &'static [&'static str],
}

// region: groups
/// The classes. A row is any instruction in a source file whose opcode is this group's, so a
/// class is never a list of mnemonics that can fall out of step with the file.
const GROUPS: &[Group] = &[
    Group { name: "CLASS_LUI", opcode: 0b0110111, format: "U", xlen: 32, sources: &["I"] },
    Group { name: "CLASS_AUIPC", opcode: 0b0010111, format: "U", xlen: 32, sources: &["I"] },
    Group { name: "CLASS_JAL", opcode: 0b1101111, format: "J", xlen: 32, sources: &["I"] },
    Group { name: "CLASS_JALR", opcode: 0b1100111, format: "I", xlen: 32, sources: &["I"] },
    Group { name: "CLASS_BRANCH", opcode: 0b1100011, format: "B", xlen: 32, sources: &["I"] },
    Group { name: "CLASS_LOAD32", opcode: 0b0000011, format: "I", xlen: 32, sources: &["I"] },
    Group { name: "CLASS_LOAD64", opcode: 0b0000011, format: "I", xlen: 64, sources: &["I"] },
    Group { name: "CLASS_STORE32", opcode: 0b0100011, format: "S", xlen: 32, sources: &["I"] },
    Group { name: "CLASS_STORE64", opcode: 0b0100011, format: "S", xlen: 64, sources: &["I"] },
    Group { name: "CLASS_ALU_IMM", opcode: 0b0010011, format: "I", xlen: 32, sources: &["I"] },
    Group { name: "CLASS_ALU_IMM_W", opcode: 0b0011011, format: "I", xlen: 64, sources: &["I"] },
    Group { name: "CLASS_ALU", opcode: 0b0110011, format: "R", xlen: 32, sources: &["I", "M"] },
    Group { name: "CLASS_ALU_W", opcode: 0b0111011, format: "R", xlen: 64, sources: &["I", "M"] },
    Group { name: "CLASS_AMO32", opcode: 0b0101111, format: "R", xlen: 32, sources: &["Zalrsc", "Zaamo"] },
    Group { name: "CLASS_AMO64", opcode: 0b0101111, format: "R", xlen: 64, sources: &["Zalrsc", "Zaamo"] },
    Group { name: "CLASS_FENCE", opcode: 0b0001111, format: "I", xlen: 32, sources: &["I"] },
    Group { name: "CLASS_SYSTEM", opcode: 0b1110011, format: "I", xlen: 32, sources: &["I", "Zicsr"] },
];
// endregion: groups

/// `RV32IM`, in decode order: the same order the hand-written table had.
const RV32IM: &[&str] = &[
    "CLASS_LUI",
    "CLASS_AUIPC",
    "CLASS_JAL",
    "CLASS_JALR",
    "CLASS_BRANCH",
    "CLASS_LOAD32",
    "CLASS_STORE32",
    "CLASS_ALU_IMM",
    "CLASS_ALU",
    "CLASS_AMO32",
    "CLASS_FENCE",
    "CLASS_SYSTEM",
];

/// `RV64IM`: the same machine at sixty-four bits, with the classes that differ replaced.
const RV64IM: &[&str] = &[
    "CLASS_LUI",
    "CLASS_AUIPC",
    "CLASS_JAL",
    "CLASS_JALR",
    "CLASS_BRANCH",
    "CLASS_LOAD64",
    "CLASS_STORE64",
    "CLASS_ALU_IMM",
    "CLASS_ALU_IMM_W",
    "CLASS_ALU",
    "CLASS_ALU_W",
    "CLASS_AMO32",
    "CLASS_AMO64",
    "CLASS_FENCE",
    "CLASS_SYSTEM",
];

/// Instructions the spec names that this machine deliberately does not implement.
///
/// A row here is a decision, not a gap: remove one and the build fails until an `Op` exists for it.
const ABSENT: &[(&str, &str)] = &[("wfi", "the core has no wait-for-interrupt state")];

// region: compressed
/// The compressed mnemonics this crate decodes, by expansion in `expand`.
///
/// RVC is the one instruction table still written by hand — a halfword is a bit-shuffle of a
/// thirty-two-bit instruction's operands, so the table is shuffles into `Instr` rather than rows
/// into a decoder. It therefore has no `FAMILIES` member, and without this list the roadmap would
/// claim `c.add` is missing when the machine executes it. The rest of the C extension is
/// genuinely absent and is listed as such.
const COMPRESSED: &[&str] = &[
    "c.add", "c.addi", "c.addi16sp", "c.addi4spn", "c.and", "c.andi", "c.beqz", "c.bnez", "c.ebreak",
    "c.j", "c.jal", "c.jalr", "c.jr", "c.li", "c.lui", "c.lw", "c.lwsp", "c.mv", "c.nop", "c.or",
    "c.slli", "c.srai", "c.srli", "c.sub", "c.sw", "c.swsp", "c.xor",
];
// endregion: compressed

// region: hints
/// Instructions this machine executes correctly while calling them something else.
///
/// The database files an `aq`/`rl` atomic separately from the plain one and a hint separately from
/// the instruction it encodes as. This core ignores the ordering flags (it does not reorder memory)
/// and a hint *is* a no-op, so each of these is implemented — just not under the name that reached
/// it. Listing them is the rule; the alternative is a roadmap that claims work the machine does.
const HINTS: &[(&str, &str)] = &[
    ("fence.tso", "a total-store-order fence, executed as the fence it strengthens"),
    ("lpad", "a landing-pad hint, executed as the no-op it encodes"),
    ("ntl.all", "a non-temporal hint, executed as the no-op it encodes"),
    ("ntl.p1", "a non-temporal hint, executed as the no-op it encodes"),
    ("ntl.pall", "a non-temporal hint, executed as the no-op it encodes"),
    ("ntl.s1", "a non-temporal hint, executed as the no-op it encodes"),
    ("pause", "a spin-wait hint, executed as the fence it encodes"),
    ("prefetch.i", "a prefetch hint, executed as the no-op it encodes"),
    ("prefetch.r", "a prefetch hint, executed as the no-op it encodes"),
    ("prefetch.w", "a prefetch hint, executed as the no-op it encodes"),
];
// endregion: hints

// region: families
/// One instruction family: the members, and the mnemonic the specification gives each.
///
/// This is the one list that is ours rather than the spec's. What an instruction *means* is a
/// Rust variant; which bits encode it is `riscv-opcodes`. Everything else here is derived from
/// this list: the enums in the generated file, the decoder rows, and the `FromStr` that reads a
/// mnemonic back.
struct Family {
    name: &'static str,
    doc: &'static str,
    members: &'static [(&'static str, &'static str)],
}

const FAMILIES: &[Family] = &[
    Family {
        name: "Upper",
        doc: "`lui`, `auipc`: the U format, the immediate in the top twenty bits.",
        members: &[("Lui", "lui"), ("Auipc", "auipc")],
    },
    Family {
        name: "Jump",
        doc: "`jal`, `jalr`: the two ways to write the program counter.",
        members: &[("Jal", "jal"), ("Jalr", "jalr")],
    },
    Family {
        name: "Branch",
        doc: "The six conditional branches.",
        members: &[("Eq", "beq"), ("Ne", "bne"), ("Lt", "blt"), ("Ge", "bge"), ("Ltu", "bltu"), ("Geu", "bgeu")],
    },
    Family {
        name: "Load",
        doc: "The integer loads.",
        members: &[("B", "lb"), ("H", "lh"), ("W", "lw"), ("Bu", "lbu"), ("Hu", "lhu"), ("D", "ld"), ("Wu", "lwu")],
    },
    Family {
        name: "Store",
        doc: "The integer stores.",
        members: &[("B", "sb"), ("H", "sh"), ("W", "sw"), ("D", "sd")],
    },
    Family {
        name: "AluImm",
        doc: "Register-immediate arithmetic.",
        members: &[("Add", "addi"), ("Slt", "slti"), ("Sltu", "sltiu"), ("Xor", "xori"), ("Or", "ori"), ("And", "andi"), ("Addw", "addiw")],
    },
    Family {
        name: "Shift",
        doc: "The register-immediate shifts, whose immediate is an amount rather than a value.",
        members: &[("Sll", "slli"), ("Srl", "srli"), ("Sra", "srai"), ("Sllw", "slliw"), ("Srlw", "srliw"), ("Sraw", "sraiw")],
    },
    Family {
        name: "Alu",
        doc: "Register-register arithmetic, including the shifts.",
        members: &[("Add", "add"), ("Sub", "sub"), ("Sll", "sll"), ("Slt", "slt"), ("Sltu", "sltu"), ("Xor", "xor"), ("Srl", "srl"), ("Sra", "sra"), ("Or", "or"), ("And", "and"), ("Addw", "addw"), ("Subw", "subw"), ("Sllw", "sllw"), ("Srlw", "srlw"), ("Sraw", "sraw")],
    },
    Family {
        name: "MulDiv",
        doc: "The M extension: multiply and divide.",
        members: &[("Mul", "mul"), ("Mulh", "mulh"), ("Mulhsu", "mulhsu"), ("Mulhu", "mulhu"), ("Div", "div"), ("Divu", "divu"), ("Rem", "rem"), ("Remu", "remu"), ("Mulw", "mulw"), ("Divw", "divw"), ("Divuw", "divuw"), ("Remw", "remw"), ("Remuw", "remuw")],
    },
    Family {
        name: "Amo",
        doc: "The A extension: load-reserved, store-conditional, and the atomics.",
        members: &[("Lr", "lr.w"), ("Sc", "sc.w"), ("Swap", "amoswap.w"), ("Add", "amoadd.w"), ("Xor", "amoxor.w"), ("And", "amoand.w"), ("Or", "amoor.w"), ("Min", "amomin.w"), ("Max", "amomax.w"), ("Minu", "amominu.w"), ("Maxu", "amomaxu.w"), ("LrD", "lr.d"), ("ScD", "sc.d"), ("SwapD", "amoswap.d"), ("AddD", "amoadd.d"), ("XorD", "amoxor.d"), ("AndD", "amoand.d"), ("OrD", "amoor.d"), ("MinD", "amomin.d"), ("MaxD", "amomax.d"), ("MinuD", "amominu.d"), ("MaxuD", "amomaxu.d")],
    },
    Family {
        name: "CsrOp",
        doc: "The six CSR instructions.",
        members: &[("Rw", "csrrw"), ("Rs", "csrrs"), ("Rc", "csrrc"), ("Rwi", "csrrwi"), ("Rsi", "csrrsi"), ("Rci", "csrrci")],
    },
    Family {
        name: "Misc",
        doc: "A hint, the two environment calls, and the return from a trap.",
        members: &[("Fence", "fence"), ("Ecall", "ecall"), ("Ebreak", "ebreak"), ("Mret", "mret")],
    },
];
// endregion: families

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("a manifest directory"));
    let spec_dir = manifest.join("spec");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("an output directory"));

    let udb = spec_dir.join("udb");
    if !udb.is_dir() {
        panic!(
            "{}: the instruction database is not here\n\
             run `make spec` (or `riscv/isa/spec/fetch.sh`) to download it",
            udb.display()
        );
    }
    println!("cargo:rerun-if-changed=spec/udb");

    // The two code tables, from the same database the manual's `mcause` table is rendered from.
    let mut generated = String::new();
    generated.push_str("// Generated by `riscv/isa/build.rs` — do not edit.\n\n");
    codes::emit(
        &mut generated,
        "ExceptionCode",
        &codes::read_directory(&udb.join("exception_code")),
        "An exception code: what `mcause` holds with its interrupt bit clear.",
    );
    codes::emit(
        &mut generated,
        "InterruptCode",
        &codes::read_directory(&udb.join("interrupt_code")),
        "An interrupt code: what `mcause` holds with its interrupt bit set.",
    );
    // The control registers this machine touches. Named rather than all 105: a generated module for
    // a CSR nothing reads is a name the compiler never checks against a use.
    const CSRS: &[&str] = &[
        "mstatus", "mstatush", "misa", "mie", "mip", "mtvec", "mcause", "mepc", "mtval", "mscratch",
        "mhartid", "mvendorid", "marchid", "mimpid",
    ];
    let mut registers = String::new();
    registers.push_str("// Generated by `riscv/isa/build.rs` — do not edit.\n\n");
    registers.push_str(
        "/// A field's position, per XLEN. `None` where the field does not exist at that width —\n\
         /// `mcause.INT` is bit 31 on RV32 and bit 63 on RV64, and reading one as the other is a\n\
         /// machine that reports an interrupt it never took.\n\
         #[derive(Clone, Copy, Debug)]\n\
         pub struct Located {\n\
         \x20   pub rv32: Option<(u8, u8)>,\n\
         \x20   pub rv64: Option<(u8, u8)>,\n\
         }\n\n\
         impl Located {\n\
         \x20   /// The field's `(offset, width)` at this XLEN, if it exists there.\n\
         \x20   pub const fn at(self, xlen: u32) -> Option<(u8, u8)> {\n\
         \x20       if xlen == 32 { self.rv32 } else { self.rv64 }\n\
         \x20   }\n\n\
         \x20   /// The field's bits, shifted into place, at this XLEN.\n\
         \x20   pub const fn mask(self, xlen: u32) -> u32 {\n\
         \x20       match self.at(xlen) {\n\
         \x20           Some((offset, width)) => {\n\
         \x20               if width >= 32 { u32::MAX } else { ((1u32 << width) - 1) << offset }\n\
         \x20           }\n\
         \x20           None => 0,\n\
         \x20       }\n\
         \x20   }\n\
         \x20   /// The field's low bit, at this XLEN.\n\
         \x20   pub const fn offset(self, xlen: u32) -> Option<u8> {\n\
         \x20       match self.at(xlen) {\n\
         \x20           Some((offset, _)) => Some(offset),\n\
         \x20           None => None,\n\
         \x20       }\n\
         \x20   }\n\
         }\n\n",
    );
    for name in CSRS {
        let path = udb.join("csr").join(format!("{name}.yaml"));
        let register = csr::read(&path);
        match register {
            Some(register) => csr::emit(&mut registers, &register),
            None => panic!("{}: no usable definition", path.display()),
        }
    }
    // The PMP configuration byte is the one register the database does not carry, and its drawing is
    // in the tidy form — bit numbers over fields, spans summing to `boxes-per-row` — so its bits come
    // out of the picture by arithmetic rather than from a table somebody typed.
    let pmpcfg = spec_dir.join("priv/images/bytefield/pmpcfg.edn");
    let mut pmp = String::from("// Generated by `riscv/isa/build.rs` from `spec/priv/images/bytefield/pmpcfg.edn`.\n\n");
    pmp.push_str("use crate::field::Field;\n\n");
    if !pmpcfg.is_file() {
        panic!(
            "{}: the manual's bytefield is not here\n\
             run `make spec` (or `riscv/isa/spec/priv.sh`) to download the machine chapter",
            pmpcfg.display()
        );
    }
    match bytefield::read(&pmpcfg) {
        Some(drawn) => {
            for field in drawn {
                pmp.push_str(&format!(
                    "/// `pmpcfg.{}` — bits {}..{}.\n\
                     pub const {}: Field = Field::new({}, {});\n",
                    field.name,
                    field.offset + field.width - 1,
                    field.offset,
                    field.name,
                    field.offset,
                    field.width
                ));
            }
        }
        None => panic!(
            "{}: the drawing is not in the form this reader handles — the bit-number row's spans \
             must sum to `boxes-per-row`, and every row after it must too",
            pmpcfg.display()
        ),
    }
    let pmp_path = out_dir.join("pmp_field.rs");
    fs::write(&pmp_path, &pmp).unwrap_or_else(|e| panic!("{}: {e}", pmp_path.display()));

    // The interrupt controller's memory map, from the controller's own specification — three block
    // offsets named in sentences and two strides that are the gap between context 0 and context 1.
    let plic_spec = spec_dir.join("plic/riscv-plic.adoc");
    if !plic_spec.is_file() {
        panic!(
            "{}: the PLIC specification is not here\n\
             run `make spec` (or `riscv/isa/spec/plic.sh`) to download it",
            plic_spec.display()
        );
    }
    let text = fs::read_to_string(&plic_spec)
        .unwrap_or_else(|e| panic!("{}: {e}", plic_spec.display()));
    let map = plic::read(&text)
        .unwrap_or_else(|| panic!("{}: the memory map is not where this reader looks", plic_spec.display()));
    let mut plic_file = String::from(
        "// Generated by `riscv/isa/build.rs` from `spec/plic/riscv-plic.adoc`.\n\
         //\n\
         // Every number here is the controller specification's: the three block offsets are the\n\
         // sentences that name them, and the two strides are the gaps its memory map shows between\n\
         // context 0's copy of a register and context 1's.\n\n",
    );
    let row = |name: &str, doc: &str, value: u32| {
        format!("/// {doc}\npub const {name}: usize = {value:#x};\n")
    };
    plic_file.push_str(&row("PRIORITY", "Per-source priority words.", map.priority));
    plic_file.push_str(&row("PENDING", "Per-source pending bits.", map.pending));
    plic_file.push_str(&row("ENABLE", "Context 0's enable bits.", map.enable));
    plic_file.push_str(&row(
        "ENABLE_STRIDE",
        "Bytes between one context's enable block and the next.",
        map.enable_stride,
    ));
    plic_file.push_str(&row(
        "CONTEXT",
        "Context 0's threshold and claim/complete pair.",
        map.context,
    ));
    plic_file.push_str(&row(
        "CONTEXT_STRIDE",
        "Bytes between one context's pair and the next.",
        map.context_stride,
    ));
    plic_file.push_str(&row("SOURCES", "Sources the specification's map describes.", map.sources));
    let plic_path = out_dir.join("plic_map.rs");
    fs::write(&plic_path, &plic_file).unwrap_or_else(|e| panic!("{}: {e}", plic_path.display()));

    let csr_path = out_dir.join("csr.rs");
    fs::write(&csr_path, &registers).unwrap_or_else(|e| panic!("{}: {e}", csr_path.display()));

    let codes_path = out_dir.join("codes.rs");
    fs::write(&codes_path, &generated).unwrap_or_else(|e| panic!("{}: {e}", codes_path.display()));

    // Every instruction definition, keyed by the directory the database files it in.
    let mut sources: BTreeMap<&str, Vec<Spec>> = BTreeMap::new();
    for group in GROUPS {
        for source in group.sources {
            if sources.contains_key(source) {
                continue;
            }
            let directory = udb.join(source);
            let mut rows = Vec::new();
            for entry in fs::read_dir(&directory)
                .unwrap_or_else(|e| panic!("{}: {e}", directory.display()))
            {
                let path = entry.expect("a directory entry").path();
                if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
                    continue;
                }
                let text = fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                if let Some(row) = parse(&text) {
                    rows.push(row);
                }
            }
            assert!(!rows.is_empty(), "{}: no instructions", directory.display());
            sources.insert(source, rows);
        }
    }

    let mut out = String::from("// Generated by riscv/isa/build.rs from `riscv/isa/spec` — do not edit.\n\n");
    emit_families(&mut out);
    let instructions = inst::collect(&sources, GROUPS);
    inst::emit(&mut out, &instructions);
    for group in GROUPS {
        let mut rows: Vec<&Spec> = group
            .sources
            .iter()
            .flat_map(|source| sources[*source].iter())
            .filter(|row| in_class(group, row))
            .collect();
        // Encoding order, which is also the order the manual lists them in and the order the views
        // draw. A directory listing is not an order: without this, two machines generate two
        // different tables from the same database.
        rows.sort_by_key(|row| {
            (
                row.funct7.unwrap_or(0),
                row.funct5.unwrap_or(0),
                row.funct3.unwrap_or(0),
                row.imm12.unwrap_or(0),
                row.name.clone(),
            )
        });
        assert!(!rows.is_empty(), "{}: no rows in its source files", group.name);
        let _ = writeln!(
            out,
            "const {}: Class = Class::new(0b{:07b}, Format::{}, &[",
            group.name, group.opcode, group.format
        );
        for row in &rows {
            match op_expression(&row.name) {
                Some(expression) => {
                    let _ = writeln!(out, "    {},", constructor(row, &expression, group));
                }
                None if ABSENT.iter().any(|(name, _)| *name == row.name) => {}
                None => panic!(
                    "spec: `{}` has no member in FAMILIES and is not declared ABSENT",
                    row.name
                ),
            }
        }
        let _ = writeln!(out, "]);");
    }

    let _ = writeln!(
        out,
        "\npub const RV32IM: &[Class] = &[{}];",
        RV32IM.join(", ")
    );
    let _ = writeln!(
        out,
        "pub const RV64IM: &[Class] = &[{}];",
        RV64IM.join(", ")
    );

    emit_roadmap(&mut out, &udb);

    fs::write(out_dir.join("decoder.rs"), out).expect("write decoder.rs");
}

/// What the database defines, and what this crate does with it.
///
/// The gap is the roadmap. Every row in `spec/udb` is either implemented (a `FAMILIES` member, or a
/// compressed form `expand` handles) or it is listed here by name and encoding, so the machine can
/// say "`cbo.zero`, not implemented" instead of "illegal instruction", and the count per extension
/// is computed rather than written down.
fn emit_roadmap(out: &mut String, udb: &Path) {
    struct Row {
        extension: String,
        mnemonic: String,
        bits: u32,
        mask: u32,
        /// Whether the instruction's immediate field is a CSR address rather than a number.
        csr: bool,
    }

    let mut rows: Vec<Row> = Vec::new();
    let mut directories: Vec<PathBuf> = fs::read_dir(udb)
        .unwrap_or_else(|e| panic!("{}: {e}", udb.display()))
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.is_dir())
        .collect();
    directories.sort();
    for directory in directories {
        let extension = directory
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a directory name")
            .to_string();
        let mut files: Vec<PathBuf> = fs::read_dir(&directory)
            .unwrap_or_else(|e| panic!("{}: {e}", directory.display()))
            .map(|entry| entry.expect("a directory entry").path())
            .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("yaml"))
            .collect();
        files.sort();
        for path in files {
            let text = fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let Some((name, matched, assembly)) = name_and_match(&text) else {
                continue;
            };
            // A `.layout`-style file has no instruction name; the schema's own `kind` says which
            // files are instructions, and the ones that are not never reach here with a `match`.
            let Some((bits, mask)) = pattern(&matched) else {
                continue;
            };
            rows.push(Row {
                extension: extension.clone(),
                mnemonic: name,
                bits,
                csr: assembly.contains("csr"),
                mask,
            });
        }
    }

    // Implemented is a question about the mnemonic, not about the file: `add` is in `I`, `mul` is
    // in `M`, and both are this machine's.
    let named = |name: &str| {
        FAMILIES
            .iter()
            .any(|family| family.members.iter().any(|(_, mnemonic)| *mnemonic == name))
            || COMPRESSED.contains(&name)
    };
    let implemented = |name: &str, opcode: u32| {
        // `amoadd.w.aq` is `amoadd.w` with a flag this core ignores, so the base row is the whole
        // answer — but only on the atomic opcode. `lb.aq` is Zabha's atomic *load*, a different
        // instruction at `0b0101111`, and its base `lb` is a plain load at `0b0000011`.
        // The base has to be an *atomic* this crate has: Zabha's `lb.aq` shares the atomic opcode
        // but its base `lb` is a plain load at another opcode entirely, so the name is not proof.
        let base = if opcode == 0b0101111 {
            name.strip_suffix(".aqrl")
                .or_else(|| name.strip_suffix(".aq"))
                .or_else(|| name.strip_suffix(".rl"))
                .unwrap_or(name)
        } else {
            name
        };
        let amo_base = FAMILIES
            .iter()
            .find(|family| family.name == "Amo")
            .is_some_and(|family| family.members.iter().any(|(_, mnemonic)| *mnemonic == base));
        named(name) || amo_base || HINTS.iter().any(|(hint, _)| *hint == name)
    };

    let mut counts: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for row in &rows {
        let entry = counts.entry(row.extension.clone()).or_insert((0, 0));
        entry.0 += 1;
        if implemented(&row.mnemonic, row.bits & 0x7f) {
            entry.1 += 1;
        }
    }

    let mut missing: Vec<&Row> = rows
        .iter()
        .filter(|row| !implemented(&row.mnemonic, row.bits & 0x7f))
        // Only a pattern that pins the whole opcode can name a word: anything less would claim
        // half the encoding space. Compressed rows are sixteen bits wide, so they are counted in
        // the summary and left out of the lookup.
        .filter(|row| row.mask & 0x7f == 0x7f)
        .collect();
    missing.sort_by(|a, b| (a.extension.as_str(), a.mnemonic.as_str()).cmp(&(b.extension.as_str(), b.mnemonic.as_str())));
    missing.dedup_by(|a, b| a.extension == b.extension && a.mnemonic == b.mnemonic);
    // The most specific row first, which is how a decoder resolves an alias: `zext.h` pins the
    // source register to zero and `pack` does not, so a word with a zero source is `zext.h` and
    // any other is `pack`. Ties fall back to the sorted name, so two machines agree.
    missing.sort_by(|a, b| {
        b.mask.count_ones().cmp(&a.mask.count_ones()).then_with(|| {
            (a.extension.as_str(), a.mnemonic.as_str()).cmp(&(b.extension.as_str(), b.mnemonic.as_str()))
        })
    });

    let _ = writeln!(
        out,
        "\n/// One instruction the database defines and this crate does not implement.\n\
         ///\n\
         /// The encoding is here so a word can be named: `decode` reports the mnemonic instead of\n\
         /// calling it illegal, which is the difference between a roadmap and a mystery.\n\
         #[derive(Clone, Copy, PartialEq, Eq, Debug)]\n\
         pub struct Missing {{\n\
             /// The extension the database files it under, as its directory names it.\n\
             pub extension: &'static str,\n\
             pub mnemonic: &'static str,\n\
             pub bits: Word,\n\
             pub mask: Word,\n\
         }}"
    );
    let _ = writeln!(out, "\npub const MISSING: &[Missing] = &[");
    for row in &missing {
        let _ = writeln!(
            out,
            "    Missing {{ extension: \"{}\", mnemonic: \"{}\", bits: 0b{:032b}, mask: 0b{:032b} }},",
            row.extension, row.mnemonic, row.bits, row.mask
        );
    }
    let _ = writeln!(out, "];");

    let _ = writeln!(
        out,
        "\n/// The instructions this machine executes under another name: hints, and atomics whose\n\
         /// ordering flags it ignores. The generator decides them; the manual prints them.\n\
         pub const HINTS: &[(&str, &str)] = &["
    );
    for (name, why) in HINTS {
        let _ = writeln!(out, "    (\"{name}\", \"{why}\"),");
    }
    let _ = writeln!(out, "];");

    // Every mnemonic the database spells, with the word it encodes when its operands are zero.
    // This is what "all assembly compiles" means here: a name the specification uses is a name this
    // crate can turn into a word, whether or not the machine has a body for it.
    let mut assembleable: Vec<(String, u32)> = Vec::new();
    for row in &rows {
        if row.mask & 0x7f != 0x7f {
            // Compressed rows are sixteen bits and `expand` is hand-written; they assemble through
            // `expand`'s inverse, not through this table.
            continue;
        }
        // A CSR instruction's "immediate" is an address, and address zero is not a register this
        // machine has, so the zero-operand word would be undecodable by construction. `mscratch`
        // is the one the table's own sample word uses, for the same reason.
        let bits = if row.mask & 0x7f == 0x7f && row.bits & 0x7f == 0b1110011 && row.csr {
            row.bits | (0x340 << 20)
        } else {
            row.bits
        };
        assembleable.push((row.mnemonic.clone(), bits));
    }
    assembleable.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    assembleable.dedup_by(|a, b| a.0 == b.0);
    let _ = writeln!(
        out,
        "\n/// Every mnemonic the database spells, with the word it encodes with every operand zero.\n\
         ///\n\
         /// Sorted by name, so `assemble` can binary-search it. A name here that the machine does\n\
         /// not execute is not a failure: the word decodes, and `decode` names it, so the trap says\n\
         /// which instruction was met rather than that something went wrong.\n\
         pub const ASSEMBLABLE: &[(&str, Word)] = &["
    );
    for (mnemonic, bits) in &assembleable {
        let _ = writeln!(out, "    (\"{mnemonic}\", 0b{bits:032b}),");
    }
    let _ = writeln!(out, "];");

    let defined: u32 = counts.values().map(|(defined, _)| *defined).sum();
    let implemented: u32 = counts.values().map(|(_, done)| *done).sum();
    let _ = writeln!(
        out,
        "\n/// How many instructions the database defines, and how many of them this crate executes.\n\
         pub const DEFINED: u32 = {defined};\n\
         pub const IMPLEMENTED: u32 = {implemented};"
    );

    let _ = writeln!(
        out,
        "\n/// Every extension the database has, with how many instructions it defines and how many\n\
         /// of those this crate decodes. The subtraction is the roadmap, computed at build time.\n\
         pub const EXTENSIONS: &[(&str, u32, u32)] = &["
    );
    for (extension, (defined, done)) in &counts {
        let _ = writeln!(out, "    (\"{extension}\", {defined}, {done}),");
    }
    let _ = writeln!(out, "];");

    let _ = writeln!(
        out,
        "\n/// The instruction this word is, when the database has it and this crate does not.\n\
         pub const fn unimplemented(word: Word) -> Option<&'static str> {{\n\
             let mut i = 0;\n\
             while i < MISSING.len() {{\n\
                 if word & MISSING[i].mask == MISSING[i].bits {{\n\
                     return Some(MISSING[i].mnemonic);\n\
                 }}\n\
                 i += 1;\n\
             }}\n\
             None\n\
         }}"
    );
}

/// An instruction file's `name` and `match`, read without interpreting anything else — the roadmap
/// has to survive extensions this crate will never implement, so it must not care about operands,
/// widths or prose.
fn name_and_match(text: &str) -> Option<(String, String, String)> {
    let mut name = String::new();
    let mut matched = String::new();
    let mut assembly = String::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("name: ") {
            if name.is_empty() {
                name = rest.trim().to_string();
            }
        } else if let Some(rest) = line.strip_prefix("assembly: ") {
            if assembly.is_empty() {
                assembly = rest.trim().to_string();
            }
        } else if let Some(rest) = line.trim_start().strip_prefix("match: ") {
            if matched.is_empty() {
                matched = rest.trim().trim_matches('"').to_string();
            }
        }
    }
    (!name.is_empty() && !matched.is_empty()).then_some((name, matched, assembly))
}

/// The families, as the enums the crate uses. The mnemonic is on the variant, so `strum` gives the
/// spelling, the parse and the iteration, and nothing in the crate writes a mnemonic twice.
fn emit_families(out: &mut String) {
    for family in FAMILIES {
        let _ = writeln!(out, "/// {}", family.doc);
        let _ = writeln!(
            out,
            "#[derive(Clone, Copy, PartialEq, Eq, Debug, strum::IntoStaticStr, strum::EnumString, strum::EnumIter, strum::VariantArray)]"
        );
        let _ = writeln!(out, "pub enum {} {{", family.name);
        for (variant, mnemonic) in family.members {
            let _ = writeln!(out, "    #[strum(serialize = \"{mnemonic}\")]");
            let _ = writeln!(out, "    {variant},");
        }
        let _ = writeln!(out, "}}\n");
        // The crate's own spelling of the same thing: `strum` owns the strings, this is the call
        // site every match arm already had.
        let _ = writeln!(
            out,
            "impl {name} {{\n    /// The mnemonic the ISA gives this member.\n    pub fn name(self) -> &'static str {{\n        self.into()\n    }}\n\n    /// How many members the family has — the spec's count, not a literal.\n    pub const COUNT: usize = <{name} as strum::VariantArray>::VARIANTS.len();\n}}",
            name = family.name
        );
    }

    let _ = writeln!(
        out,
        "/// Any instruction: the row tag, so a table stays one const array of one type.\n#[derive(Clone, Copy, PartialEq, Eq, Debug)]\npub enum Op {{"
    );
    for family in FAMILIES {
        let _ = writeln!(out, "    {}({}),", op_variant(family.name), family.name);
    }
    let _ = writeln!(out, "}}\n");

    let _ = writeln!(
        out,
        "impl Op {{\n    /// The mnemonic the ISA gives this instruction.\n    pub fn name(self) -> &'static str {{\n        match self {{"
    );
    for family in FAMILIES {
        let _ = writeln!(
            out,
            "            Op::{}(k) => k.into(),",
            op_variant(family.name)
        );
    }
    let _ = writeln!(out, "        }}\n    }}\n}}\n");

    let _ = writeln!(
        out,
        "impl core::str::FromStr for Op {{\n    type Err = strum::ParseError;\n\n    /// A mnemonic back to the instruction it names.\n    fn from_str(text: &str) -> Result<Op, Self::Err> {{"
    );
    for family in FAMILIES {
        let _ = writeln!(
            out,
            "        if let Ok(k) = text.parse::<{}>() {{\n            return Ok(Op::{}(k));\n        }}",
            family.name,
            op_variant(family.name)
        );
    }
    let _ = writeln!(
        out,
        "        Err(strum::ParseError::VariantNotFound)\n    }}\n}}\n"
    );

    let _ = writeln!(
        out,
        "impl core::fmt::Display for Op {{\n    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{\n        f.write_str(self.name())\n    }}\n}}\n"
    );
}

/// The `Op` variant a family becomes. Everything is the family's own name but one: `CsrOp` is
/// `Op::Csr`, because the operation and the family are the same word in the ISA's prose.
fn op_variant(family: &str) -> &str {
    match family {
        "CsrOp" => "Csr",
        other => other,
    }
}

/// Whether a row belongs to a class. The opcode decides, except for the atomics: word and
/// doubleword share `0b0101111`, so the width decides between them.
pub(crate) fn in_class(group: &Group, row: &Spec) -> bool {
    if row.opcode != group.opcode {
        return false;
    }
    if !(known(&row.name) || ABSENT.iter().any(|(name, _)| *name == row.name)) {
        return false;
    }
    // A sixty-four-bit class is a superset — it decodes everything the thirty-two-bit one does —
    // except for the atomics, where the two halves are separate classes and neither is a superset.
    if group.name == "CLASS_AMO64" {
        return row.wide;
    }
    group.xlen == 64 || !row.wide
}

/// Whether this machine implements a mnemonic. The database carries more instructions than this
/// crate does — `fence.tso`, the `aq`/`rl` spellings, `sret` — and the ones outside `FAMILIES` are
/// simply not this machine's.
pub(crate) fn known(mnemonic: &str) -> bool {
    FAMILIES
        .iter()
        .any(|family| family.members.iter().any(|(_, name)| *name == mnemonic))
}

/// The constructor for a mnemonic: `Op::Alu(Alu::Add)`.
fn op_expression(mnemonic: &str) -> Option<String> {
    for family in FAMILIES {
        for (variant, name) in family.members {
            if *name == mnemonic {
                return Some(format!("Op::{}({}::{variant})", op_variant(family.name), family.name));
            }
        }
    }
    None
}

/// The constructor a row needs, in the order of what discriminates it.
///
/// The atomics are the one class told apart above `funct3` (by `funct5`), and that is a property of
/// the class, not of a line: `mret` also pins bits 28..27, inside its `31..20` field.
fn constructor(row: &Spec, op: &str, group: &Group) -> String {
    let funct3 = row.funct3.unwrap_or(0);
    if let Some(funct5) = row.funct5.filter(|_| group.opcode == 0b0101111) {
        return format!("f5({op}, {funct3}, 0b{funct5:05b})");
    }
    if let Some(imm12) = row.imm12 {
        return format!("imm({op}, {funct3}, 0b{:07b}, {})", imm12 >> 5, imm12 & 0x1f);
    }
    if let Some(funct7) = row.funct7 {
        return format!("f7({op}, {funct3}, 0b{funct7:07b})");
    }
    // A shift row pins `31..26` because a sixty-four-bit machine shifts by six bits. At thirty-two
    // bits the amount is five, so bit 25 is part of `funct7`, and the class's width says so.
    let upper = 0x3f << 26;
    if group.xlen == 32 && row.mask & upper == upper {
        let funct7 = (row.bits >> 25) & 0x7f;
        return format!("f7({op}, {funct3}, 0b{funct7:07b})");
    }
    if row.funct3.is_some() {
        return format!("f3({op}, {funct3})");
    }
    format!("plain({op})")
}

/// Parse one instruction's YAML from the unified database.
///
/// The file is regular: keys at column zero, one block scalar (`description: |`) and a few nested
/// one-of-each (`encoding.match`, `definedBy…extension.name`). That is read with a line scan rather
/// than a YAML dependency — the shape is fixed by the schema, and a parser that only knows this
/// shape is a parser that cannot silently accept something else.
fn parse(text: &str) -> Option<Spec> {
    let mut name = String::new();
    let mut long_name = String::new();
    let mut assembly = String::new();
    let mut description = String::new();
    let mut matched = String::new();
    let mut extension = String::new();
    let mut in_description = false;

    for line in text.lines() {
        if in_description {
            if line.starts_with("  ") {
                description.push_str(line.trim());
                description.push(' ');
                continue;
            }
            in_description = false;
        }
        if let Some(rest) = line.strip_prefix("name: ") {
            name = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("long_name: ") {
            long_name = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("assembly: ") {
            assembly = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("description: |") {
            let _ = rest;
            in_description = true;
        } else if let Some(rest) = line.strip_prefix("description: ") {
            // Some files write the prose inline; most use a block scalar.
            description.push_str(rest.trim());
            description.push(' ');
        } else if let Some(rest) = line.trim_start().strip_prefix("match: ") {
            // The database indents `match` by two or by four, depending on the file.
            if matched.is_empty() {
                matched = rest.trim().trim_matches('"').to_string();
            }
        } else if line.trim_start().starts_with("- extension:")
            || line.trim_start().starts_with("extension:")
        {
            // The extension is named on the next line: `name: I`.
        } else if extension.is_empty() && line.trim_start().starts_with("name: ") {
            let candidate = line.trim_start().trim_start_matches("name: ").trim();
            if !candidate.is_empty() && candidate.chars().all(|c| c.is_ascii_alphanumeric()) {
                extension = candidate.to_string();
            }
        }
    }

    if name.is_empty() || matched.len() != 32 {
        return None;
    }
    let (bits, mask) = pattern(&matched)?;
    if mask & 0x7f != 0x7f {
        return None;
    }

    Some(Spec {
        name,
        opcode: bits & 0x7f,
        funct3: field(bits, mask, 14, 12),
        funct5: field(bits, mask, 31, 27),
        funct7: field(bits, mask, 31, 25),
        imm12: field(bits, mask, 31, 20),
        bits,
        mask,
        operands: operands(&assembly),
        long_name,
        summary: first_sentence(&description),
        wide: text.contains("xlen: 64"),
    })
}

/// A `match` string, most significant bit first, to the bits it pins and the mask of those bits.
fn pattern(matched: &str) -> Option<(u32, u32)> {
    let (mut bits, mut mask) = (0u32, 0u32);
    for (index, ch) in matched.chars().enumerate() {
        let bit = 31 - index as u32;
        match ch {
            '1' => {
                bits |= 1 << bit;
                mask |= 1 << bit;
            }
            '0' => mask |= 1 << bit,
            '-' => {}
            _ => return None,
        }
    }
    Some((bits, mask))
}

/// A field's value, or `None` where the encoding does not pin every bit of it.
fn field(bits: u32, mask: u32, hi: u32, lo: u32) -> Option<u32> {
    let width = hi - lo + 1;
    let field = ((1u64 << width) - 1) as u32;
    let shifted = field << lo;
    (mask & shifted == shifted).then(|| (bits >> lo) & field)
}

/// The database's `assembly`, as the operand tokens this crate uses: `xd` is `rd`, `xs1` is `rs1`,
/// and the immediate's spelling is the one the encoding has.
fn operands(assembly: &str) -> Vec<String> {
    let mut out = Vec::new();
    // `xd, imm(xs1)` is three operands; `""` (the environment calls) is none.
    for token in assembly
        .trim_matches('"')
        .split([',', '(', ')', ' '])
    {
        let token = token.trim();
        let named = match token {
            "" | "pred" | "succ" => continue,
            "xd" => "rd",
            "xs1" => "rs1",
            "xs2" => "rs2",
            "csr" => "csr",
            "shamt" => "shamt",
            other if other.starts_with("imm") || other == "offset" => "imm",
            other => panic!("{other}: no operand for this name"),
        };
        if !out.iter().any(|o| o == named) {
            out.push(named.to_string());
        }
    }
    out
}

/// The first sentence of the prose, which is what a hover has room for.
fn first_sentence(description: &str) -> String {
    let clean = description
        .split("<%") // the database's ERB, which only its own build evaluates
        .next()
        .unwrap_or("")
        .trim();
    let end = clean.find(". ").map(|i| i + 1).unwrap_or(clean.len());
    clean[..end].trim().to_string()
}
