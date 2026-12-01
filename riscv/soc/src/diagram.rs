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

/// A machine's clock tree, as Mermaid: where each edge comes from, what runs on it, and the
/// divisors a reader would otherwise have to infer.
///
/// The tree is the table's own `Source`, so a clock with no declared parent shows up as one — and
/// two domains claiming the same pin at different rates shows up as exactly that, which is how a
/// gap in the model gets noticed rather than shipped.
pub fn clocks<M: Layout>() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "%% {}", M::NAME);
    let _ = writeln!(out, "flowchart LR");
    let _ = writeln!(out, "  subgraph edges[\"edge\"]");
    let mut seen: Vec<String> = Vec::new();
    for clock in M::CLOCKS {
        let (id, label) = match clock.source {
            soc::Source::Pin { name, .. } => (format!("pin_{}", slug(name)), name.to_string()),
            soc::Source::Pll { from, .. } => {
                let parent = M::CLOCKS[from].name;
                (format!("pll_{}", slug(parent)), format!("{parent} × PLL"))
            }
        };
        if !seen.contains(&id) {
            let _ = writeln!(out, "    {id}([\"{label}\"])");
            seen.push(id);
        }
    }
    let _ = writeln!(out, "  end");
    let _ = writeln!(out, "  subgraph domains[\"domain · rate · what runs on it\"]");
    for clock in M::CLOCKS {
        // The load lives in the label rather than in its own column: a tree is about where the
        // edge comes from, and six device boxes made it unreadable.
        let mut load: Vec<&str> = M::REGIONS
            .iter()
            .filter(|r| r.clock.unwrap_or(M::CLOCKS[0].name) == clock.name)
            .map(|r| r.name)
            .collect();
        load.sort_unstable();
        let mut label = format!("{} · {} MHz", clock.name, mhz(clock.hz(M::CLOCKS)));
        if !load.is_empty() {
            label.push_str(&format!("<br/>{}", load.join(" · ")));
        }
        let _ = writeln!(out, "    clk_{}[\"{label}\"]", slug(clock.name));
    }
    let _ = writeln!(out, "  end");
    for clock in M::CLOCKS {
        let (from, how) = match clock.source {
            soc::Source::Pin { name, .. } => (format!("pin_{}", slug(name)), "direct".to_string()),
            soc::Source::Pll { from, mult, div } => (
                format!("pll_{}", slug(M::CLOCKS[from].name)),
                format!("×{mult} ÷{div}"),
            ),
        };
        let _ = writeln!(out, "  {from} -->|\"{how}\"| clk_{}", slug(clock.name));
    }
    out
}

/// MHz with three decimals: `74_250_000` is 74.250, not 74.
fn mhz(hz: u32) -> String {
    format!("{}.{:03}", hz / 1_000_000, (hz / 1_000) % 1_000)
}

/// A Mermaid identifier for a name that may contain anything: the table's names are kebab and
/// snake today, and this keeps working when one is not.
fn slug(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}
