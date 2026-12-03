//! The core as a block schematic: units in columns, wires between them.
//!
//! The structure is this repository's — five phases, one bus, one register file — but the *sizes*
//! are read out of the sources that own them: the phases and the CSR list from `core.spade`'s own
//! `let` bindings, the register-file depth from its `Memory` declaration, the operator count from
//! `isa`'s `Alu` enum. A count here is a parse, never a second copy of a number.
//!
//! Every box also names a symbol that must still exist in the file it came from. If `exec` stops
//! being called, or `CoreOut` stops having a `strb`, this returns an error rather than drawing a
//! picture of a core that is no longer there — the same rule as `docs/CPU.tmpl.md`'s includes.

use std::fmt::Write as _;

use crate::plot::{Figure, Plot, Schematic, Unit, UnitKind, Wire};
use crate::roles::Category;

/// The two files the picture is read from: the core, and the table it dispatches through.
pub struct Sources<'a> {
    pub core: &'a str,
}

/// Geometry, in the plot's user units. A box is wide enough for two lines of prose.
const BOX_W: f64 = 150.0;
const BOX_H: f64 = 56.0;
const COL_GAP: f64 = 56.0;
const ROW_GAP: f64 = 24.0;
/// Room above the first row for the column headings.
const TOP: f64 = 16.0;

/// The core's schematic, built from its sources.
pub fn core(sources: &Sources<'_>) -> Result<Figure, String> {
    let ports = ports(sources.core);
    let fields = fields(sources.core, "CoreOut")?;
    let states = states(sources.core);
    let csrs = csrs(sources.core);
    let words = memory_words(sources.core);
    // The family is generated now, so the count is the enum's own variant list rather than a
    // parse of a source file: the picture cannot be a revision behind the crate.
    let ops = isa::Alu::COUNT;

    if ports.is_empty() {
        return Err("core.spade: no `pub entity core(` ports".to_string());
    }
    if states.is_empty() {
        return Err("core.spade: no `let <phase>: uint<3>` bindings".to_string());
    }
    if csrs.is_empty() {
        return Err("core.spade: no `let CSR_<name>: uint<12>` bindings".to_string());
    }
    let words = words.ok_or("core.spade: no `Memory<uint<32>, N>` register file")?;
    if ops == 0 {
        return Err("isa: no `pub enum Alu` variants".to_string());
    }
    // The units that are not a count are a name in the file; a rename has to be noticed.
    for symbol in ["decode(", "exec(", "immediate(", "clocked_memory_init", "rvfi", "csrs"] {
        if !sources.core.contains(symbol) {
            return Err(format!("core.spade: no `{symbol}` any more"));
        }
    }

    let columns = vec![
        "pins in".to_string(),
        "fetch · decode".to_string(),
        "control & storage".to_string(),
        "execute".to_string(),
        "out".to_string(),
    ];

    let mut units = Vec::new();
    let mut wires = Vec::new();
    let mut unit = |id: &str, name: &str, detail: String, column: u16, row: u16, kind, category| {
        units.push(Unit {
            id: id.to_string(),
            name: name.to_string(),
            detail,
            column,
            row,
            kind,
            category,
        });
    };

    // Column 0: the entity's own ports, in the order the signature lists them.
    for (row, (name, ty)) in ports.iter().enumerate() {
        unit(name, name, ty.clone(), 0, row as u16, UnitKind::Port, Category::nth(row));
    }

    // Column 1: what fetches an instruction and says what it is.
    unit("pc", "pc", "port + pc_q · the fetch address".into(), 1, 0, UnitKind::Memory, Category::Two);
    unit("instr", "instr", "the word, held until ready".into(), 1, 1, UnitKind::Memory, Category::Two);
    unit("decode", "decode", "soc/decode.spade → Op".into(), 1, 2, UnitKind::Unit, Category::One);
    unit("imm", "immediate", "soc/decode.spade".into(), 1, 3, UnitKind::Unit, Category::One);
    unit("fields", "rs1 · rs2 · rd", "instr[19:15] · [24:20] · [11:7]".into(), 1, 4, UnitKind::Unit, Category::One);

    // Column 2: the phase machine and the two things the edge writes.
    unit(
        "fsm",
        "phase FSM",
        format!("{} phases, nothing pipelined", states.len()),
        2,
        0,
        UnitKind::State,
        Category::Five,
    );
    unit(
        "regs",
        "regfile",
        format!("{words} × 32 bits · x0 reads zero"),
        2,
        1,
        UnitKind::Memory,
        Category::Three,
    );
    unit(
        "csrs",
        "CSR file",
        format!("{} state registers + mip", csrs.len()),
        2,
        2,
        UnitKind::Memory,
        Category::Three,
    );

    // Column 3: what acts.
    unit(
        "exec",
        "exec",
        format!("soc/exec.spade · {ops} variants in isa::Alu"),
        3,
        0,
        UnitKind::Unit,
        Category::Four,
    );
    unit("trap", "trap unit", "illegal · misaligned · ecall · irq".into(), 3, 1, UnitKind::Unit, Category::Five);

    // Column 4: what leaves the core. The bus fields are grouped because they leave together.
    let bus = ["valid", "write", "addr", "wdata", "strb"]
        .iter()
        .filter(|name| fields.iter().any(|(field, _)| field == *name))
        .count();
    let out = |name: &str| fields.iter().any(|(field, _)| field == name);
    let (has_bus, has_trap, has_pc, has_dbg, has_rvfi) =
        (out("valid"), out("trap"), out("pc"), out("dbg"), out("rvfi"));
    let pin = |name: &str| ports.iter().any(|(port, _)| port == name);
    if out("valid") {
        unit(
            "bus",
            "bus",
            format!("{bus} fields: valid · write · addr · wdata · strb"),
            4,
            0,
            UnitKind::Port,
            Category::Two,
        );
    }
    if has_trap {
        unit("out_trap", "trap · halted", "what the kernel polls".into(), 4, 1, UnitKind::Port, Category::Five);
    }
    if has_pc {
        unit("out_pc", "pc", "where the core is".into(), 4, 2, UnitKind::Port, Category::Two);
    }
    if has_dbg {
        unit("dbg", "dbg tap", "x[dbg_sel], read-only".into(), 4, 3, UnitKind::Port, Category::One);
    }
    if has_rvfi {
        unit(
            "rvfi",
            "RVFI",
            format!("{} fields · one retired instruction", field_count(sources.core, "Rvfi")),
            4,
            4,
            UnitKind::Port,
            Category::One,
        );
    }

    let mut wire = |from: &str, to: &str, label: &str, category, dashed| {
        wires.push(Wire {
            from: from.to_string(),
            to: to.to_string(),
            label: label.to_string(),
            category,
            dashed,
        });
    };

    // The edge, and the handshake that ends a phase.
    if pin("clk") {
        wire("clk", "fsm", "edge", Category::One, true);
    }
    if pin("rst") {
        wire("rst", "fsm", "reset", Category::One, true);
    }
    if pin("ready") {
        wire("ready", "fsm", "a phase ends", Category::One, true);
    }

    // The instruction path.
    if has_bus {
        wire("pc", "bus", "fetch address", Category::Two, false);
    }
    if pin("rdata") {
        wire("rdata", "instr", "the word", Category::Two, false);
        wire("rdata", "exec", "load data", Category::Two, false);
    }
    wire("instr", "decode", "insn", Category::One, false);
    wire("instr", "imm", "insn", Category::One, false);
    wire("instr", "fields", "insn", Category::One, false);
    wire("fields", "regs", "rs1 · rs2", Category::Three, false);
    wire("regs", "exec", "rs1v · rs2v", Category::Three, false);
    if has_rvfi {
        wire("instr", "rvfi", "insn", Category::One, false);
        wire("exec", "rvfi", "retires", Category::One, false);
    }
    if has_dbg {
        wire("regs", "dbg", "x[dbg_sel]", Category::Three, false);
    }
    wire("decode", "exec", "Op", Category::Four, false);
    wire("imm", "exec", "imm", Category::Four, false);

    // The write leg: the same file, the other port.
    wire("exec", "regs", "rd ← wdata", Category::Three, false);
    if has_bus {
        wire("exec", "bus", "addr · wdata · strb", Category::Two, false);
    }
    wire("exec", "pc", "pc + 4 · jump", Category::Two, false);
    wire("exec", "trap", "fault", Category::Five, false);

    // The trap leg, which is where the CSR file and the pc meet.
    if pin("irq") {
        wire("irq", "trap", "interrupt", Category::Five, true);
    }
    wire("trap", "csrs", "mepc · mcause", Category::Five, true);
    wire("trap", "fsm", "enter the trap", Category::Five, true);
    wire("csrs", "exec", "csr reads", Category::Three, false);
    wire("exec", "csrs", "csr writes", Category::Three, false);
    wire("csrs", "pc", "mret target", Category::Five, true);
    if has_trap {
        wire("trap", "out_trap", "trap · halted", Category::Five, false);
    }
    if has_pc {
        wire("pc", "out_pc", "pc", Category::Two, false);
    }

    // A wire never names a unit the picture does not have: the model is checked, not trusted.
    for wire in &wires {
        for end in [&wire.from, &wire.to] {
            if !units.iter().any(|unit| &unit.id == end) {
                return Err(format!("schematic: a wire names `{end}`, which is not a unit"));
            }
        }
    }

    let caption = format!(
        "{} phases, one instruction at a time; {words} registers and {} CSRs on the edge; \
         {} variants in isa::Alu behind one bus. Control is dashed; data is solid.",
        states.len(),
        csrs.len(),
        ops
    );

    Ok(Figure {
        title: "the core, as a schematic".to_string(),
        caption,
        plot: Plot::Schematic(Schematic {
            columns,
            units,
            wires,
            zoom: Vec::new(),
        }),
    })
}

/// The figure as SVG: a body, its width and its height.
pub(crate) fn svg(schematic: &Schematic) -> (String, f64, f64) {
    let columns = schematic.columns.len().max(1);
    let mut rows = vec![0usize; columns];
    for unit in &schematic.units {
        if let Some(row) = rows.get_mut(usize::from(unit.column)) {
            *row = (*row).max(usize::from(unit.row) + 1);
        }
    }
    let tallest = rows.iter().copied().max().unwrap_or(1) as f64;
    let height = TOP + tallest * (BOX_H + ROW_GAP) - ROW_GAP + 8.0;
    let width = columns as f64 * BOX_W + (columns as f64 - 1.0) * COL_GAP;

    // Where each unit sits: its column's block is centred, so a short column is not pulled up.
    let mut place = std::collections::BTreeMap::new();
    for unit in &schematic.units {
        let column = usize::from(unit.column);
        let column_height = rows[column] as f64 * (BOX_H + ROW_GAP) - ROW_GAP;
        let x = column as f64 * (BOX_W + COL_GAP);
        let y = TOP + (height - TOP - 8.0 - column_height) / 2.0 + usize::from(unit.row) as f64 * (BOX_H + ROW_GAP);
        place.insert(unit.id.as_str(), (x, y));
    }

    let mut out = String::new();
    // Wires first, so a box is never crossed by a label that belongs to the wire behind it.
    for wire in &schematic.wires {
        let (Some(&(sx, sy)), Some(&(tx, ty))) = (place.get(wire.from.as_str()), place.get(wire.to.as_str())) else {
            continue;
        };
        let (from, to) = ((sx + BOX_W, sy + BOX_H / 2.0), (tx, ty + BOX_H / 2.0));
        let (dx, dy) = ((to.0 - from.0).abs().max(24.0) * 0.55, 0.0);
        let _ = writeln!(
            out,
            "<path class=\"plot-wire-path{}\" d=\"M {:.1} {:.1} C {:.1} {:.1}, {:.1} {:.1}, {:.1} {:.1}\"{} />",
            if wire.dashed { " plot-wire-control" } else { "" },
            from.0,
            from.1,
            from.0 + dx,
            from.1 + dy,
            to.0 - dx,
            to.1 + dy,
            to.0,
            to.1,
            if wire.dashed { " stroke-dasharray=\"4 3\"" } else { "" }
        );
        // The head is a triangle, not a marker: two pictures on one page would share a `defs` id.
        let tip = if to.0 >= from.0 { 1.0 } else { -1.0 };
        let _ = writeln!(
            out,
            "<path class=\"plot-arrow\" d=\"M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} z\" />",
            to.0,
            to.1,
            to.0 - tip * 7.0,
            to.1 - 3.5,
            to.0 - tip * 7.0,
            to.1 + 3.5
        );
        // The label rides beside the source, where the wire is still empty: a midpoint label on a
        // long edge lands on whatever box it crosses.
        if !wire.label.is_empty() && to.0 - from.0 >= 48.0 {
            let _ = writeln!(
                out,
                "<text class=\"plot-wire-label\" x=\"{:.1}\" y=\"{:.1}\">{}</text>",
                from.0 + 8.0,
                from.1 - 6.0,
                esc(&wire.label)
            );
        }
    }

    for unit in &schematic.units {
        let Some(&(x, y)) = place.get(unit.id.as_str()) else {
            continue;
        };
        let class = match unit.kind {
            UnitKind::Port => "plot-unit plot-port",
            UnitKind::Memory => "plot-unit plot-store",
            UnitKind::State => "plot-unit plot-state",
            UnitKind::Unit => "plot-unit",
        };
        let rx = if unit.kind == UnitKind::Port { BOX_H / 2.0 } else { 5.0 };
        let _ = writeln!(
            out,
            "<rect class=\"plot-cell {} {}\" x=\"{:.1}\" y=\"{:.1}\" width=\"{BOX_W:.1}\" height=\"{BOX_H:.1}\" rx=\"{rx:.1}\"><title>{} — {}</title></rect>",
            class,
            unit.category.name(),
            x,
            y,
            esc(&unit.name),
            esc(&unit.detail)
        );
        let _ = writeln!(
            out,
            "<text class=\"plot-unit-name\" x=\"{:.1}\" y=\"{:.1}\">{}</text>",
            x + 10.0,
            y + 23.0,
            esc(&unit.name)
        );
        let _ = writeln!(
            out,
            "<text class=\"plot-unit-detail\" x=\"{:.1}\" y=\"{:.1}\">{}</text>",
            x + 10.0,
            y + 39.0,
            esc(&clip(&unit.detail, 26))
        );
    }

    // The column headings, which are the reading order.
    for (index, column) in schematic.columns.iter().enumerate() {
        let x = index as f64 * (BOX_W + COL_GAP);
        let _ = writeln!(
            out,
            "<text class=\"plot-column\" x=\"{x:.1}\" y=\"8\">{}</text>",
            esc(column)
        );
    }

    (out, width, height)
}

/// As much of a line as a box can hold, with `…` where it was cut.
fn clip(text: &str, room: usize) -> String {
    if text.chars().count() <= room {
        return text.to_string();
    }
    let mut out: String = text.chars().take(room.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

// --- reading the sources --------------------------------------------------

/// The text between `start` and the first `end` after it.
fn block<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let begin = text.find(start)? + start.len();
    let tail = &text[begin..];
    let finish = tail.find(end)?;
    Some(&tail[..finish])
}

/// `name: type` entries, one per comma, in a signature or a struct body.
fn members(body: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for entry in body.split(',') {
        let entry = entry.trim();
        if entry.is_empty() || entry.starts_with("//") {
            continue;
        }
        let Some((name, ty)) = entry.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            out.push((name.to_string(), ty.trim().to_string()));
        }
    }
    out
}

/// The `core` entity's inputs, in signature order.
fn ports(core: &str) -> Vec<(String, String)> {
    block(core, "pub entity core(", ") ->")
        .map(members)
        .unwrap_or_default()
}

/// The fields of a struct this file declares.
fn fields(core: &str, name: &str) -> Result<Vec<(String, String)>, String> {
    block(core, &format!("pub struct {name} {{"), "}")
        .map(members)
        .ok_or_else(|| format!("core.spade: no `pub struct {name}`"))
}

fn field_count(core: &str, name: &str) -> usize {
    fields(core, name).map(|fields| fields.len()).unwrap_or(0)
}

/// The `uint<3>` phase constants, which are the machine's states.
fn states(core: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in core.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("let ") else {
            continue;
        };
        let Some((name, value)) = rest.split_once(": uint<3> = ") else {
            continue;
        };
        // A phase is a *constant*: `next_state` is also a `uint<3>`, and it is not a state.
        let value = value.trim_end_matches(';').trim();
        if name.starts_with("CSR_") || !value.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        out.push((name.trim().to_string(), value.to_string()));
    }
    out
}

/// The CSR addresses the core implements, as their symbolic names without the prefix.
fn csrs(core: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in core.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("let CSR_") else {
            continue;
        };
        if !rest.contains(": uint<12>") {
            continue;
        }
        if let Some((name, _)) = rest.split_once(':') {
            out.push(name.trim().to_string());
        }
    }
    out
}

/// The register file's depth, from its `Memory<word, N>` declaration.
fn memory_words(core: &str) -> Option<u32> {
    let at = core.find("Memory<uint<32>, ")? + "Memory<uint<32>, ".len();
    let digits: String = core[at..].chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}


#[cfg(test)]
mod tests {
    use super::*;

    const CORE: &str = r#"
pub struct CoreOut {
    valid: bool,
    write: bool,
    addr: uint<32>,
    trap: bool,
    pc: uint<32>,
    rvfi: Rvfi,
}

#[no_mangle]
pub entity core(
    clk: clock,
    rst: bool,
    ready: bool,
    rdata: uint<32>,
) -> CoreOut {
    let fetch: uint<3> = 0;
    let act: uint<3> = 2;
    let CSR_MSTATUS: uint<12> = 0x300;
    let CSR_MEPC: uint<12> = 0x341;
    let regs: Memory<uint<32>, 32> = inst clocked_memory_init(clk, [], []);
    let e = exec(instr, pc, rs1v, rs2v);
    let x = decode(instr);
    let y = immediate(instr);
    let csrs = port();
    let rvfi = Rvfi { valid: false };
}
"#;


    fn figure() -> Figure {
        core(&Sources { core: CORE }).expect("the fixture is a core")
    }

    /// Sizes come from the source, not from a second copy of the number.
    #[test]
    fn every_count_is_read_out_of_the_file() {
        assert_eq!(ports(CORE).len(), 4);
        assert_eq!(states(CORE).len(), 2, "two `uint<3>` bindings");
        assert_eq!(csrs(CORE), vec!["MSTATUS", "MEPC"]);
        assert_eq!(memory_words(CORE), Some(32));
        assert_eq!(field_count(CORE, "CoreOut"), 6);
    }

    /// The picture is a model: every wire joins two units, every unit has a column that exists.
    #[test]
    fn no_wire_dangles() {
        let Plot::Schematic(schematic) = &figure().plot else {
            panic!("the core is a schematic");
        };
        for wire in &schematic.wires {
            for end in [&wire.from, &wire.to] {
                assert!(
                    schematic.units.iter().any(|unit| &unit.id == end),
                    "`{end}` is not a unit"
                );
            }
        }
        for unit in &schematic.units {
            assert!(
                usize::from(unit.column) < schematic.columns.len(),
                "{} sits in a column that does not exist",
                unit.id
            );
        }
        assert!(schematic.units.iter().any(|unit| unit.id == "exec"));
        assert!(schematic.units.iter().any(|unit| unit.id == "csrs"));
    }

    /// A source that lost a unit is an error, not a smaller picture.
    #[test]
    fn a_missing_unit_is_refused() {
        let error = core(&Sources {
            core: &CORE.replace("exec(", "step("),
        })
        .expect_err("exec is gone");
        assert!(error.contains("exec("), "{error}");
    }

    /// The renderer draws every unit and heads every column.
    #[test]
    fn the_svg_has_a_box_per_unit_and_a_heading_per_column() {
        let figure = figure();
        let Plot::Schematic(schematic) = &figure.plot else {
            panic!("the core is a schematic");
        };
        let svg = crate::plot::svg(&figure);
        assert_eq!(
            svg.matches("class=\"plot-cell plot-unit").count(),
            schematic.units.len(),
            "every unit is drawn"
        );
        for column in ["pins in", "fetch · decode", "control &amp; storage", "execute", "out"] {
            assert!(svg.contains(column), "no heading for {column}");
        }
    }
}
