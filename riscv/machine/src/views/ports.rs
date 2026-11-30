//! The Verilog side of an `extern entity`, generated from the Spade declaration.
//!
//! A shim is a Verilog module whose ports must be spelled exactly as Spade will instantiate
//! them: `<name>_i` for an input, `<name>_o` for an `inv` output. Getting that wrong is a
//! fifteen-line elaboration error naming one port. So the port list is parsed out of the
//! Spade source and emitted as a macro the shim includes; the shim's body stays hand-written.

use std::fmt::Write as _;
use std::path::Path;

pub fn render() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Generated from the `extern entity` declarations in riscv/src by the `machine` crate."
    );
    let _ = writeln!(
        out,
        "// Do not edit. A shim writes `module name (`MACRO`);` and keeps its body."
    );

    for entity in extern_entities(root) {
        out.push('\n');
        let _ = writeln!(out, "`define {}_PORTS \\", entity.name.to_uppercase());
        let last = entity.ports.len().saturating_sub(1);
        for (i, port) in entity.ports.iter().enumerate() {
            let suffix = if port.output { "o" } else { "i" };
            let (direction, width) = match port.width {
                Some(bits) => (
                    if port.output { "output" } else { "input" },
                    format!(" [{}-1:0]", bits),
                ),
                None => (if port.output { "output" } else { "input" }, String::new()),
            };
            let comma = if i == last { "" } else { "," };
            let cont = if i == last { "" } else { " \\" };
            let _ = writeln!(
                out,
                "    {direction}{width} {}_{suffix}{comma}{cont}",
                port.name
            );
        }
    }
    out
}

struct Entity {
    name: String,
    ports: Vec<Port>,
}

struct Port {
    name: String,
    /// `inv` in Spade: an output the callee writes.
    output: bool,
    /// `uint<N>` is N wide; `bool` and `clock` have no width.
    width: Option<u32>,
}

/// Find every `extern entity` in the project's sources and read its port list.
fn extern_entities(root: &Path) -> Vec<Entity> {
    let mut found = Vec::new();
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    collect(&root.join("riscv/src"), &mut files);
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        found.extend(parse(&text));
    }
    found
}

fn collect(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "spade") {
            out.push(path);
        }
    }
}

fn parse(text: &str) -> Vec<Entity> {
    let mut entities = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some(rest) = line.trim().strip_prefix("pub extern entity ") else {
            continue;
        };
        let name = rest
            .split(['(', '<'])
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() {
            continue;
        }
        let mut ports = Vec::new();
        for port_line in lines.by_ref() {
            let trimmed = port_line.trim();
            if trimmed.starts_with(')') {
                break;
            }
            let trimmed = trimmed.trim_end_matches(',');
            let Some((name, ty)) = trimmed.split_once(':') else {
                continue;
            };
            let ty = ty.trim();
            ports.push(Port {
                name: name.trim().to_string(),
                output: ty.starts_with("inv "),
                width: ty
                    .strip_prefix("inv ")
                    .unwrap_or(ty)
                    .strip_prefix("uint<")
                    .and_then(|r| r.split('>').next().and_then(|n| n.trim().parse().ok())),
            });
        }
        entities.push(Entity { name, ports });
    }
    entities
}
