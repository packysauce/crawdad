//! The system as a diagram: a model, and a renderer that writes Mermaid.
//!
//! The model is the part that knows what a layer, a node and an edge are. The renderer is the part
//! that knows Mermaid's syntax — the same split as `isa::alu` and the Spade it prints, and for the
//! same reason: a diagram that cannot name a file which does not exist is the rule
//! `docs/CPU.tmpl.md`'s includes already follow, and text renders on GitHub, in the docs page and
//! in the terminal without a rasteriser.
//!
//! Every number below is a fact the repository can be asked for: the artefacts are `views::all`,
//! the gate's size is `verify::STEPS`, the machine's own lines come from `REGIONS` and `CLOCKS`.

use std::fmt::Write as _;

use soc::{Layout, Shape};

use crate::views::View;

/// A box, and which band of the picture it belongs to.
pub struct Node {
    pub id: &'static str,
    pub band: &'static str,
    pub label: String,
}

/// An arrow, optionally saying what flows along it.
pub struct Edge {
    pub from: &'static str,
    pub to: &'static str,
    pub label: Option<String>,
}

pub struct Diagram {
    pub title: String,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// Bands, in reading order, with the colour role each is drawn in.
    pub bands: Vec<(&'static str, &'static str)>,
}

fn node(id: &'static str, band: &'static str, label: impl Into<String>) -> Node {
    Node {
        id,
        band,
        label: label.into(),
    }
}

fn link(from: &'static str, to: &'static str) -> Edge {
    Edge {
        from,
        to,
        label: None,
    }
}

fn labelled(from: &'static str, to: &'static str, label: impl Into<String>) -> Edge {
    Edge {
        from,
        to,
        label: Some(label.into()),
    }
}

/// The picture, for one machine, from the tables.
pub fn model<M: Layout>(views: &[View]) -> Diagram {
    let stable = views.iter().filter(|v| v.stable).count();
    Diagram {
        title: format!("{} — the ISA is Rust; the hardware is that Rust rendered", M::NAME),
        bands: vec![
            ("microcode", "the microcode — Rust"),
            ("readings", "two readings, one body"),
            ("written", "what the generator writes"),
            ("proof", "what proves it"),
            ("silicon", "the board"),
        ],
        nodes: vec![
            node(
                "intrinsics",
                "microcode",
                "word::Word — 12 intrinsics, 9 derived",
            ),
            node(
                "alu",
                "microcode",
                "alu · alu_imm · shift · Val::mul — 15 operators",
            ),
            node(
                "step",
                "microcode",
                "Cpu::step — drives its bus, counts the edges",
            ),
            node("val", "readings", "Val&lt;32&gt; · Val&lt;64&gt; — computes"),
            node("sym", "readings", "Sym — records a node per operator"),
            node("arena", "readings", "Arena → expr.rs"),
            node("spec", "written", "spec.rs — regions, clocks, shape"),
            node(
                "spade",
                "written",
                format!(
                    "{} generated files ({} stable)",
                    views.len(),
                    stable
                ),
            ),
            node("vectors", "proof", "iverilog vectors — the manual's answers"),
            node("differ", "proof", "graph ≡ Val, at both widths"),
            node("miter", "proof", "Yosys miter — every input"),
            node(
                "gate",
                "proof",
                format!("soc verify — {} steps", crate::verify::STEPS.len()),
            ),
            node("quartus", "silicon", "Quartus → .rbf"),
            node(
                "board",
                "silicon",
                format!(
                    "{} — Riscv&lt;{}&gt;, {} regions, {} clocks",
                    M::NAME,
                    <M::Shape as Shape>::WORD,
                    M::REGIONS.len(),
                    M::CLOCKS.len()
                ),
            ),
        ],
        edges: vec![
            link("intrinsics", "alu"),
            link("intrinsics", "step"),
            link("alu", "val"),
            link("alu", "sym"),
            link("sym", "arena"),
            link("arena", "spade"),
            labelled("spec", "spade", "renders"),
            link("spade", "vectors"),
            link("spade", "miter"),
            link("val", "differ"),
            link("sym", "differ"),
            link("vectors", "gate"),
            link("miter", "gate"),
            link("differ", "gate"),
            link("step", "gate"),
            link("spade", "quartus"),
            link("quartus", "board"),
        ],
    }
}

/// The model as Mermaid. This is the only place the syntax is spelled.
pub fn mermaid(model: &Diagram) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "%% {}", model.title);
    let _ = writeln!(out, "flowchart TD");
    for (band, title) in &model.bands {
        let _ = writeln!(out, "  subgraph {band}[\"{title}\"]");
        for n in model.nodes.iter().filter(|n| n.band == *band) {
            let _ = writeln!(out, "    {}(\"{}\")", n.id, n.label);
        }
        let _ = writeln!(out, "  end");
    }
    for e in &model.edges {
        match &e.label {
            Some(text) => {
                let _ = writeln!(out, "  {} -->|\"{text}\"| {}", e.from, e.to);
            }
            None => {
                let _ = writeln!(out, "  {} --> {}", e.from, e.to);
            }
        }
    }
    out
}
