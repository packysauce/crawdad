//! Spade bodies, from a word graph.
//!
//! `isa::alu` is written once over [`isa::word::Word`]; the simulator runs it on `Val` and this
//! turns the same function, built on `Sym`, into Spade. The graph is already a sequence of named
//! operations — graph order is operands-before-uses — so the printer is a walk, not a solver.
//!
//! Every operation becomes a `let` and every operand is a name. That is what keeps precedence out
//! of this file: `emit.rs` refuses to model expressions, and the cheapest way to honour that is to
//! give the compiler nothing to parse but `let` and identifiers.

use std::fmt::Write as _;

use isa::word::{Arena, Bin, Id, Node};

/// A literal, at whatever width the word is. Uppercase and padded to eight digits, which is the
/// shape the generated files already use; a wide word simply prints more.
fn literal(v: u64) -> String {
    format!("0x{v:08X}")
}

/// One arm's body: `{`, one `let` per operation, and the name the arm answers with.
///
/// The names are local to the arm — `n0`, `n1`, … — so every operator's body reads from zero and
/// the generated file does not carry an arena index a reader cannot see.
pub fn body(arena: &Arena, root: Id, word: &str) -> String {
    let mut lines = Vec::new();
    let mut names = Vec::new();
    let last = emit(arena, root, word, &mut names, &mut lines);

    let mut out = String::from("{\n");
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
    let _ = writeln!(out, "{last}");
    out.push('}');
    out
}

/// The text that stands for `id`: a name for anything already emitted, an identifier for a
/// variable, a literal for a literal, and otherwise a fresh `let`.
fn emit(
    arena: &Arena,
    id: Id,
    word: &str,
    names: &mut Vec<Option<usize>>,
    lines: &mut Vec<String>,
) -> String {
    let at = id.index();
    if names.len() <= at {
        names.resize(at + 1, None);
    }

    let node = arena.node(id);
    match node {
        // Inputs and constants are their own names; nothing is gained by binding them.
        Node::Var(name) => return name.to_string(),
        Node::Lit(v) => return literal(v),
        _ => {}
    }
    if let Some(n) = names[at] {
        return format!("n{n}");
    }

    // Operands first, so their `let`s land above this one.
    let op = |x: Id, names: &mut Vec<Option<usize>>, lines: &mut Vec<String>| {
        emit(arena, x, word, names, lines)
    };
    let text = match node {
        Node::Bin(k, x, y) => {
            let (x, y) = (op(x, names, lines), op(y, names, lines));
            match k {
                Bin::Add => format!("{x} +. {y}"),
                Bin::Sub => format!("{x} -. {y}"),
                Bin::Xor => format!("{x} ^ {y}"),
                Bin::Or => format!("{x} | {y}"),
                Bin::And => format!("{x} & {y}"),
                // A Spade shift widens, so the truncation belongs to the shift itself and not to
                // the expression that consumes it.
                Bin::Shl => format!("trunc({x} << {y})"),
                Bin::Shr => format!("trunc({x} >> {y})"),
            }
        }
        Node::Not(x) => format!("~{}", op(x, names, lines)),
        Node::Ltu(x, y) => {
            let (x, y) = (op(x, names, lines), op(y, names, lines));
            format!("if {x} < {y} {{ 1 }} else {{ 0 }}")
        }
        Node::Mux(c, x, y) => {
            let (c, x, y) = (op(c, names, lines), op(x, names, lines), op(y, names, lines));
            format!("if {c} == 1 {{ {x} }} else {{ {y} }}")
        }
        Node::Var(_) | Node::Lit(_) => unreachable!("handled above"),
    };

    let n = lines.len();
    lines.push(format!("let n{n}: {word} = {text};"));
    names[at] = Some(n);
    format!("n{n}")
}
