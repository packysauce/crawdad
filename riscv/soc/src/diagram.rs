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

use soc::{Board, Shape};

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
pub fn model<M: Board>(views: &[View]) -> Diagram {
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
            node("machine", "written", "machine.rs — regions, clocks, shape"),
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
pub fn clocks<M: Board>() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "%% {}", M::NAME);
    let _ = writeln!(out, "flowchart LR");

    // Only pins are roots. A derived clock hangs off its *parent clock*, which is what makes the
    // picture a tree rather than a set of sources with things beside them.
    let mut seen: Vec<String> = Vec::new();
    let mut roots = String::new();
    for clock in M::CLOCKS {
        if let soc::Source::Pin { pin, hz, .. } = clock.source {
            let id = format!("pin_{}", slug(pin));
            if !seen.contains(&id) {
                let _ = writeln!(roots, "    {id}([\"{pin} · {} MHz\"])", mhz(hz));
                seen.push(id);
            }
        }
    }
    let _ = writeln!(out, "  subgraph edges[\"pins\"]");
    out.push_str(&roots);
    let _ = writeln!(out, "  end");

    let _ = writeln!(out, "  subgraph domains[\"domain · rate · what runs on it\"]");
    for clock in M::CLOCKS {
        let mut load: Vec<String> = M::REGIONS
            .iter()
            .filter(|r| {
                r.clock.map(|c| c.name).unwrap_or(M::CLOCKS[0].name) == clock.name
            })
            .map(|r| r.name())
            .collect();
        load.sort_unstable();
        let mut label = format!("{} · {} MHz", clock.name, mhz(clock.hz()));
        if !load.is_empty() {
            label.push_str(&format!("<br/>{}", load.join(" · ")));
        }
        let _ = writeln!(out, "    clk_{}[\"{label}\"]", slug(clock.name));
    }
    let _ = writeln!(out, "  end");

    for clock in M::CLOCKS {
        let (parent, how) = match clock.source {
            soc::Source::Pin { pin, .. } => (format!("pin_{}", slug(pin)), "direct".to_string()),
            soc::Source::Pll { from, mult, div } => (
                format!("clk_{}", slug(from.name)),
                format!("×{mult} ÷{div}"),
            ),
            soc::Source::PllOutput {
                instance, output, ..
            } => (format!("pll_{}", slug(instance)), output.to_string()),
        };
        let _ = writeln!(out, "  {parent} -->|\"{how}\"| clk_{}", slug(clock.name));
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

#[cfg(test)]
mod tests {
    use super::*;
    use soc::{clock, pin, Board, Clock, Irq, Machine, Region, Source};

    /// A machine whose clocks are chained, which no shipping table is yet: this is the shape the
    /// renderer has to draw the day one arrives.
    struct Chain;

    const CORE: Clock<'static> = clock("core", pin("clk", 74_250_000));
    const HALF: Clock<'static> = clock(
        "half",
        Source::Pll {
            from: &CORE,
            mult: 1,
            div: 2,
        },
    );
    const THIRD: Clock<'static> = clock(
        "third",
        Source::Pll {
            from: &HALF,
            mult: 2,
            div: 3,
        },
    );

    impl Machine for Chain {
        type Shape = soc::Riscv<32>;

        // A fixture for the clock tree: a shape, and nothing to say about an ISA.
        const ISA: Option<soc::Isa> = None;
        const TARGET: Option<&'static str> = None;
    }

    impl Board for Chain {
        const NAME: &'static str = "chain";
        const DOC: &'static str = "";
        const TABLE: soc::cap::Table = soc::cap::Table::new();
        const REGIONS: &'static [Region] = Self::TABLE.regions();
        const IRQS: &'static [Irq] = &[];
        const CLOCKS: &'static [&'static Clock<'static>] = &[&CORE, &HALF, &THIRD];
        // Synthetic: a clock picture, no hardware. It borrows the Pocket's parts.
        type Console = ::hal::ByteConsole<'static>;
        type Timer = ::hal::TimerPort<'static>;
        type Input = ::hal::NoInput;
    }

    /// A derived clock hangs off its parent *clock*. It used to hang off a second `pll_` node
    /// with no parent of its own, so the first PLL anyone added would have broken the picture.
    #[test]
    fn a_derived_clock_hangs_off_its_parent() {
        let m = clocks::<Chain>();
        assert!(m.contains("pin_clk -->|\"direct\"| clk_core"), "{m}");
        assert!(m.contains("clk_core -->|\"×1 ÷2\"| clk_half"), "{m}");
        assert!(m.contains("clk_half -->|\"×2 ÷3\"| clk_third"), "{m}");
        assert!(!m.contains("pll_"), "no floating PLL nodes: {m}");
    }

    /// And a chain of ratios is a chain of rates.
    #[test]
    fn a_chain_of_ratios_is_a_chain_of_rates() {
        assert_eq!(Chain::CLOCKS[1].hz(), 37_125_000);
        assert_eq!(Chain::CLOCKS[2].hz(), 24_750_000);
    }
}
