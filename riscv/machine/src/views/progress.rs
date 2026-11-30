//! The progress page: the machine, the board it runs on, and a line of recent development.
//!
//! Each system is a [`Quadrant`] widget: a heading band, a blurb, and its body. The machine
//! shows the bus as a map, where the cells landed, and what clocks they run on; the board
//! shows every component it needs with how far that support has got. Another board is a new
//! quadrant and nothing else.
//!
//! The horizon is the jj log as a line: the last stops before `main`, then the empty changes
//! above the fork as track that is named but not laid. Sources: `jj` for the line, the machine
//! table for the map, the files on disk for everything else. Because the log moves with every
//! commit, this view is regenerated, never drift-checked.

use std::fmt::Write as _;

use machine::{bus_bits, Kind, Machine, Region, DEVICE_OUT};

use crate::facts::{Commit, Facts, Site};
use crate::html::{to_html, Element, Node, SafeHtml, Widget};
use crate::views::hex32;
use crate::views::widgets::{
    Bar, Bit, Fact, FactList, Grid, Ladder, Leg, Level, Levels, Metro, Quadrant, Section, Span,
    Split, Stop, StopTone, Table,
};

/// The drawings are sized for the panes that hold them, not the page.
const MAP_W: i32 = 440;
const PLACEMENT: &str = "docs/placement.csv";
const PLL: &str = "platform/pocket/src/fpga/core/mf_pllbase.v";
const CORE_TOP: &str = "platform/pocket/src/fpga/core/core_top.v";
const REF_W: f64 = 440.0;

const MARGIN: i32 = 8;
const MASTER_W: i32 = 66;
const SPINE_X: i32 = 92;
const CHIP_X: i32 = 112;
const CHIP_H: i32 = 34;
const PITCH: i32 = 40;
const TOP: i32 = 22;

/// How many stops before `main` the horizon shows.
const RECENT: usize = 2;

pub fn render<M: Machine>(facts: &Facts) -> String {
    let body = Element::new("div")
        .attr("id", "pg")
        .child(topbar())
        .child(
            Grid(vec![
                machine_quadrant::<M>(facts).into_node(),
                pocket_quadrant(facts).into_node(),
            ])
            .into_node(),
        )
        .child(horizon(facts).into_node())
        .child(reference::<M>().into_node())
        .into_node();

    let mut out = String::from(STYLE);
    out.push_str(&to_html(body));
    out.push_str(SCRIPT_BLOCK);
    out
}

/// The stuck header: who the page is about, and a jump to each section.
fn topbar() -> Node {
    let link = |href: &'static str, text: &'static str, kind: &'static str| -> Node {
        Element::new("a")
            .class(kind)
            .attr("href", href)
            .child(text)
            .into_node()
    };
    let nav = Element::new("nav")
        .child(link("#architectures", "Architectures", "m"))
        .child(link("#platforms", "Platforms", "p"))
        .child(link("#roadmap", "Roadmap", "r"));
    Element::new("header")
        .class("topbar")
        .child(Element::new("div").class("brand").child("Crawdad"))
        .child(nav)
        .child(
            Element::new("a")
                .class("ref")
                .attr("href", "#reference")
                .child("Reference"),
        )
        .into_node()
}

fn raw(html: String) -> Node {
    Node::Text(SafeHtml::from_raw(html))
}

/// Slices with this prefix, split into what is built and what is still ahead.
fn tally(facts: &Facts, prefix: &str) -> (usize, usize) {
    let mut built = 0;
    let mut ahead = 0;
    for c in &facts.stack {
        if c.title.starts_with(prefix) {
            if c.empty {
                ahead += 1;
            } else {
                built += 1;
            }
        }
    }
    (built, ahead)
}

/// The machine: the map is the widget, and everything else about the bus lives in Reference.
fn machine_quadrant<M: Machine>(facts: &Facts) -> Quadrant {
    let spade = facts.count("riscv/src", &["spade"]);
    let (built, ahead) = tally(facts, "soc:");

    Quadrant {
        id: "architectures",
        eyebrow: "Architectures",
        name: "RISC-V Machine",
        kind: "machine",
        tag: "riscv/",
        span: Span::Full,
        blurb: "A 32-bit RISC-V core sharing one bus with five devices. One table says where \
                each device lives, and the bus, the kernel and this page all read it.",
        body: vec![Split {
            left: vec![raw(map::<M>(MAP_W)), raw(detail_panel()), raw(legend())],
            right: vec![physical_map(facts), clock_tree(facts)],
        }
        .into_node()],
        meta: Some(format!(
            "{} {} · {} Spade files, {} lines · {built} slices done, {ahead} to go",
            M::IRQS.len(),
            if M::IRQS.len() == 1 {
                "interrupt"
            } else {
                "interrupts"
            },
            spade.files,
            spade.lines
        )),
    }
}

const CORE_JSON: &str = "platform/pocket/core.json";
const BITSTREAM: &str = "platform/pocket/output/bitstream.rbf_r";

/// What the board is, read from the manifest the Pocket itself reads.
struct Board {
    product: String,
    framework: String,
    shortname: String,
    version: String,
    dock: bool,
    analog: bool,
    sleep: bool,
}

impl Board {
    fn read(facts: &Facts) -> Board {
        let key = |name: &str, fallback: &str| {
            facts
                .json_str(CORE_JSON, name)
                .unwrap_or_else(|| fallback.to_string())
        };
        Board {
            product: key("target_product", "a handheld"),
            framework: key("version_required", "?"),
            shortname: key("shortname", "unnamed core"),
            version: key("version", "?"),
            dock: facts.json_bool(CORE_JSON, "supported").unwrap_or(false),
            analog: facts.json_bool(CORE_JSON, "analog_output").unwrap_or(false),
            sleep: facts
                .json_bool(CORE_JSON, "sleep_supported")
                .unwrap_or(false),
        }
    }

    fn dock_note(&self) -> &'static str {
        match (self.dock, self.analog) {
            (true, false) => "supported, no analog out yet",
            (true, true) => "supported, with analog out",
            _ => "not supported",
        }
    }
}

/// The board we target: the manifest it reads, the framework it loads, and the bitstream.
fn pocket_quadrant(facts: &Facts) -> Quadrant {
    let manifest = facts.has(CORE_JSON);
    let seam = facts.has("platform/pocket/src/fpga/core/core_top.v");
    let kib = facts.size(BITSTREAM) / 1024;
    let board = Board::read(facts);

    let dock = match (board.dock, board.analog) {
        (true, true) => 1.0,
        (true, false) => 0.5,
        _ => 0.0,
    };

    // One row per component the Pocket needs, with how far its support has got.
    let levels = vec![
        Level {
            name: "FPGA".into(),
            note: format!("Cyclone V 5CEBA4F23C8 in the {}", board.product),
            done: if manifest { 1.0 } else { 0.0 },
        },
        Level {
            name: "Analogue framework".into(),
            note: format!("APF {} · the seam it loads", board.framework),
            done: if seam { 1.0 } else { 0.0 },
        },
        Level {
            name: "Core manifest".into(),
            note: format!("{} {} · core.json", board.shortname, board.version),
            done: if manifest { 1.0 } else { 0.0 },
        },
        Level {
            name: "Bitstream".into(),
            note: if kib > 0 {
                format!("{kib} KiB · bitstream.rbf_r")
            } else {
                "not built yet".into()
            },
            done: if kib > 0 { 1.0 } else { 0.0 },
        },
        Level {
            name: "Dock".into(),
            note: board.dock_note().into(),
            done: dock,
        },
        Level {
            name: "Sleep".into(),
            note: if board.sleep {
                "supported".into()
            } else {
                "not supported yet".into()
            },
            done: if board.sleep { 1.0 } else { 0.0 },
        },
    ];

    Quadrant {
        id: "platforms",
        eyebrow: "Platforms",
        name: "Analogue Pocket",
        kind: "crawdad",
        span: Span::Full,
        tag: "platform/",
        blurb: "A handheld FPGA console with a high-resolution 3.5-inch screen and a cartridge \
                slot. This module is the seam: it dresses our design in Analogue's framework so \
                the RISC-V machine boots as a Pocket core.",
        body: vec![Levels(levels).into_node()],
        meta: Some(
            "The Pocket reads core.json off the card and boots the bitstream named inside it."
                .into(),
        ),
    }
}

/// What a site is doing, from the names Quartus gave its cells.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Apf,
    Spade,
    Audio,
    Pll,
    Ram,
}

impl Family {
    fn of(site: &Site) -> Family {
        if site.spade > 0 {
            Family::Spade
        } else if site.audio > 0 {
            Family::Audio
        } else if site.pll > 0 {
            Family::Pll
        } else if site.ram > 0 {
            Family::Ram
        } else {
            Family::Apf
        }
    }

    fn colour(self) -> &'static str {
        match self {
            Family::Apf => "#8f96a3",
            Family::Spade => "#b4531f",
            Family::Audio => "#2f7d57",
            Family::Pll => "#7a5ea8",
            Family::Ram => "#3f6aa8",
        }
    }

    fn label(self) -> Option<&'static str> {
        match self {
            Family::Apf => Some("APF platform"),
            Family::Spade => Some("Spade video"),
            Family::Audio => Some("Audio"),
            Family::Pll => Some("PLL"),
            Family::Ram => None,
        }
    }
}

/// Where the cells actually landed, with a box around each block that does a job.
fn physical_map(facts: &Facts) -> Node {
    let sites = facts.sites(PLACEMENT);
    if sites.is_empty() {
        return Element::new("div")
            .class("widget")
            .child(Element::new("div").class("wtitle").child("Physical map"))
            .child(
                Element::new("div")
                    .class("note")
                    .child("No placement export yet."),
            )
            .into_node();
    }

    let min_x = sites.iter().map(|s| s.x).min().unwrap_or(0);
    let max_x = sites.iter().map(|s| s.x).max().unwrap_or(0);
    let min_y = sites.iter().map(|s| s.y).min().unwrap_or(0);
    let max_y = sites.iter().map(|s| s.y).max().unwrap_or(0);
    let cols = (max_x - min_x + 1) as f64;
    let rows = (max_y - min_y + 1) as f64;
    // Rows are wider than they are tall, the way a floorplan is drawn.
    let (cw, ch) = (20.0, 12.0);
    let pad = 3.0;
    let top = 16.0;
    let width = cols * cw + pad * 2.0;
    let height = rows * ch + top + pad;
    let at = |x: u32, y: u32| ((x - min_x) as f64 * cw + pad, (y - min_y) as f64 * ch + top);
    let cells: u32 = sites.iter().map(|s| s.cells).sum();
    let spade: u32 = sites.iter().map(|s| s.spade).sum();

    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg viewBox=\"0 0 {width:.0} {height:.0}\" width=\"100%\" role=\"img\" \
         aria-label=\"placement of the core on the Cyclone V\" style=\"display:block\">"
    );
    let _ = writeln!(
        svg,
        "<rect width=\"{width:.0}\" height=\"{height:.0}\" rx=\"4\" fill=\"#f4f5f7\" stroke=\"#d3d6dd\"/>"
    );

    for site in &sites {
        let (x, y) = at(site.x, site.y);
        let family = Family::of(site);
        let opacity = if family == Family::Apf {
            (0.16 + 0.12 * site.cells as f64).min(0.72)
        } else {
            0.92
        };
        let _ = write!(
            svg,
            "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"2\" \
             fill=\"{}\" fill-opacity=\"{opacity:.2}\"><title>X{} Y{} — {} cells, {} from Spade</title></rect>",
            cw - pad,
            ch - pad,
            family.colour(),
            site.x,
            site.y,
            site.cells,
            site.spade
        );
    }

    // A box around each block, drawn in the order the smaller ones should sit on top.
    for family in [
        Family::Apf,
        Family::Ram,
        Family::Audio,
        Family::Spade,
        Family::Pll,
    ] {
        let mut box_of: Option<(u32, u32, u32, u32)> = None;
        for site in sites.iter().filter(|s| Family::of(s) == family) {
            let b = box_of.get_or_insert((site.x, site.y, site.x, site.y));
            b.0 = b.0.min(site.x);
            b.1 = b.1.min(site.y);
            b.2 = b.2.max(site.x);
            b.3 = b.3.max(site.y);
        }
        let Some((x0, y0, x1, y1)) = box_of else {
            continue;
        };
        let (left, top_y) = at(x0, y0);
        let (right, bottom) = at(x1, y1);
        let (bx, by) = (left - 2.0, top_y - 2.0);
        let (bw, bh) = (right + cw - left + 1.0, bottom + ch - top_y + 1.0);
        let colour = family.colour();
        let dash = if family == Family::Apf {
            " stroke-dasharray=\"4 3\""
        } else {
            ""
        };
        let _ = write!(
            svg,
            "<rect x=\"{bx:.1}\" y=\"{by:.1}\" width=\"{bw:.1}\" height=\"{bh:.1}\" rx=\"4\" \
             fill=\"none\" stroke=\"{colour}\" stroke-opacity=\".8\" stroke-width=\"1.5\"{dash}/>"
        );
        if let Some(label) = family.label() {
            let below = by < 12.0;
            let ly = if below { by + bh + 9.0 } else { by - 4.0 };
            let _ = write!(
                svg,
                "<text x=\"{:.1}\" y=\"{ly:.1}\" text-anchor=\"middle\" font-size=\"9\" \
                 fill=\"{colour}\" stroke=\"#ffffff\" stroke-width=\"2.5\" paint-order=\"stroke\" \
                 style=\"font-family: ui-monospace, Menlo, monospace\">{label}</text>",
                bx + bw / 2.0
            );
        }
    }
    svg.push_str("</svg>");

    let key = |colour: &'static str, name: &'static str| {
        Element::new("span")
            .class("pk")
            .child(
                Element::new("i")
                    .attr("style", SafeHtml::from_text(format!("background:{colour}"))),
            )
            .child(name)
    };

    Element::new("div")
        .class("widget")
        .child(Element::new("div").class("wtitle").child("Physical map"))
        .child(raw(svg))
        .child(
            Element::new("div")
                .class("plegend")
                .child(key("#8f96a3", "APF"))
                .child(key("#b4531f", "Spade"))
                .child(key("#2f7d57", "Audio"))
                .child(key("#7a5ea8", "PLL"))
                .child(key("#3f6aa8", "RAM")),
        )
        .child(Element::new("div").class("note").child(format!(
            "{} sites, {} cells. {spade} of them come from Spade.",
            sites.len(),
            cells
        )))
        .into_node()
}

/// The PLL and what hangs off it, straight from the wizard parameters and the wiring.
fn clock_tree(facts: &Facts) -> Node {
    let widget = Element::new("div")
        .class("widget")
        .child(Element::new("div").class("wtitle").child("Clocks"));
    let Some(clocks) = facts.clocks(PLL, CORE_TOP) else {
        return widget
            .child(
                Element::new("div")
                    .class("note")
                    .child("No PLL wiring found."),
            )
            .into_node();
    };

    let root = Element::new("div")
        .class("node pin")
        .child(Element::new("b").child(clocks.reference.clone()))
        .child(" ")
        .child(
            Element::new("span")
                .class("cv")
                .child(format!("{} MHz", clocks.reference_mhz)),
        )
        .child(Element::new("span").class("cd").child("APF main clock"));
    let pll = Element::new("div")
        .class("node pll")
        .child(Element::new("b").child("mf_pllbase"))
        .child(" ")
        .child(
            Element::new("span")
                .class("cv")
                .child(format!("×{} ÷{}", clocks.mult, clocks.div)),
        )
        .child(Element::new("span").class("cd").child("fractional-N PLL"));

    let mut leaves = Element::new("div").class("lvl2");
    for out in &clocks.outputs {
        let mut row = Element::new("div")
            .class("node out")
            .child(Element::new("b").child(out.net.clone()))
            .child(" ")
            .child(
                Element::new("span")
                    .class("cv")
                    .child(format!("{} MHz", out.mhz)),
            );
        if out.degrees > 0 {
            row = row.child(
                Element::new("span")
                    .class("cd")
                    .child(format!("{}° shift", out.degrees)),
            );
        }
        leaves = leaves.child(row);
    }

    let branch = Element::new("div").class("lvl1").child(pll).child(leaves);

    widget
        .child(Element::new("div").class("tree").child(root).child(branch))
        .into_node()
}

/// The log as a line: what is built, where `main` stands, and the stops still to come.
fn horizon(facts: &Facts) -> Section {
    let built = facts.built();
    let planned = facts.planned();

    let main = built.first().copied();
    let recent: Vec<&Commit> = built.iter().skip(1).take(RECENT).rev().copied().collect();
    let earlier = built.len().saturating_sub(1 + recent.len());

    // The bars are relative to the stops on screen, not to the biggest commit in history —
    // otherwise every recent change is a sliver next to the first import.
    let mut stops: Vec<Stop> = Vec::new();
    let max = recent
        .iter()
        .copied()
        .chain(main)
        .chain(planned.iter().copied())
        .map(|c| c.added + c.removed)
        .max()
        .unwrap_or(1)
        .max(1);
    stops.extend(recent.into_iter().map(|c| stop(c, max)));
    if let Some(c) = main {
        stops.push(Stop {
            tone: StopTone::Now,
            ..stop(c, max)
        });
    }

    let mut legs = vec![Leg {
        label: "Recent",
        note: if earlier > 0 {
            format!("Newest last; {earlier} older stops aren't shown.")
        } else {
            "Newest last.".into()
        },
        stops,
    }];
    if !planned.is_empty() {
        legs.push(Leg {
            label: "Upcoming",
            note: "Empty commits waiting for work.".into(),
            stops: planned
                .into_iter()
                .map(|c| Stop {
                    tone: StopTone::Planned,
                    ..stop(c, max)
                })
                .collect(),
        });
    }

    Section {
        id: "roadmap",
        kind: "roadmap",
        title: "Roadmap",
        note: "",
        body: vec![Metro(legs).into_node()],
    }
}

fn stop(c: &Commit, max: usize) -> Stop {
    let churn = c.added + c.removed;
    Stop {
        tone: StopTone::Built,
        tag: c.tag().map(str::to_string),
        name: c.title.clone(),
        note: if c.empty {
            format!("{} · {}", c.when, c.change)
        } else {
            format!(
                "{} · {} · {} files · +{} −{}",
                c.when, c.change, c.files, c.added, c.removed
            )
        },
        badge: if c.bookmarks.is_empty() {
            None
        } else {
            Some(c.bookmarks.clone())
        },
        bar: if churn == 0 {
            None
        } else {
            Some(Bar {
                fraction: churn as f64 / max as f64,
            })
        },
    }
}

/// The bus and the map in full: reference material, not progress.
fn reference<M: Machine>() -> Section {
    let bits = DEVICE_OUT
        .iter()
        .map(|f| Bit {
            name: f.name,
            bits: f.repr.bits(),
            note: f.repr.note(),
        })
        .collect();
    let fields = DEVICE_OUT
        .iter()
        .map(|f| Fact {
            label: f.name,
            value: format!(
                "{} {} · {}",
                f.repr.bits(),
                if f.repr.bits() == 1 { "bit" } else { "bits" },
                f.repr.note()
            ),
        })
        .collect();

    let bus = Element::new("div")
        .class("refcol")
        .child(
            Element::new("h3")
                .class("refname")
                .child("Device Bus Reply"),
        )
        .child(Element::new("div").class("note").child(
            "Every device hands the same five things back to the bus. Here they are \
                     packed into one word, highest bit first.",
        ))
        .child(
            Ladder {
                total: bus_bits(),
                bits,
                width: REF_W,
            }
            .into_node(),
        )
        .child(FactList(fields).into_node());
    let space = Element::new("div")
        .class("refcol")
        .child(
            Element::new("h3")
                .class("refname")
                .child("Generated Address Space"),
        )
        .child(raw(strip::<M>(REF_W)))
        .child(region_table::<M>());

    Section {
        id: "reference",
        kind: "reference",
        title: "Reference",
        note: "",
        body: vec![Element::new("div")
            .class("refgrid")
            .child(bus)
            .child(space)
            .into_node()],
    }
}

/// The same table as a list: region, base, size, kind.
fn region_table<M: Machine>() -> Node {
    let rows = M::REGIONS
        .iter()
        .map(|r| {
            vec![
                Node::from(r.name),
                Node::from(hex32(r.base)),
                Node::from(human_size(r.size)),
                Node::from(kind_of(r)),
            ]
        })
        .collect();
    Table {
        head: vec!["region", "base", "size", "kind"],
        rows,
    }
    .into_node()
}

fn map<M: Machine>(width: i32) -> String {
    let mut out = String::new();
    let rows = M::REGIONS.len() as i32;
    let card_w = width - CHIP_X - 10;
    let first = TOP + CHIP_H / 2;
    let last = TOP + (rows - 1) * PITCH + CHIP_H / 2;
    let master_y = TOP + (rows - 1) * PITCH / 2 + CHIP_H / 2 - 22;
    let video_y = TOP + rows * PITCH;
    let height = video_y + CHIP_H + 12;

    let _ = writeln!(
        out,
        "  <svg id=\"pg-map\" viewBox=\"0 0 {width} {height}\" width=\"100%\" role=\"img\" \
         aria-label=\"schematic map of the machine\" \
         style=\"font-family: ui-monospace, SFMono-Regular, Menlo, monospace; max-width: {width}px; display: block; margin: 8px 0 6px\">"
    );
    let _ = writeln!(out, "    <defs><pattern id=\"pg-dots\" width=\"10\" height=\"10\" patternUnits=\"userSpaceOnUse\"><circle cx=\"1\" cy=\"1\" r=\"1\" fill=\"#d3d6dd\"/></pattern></defs>");
    let _ = writeln!(out, "    <rect width=\"{width}\" height=\"{height}\" rx=\"4\" fill=\"#f4f5f7\" stroke=\"#d3d6dd\"/>");
    let _ = writeln!(
        out,
        "    <rect width=\"{width}\" height=\"{height}\" fill=\"url(#pg-dots)\" opacity=\".45\"/>"
    );

    chip(
        &mut out,
        "cpu",
        "picorv32",
        None,
        "master",
        MARGIN,
        master_y,
        MASTER_W,
        44,
        "#5b616e",
        "hand-written shim · hdl/picorv32_core.v + src/cpu.spade",
        "the only master on the bus",
    );
    let _ = writeln!(
        out,
        "    <line x1=\"{}\" y1=\"{}\" x2=\"{SPINE_X}\" y2=\"{}\" stroke=\"#5b616e\"/>",
        MARGIN + MASTER_W,
        master_y + 22,
        master_y + 22
    );
    let _ = writeln!(out, "    <line x1=\"{SPINE_X}\" y1=\"{first}\" x2=\"{SPINE_X}\" y2=\"{last}\" stroke=\"#b4531f\" stroke-opacity=\".5\" stroke-width=\"1.5\"/>");
    let _ = writeln!(out, "    <text x=\"{SPINE_X}\" y=\"{}\" text-anchor=\"middle\" font-size=\"9\" fill=\"#5b616e\">bus</text>", TOP - 10);
    let _ = writeln!(
        out,
        "    <circle cx=\"{SPINE_X}\" cy=\"{}\" r=\"2.5\" fill=\"#b4531f\"/>",
        master_y + 22
    );

    for (i, r) in M::REGIONS.iter().enumerate() {
        let y = TOP + i as i32 * PITCH;
        let mid = y + CHIP_H / 2;
        let live = r.device.is_some();
        let stroke = if live { "#b4531f" } else { "#9aa2b1" };
        let fact = facts_for(r);
        let _ = writeln!(out, "    <line x1=\"{SPINE_X}\" y1=\"{mid}\" x2=\"{CHIP_X}\" y2=\"{mid}\" stroke=\"{stroke}\" stroke-opacity=\".6\"/>");
        let _ = writeln!(
            out,
            "    <circle cx=\"{SPINE_X}\" cy=\"{mid}\" r=\"2.5\" fill=\"{}\" stroke=\"{stroke}\"/>",
            if live { "#b4531f" } else { "#ffffff" }
        );
        chip(
            &mut out,
            r.name,
            &human_size(r.size),
            Some(format!("{} .. {}", hex32(r.base), hex32(r.end()))),
            kind_of(r),
            CHIP_X,
            y,
            card_w,
            CHIP_H,
            stroke,
            &fact.0,
            &fact.1,
        );
    }

    let _ = writeln!(out, "    <text x=\"{SPINE_X}\" y=\"{}\" text-anchor=\"end\" font-size=\"8\" fill=\"#5b616e\">off-bus</text>", video_y + CHIP_H / 2 + 3);
    chip(
        &mut out,
        "video",
        "scans out",
        None,
        "off-bus",
        CHIP_X,
        video_y,
        card_w,
        CHIP_H,
        "#5b616e",
        "hand-written · src/main.spade",
        "its own clock domain; the CPU only writes the framebuffer",
    );
    let _ = writeln!(out, "  </svg>");
    out
}

fn detail_panel() -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "  <div id=\"pg-detail\" class=\"detail\">point at a box</div>"
    );
    out
}

fn legend() -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "  <div class=\"legend\">\
         <span class=\"chip\">ram</span> is memory and \
         <span class=\"chip\">mmio</span> is a window of registers. \
         A <span class=\"chip dashed\">dashed</span> box means nothing answers there yet, \
         or the part sits off the bus entirely.</div>"
    );
    out
}

/// Where the regions sit in 4 GiB, with nearby ones merged into one label.
fn strip<M: Machine>(width: f64) -> String {
    let mut out = String::new();
    let (x0, x1) = (8.0, width - 8.0);
    let _ = writeln!(out, "  <svg viewBox=\"0 0 {width} 54\" width=\"100%\" role=\"img\" aria-label=\"regions in the address space\" \
        style=\"font-family: ui-monospace, SFMono-Regular, Menlo, monospace; max-width: {width}px; display: block\">");
    let span = x1 - x0;
    let at = |base: u32| x0 + span * (base as f64 / 4_294_967_296.0);
    let _ = writeln!(
        out,
        "    <line x1=\"{x0}\" y1=\"14\" x2=\"{x1}\" y2=\"14\" stroke=\"#d3d6dd\"/>"
    );
    for r in M::REGIONS {
        let x = at(r.base);
        let w = (span * (r.size as f64 / 4_294_967_296.0)).max(2.0);
        let _ = writeln!(out, "    <rect x=\"{x:.2}\" y=\"11\" width=\"{w:.2}\" height=\"6\" fill=\"#b4531f\" fill-opacity=\"{}\" />",
            if r.device.is_some() { "0.85" } else { "0.3" });
    }
    let mut clusters: Vec<(f64, Vec<&str>)> = Vec::new();
    for r in M::REGIONS {
        let x = at(r.base);
        match clusters.last_mut() {
            Some((last, names)) if (x - *last).abs() < 60.0 => names.push(r.name),
            _ => clusters.push((x, vec![r.name])),
        }
    }
    for (x, names) in &clusters {
        let _ = writeln!(out, "    <line x1=\"{x:.2}\" y1=\"6\" x2=\"{x:.2}\" y2=\"22\" stroke=\"#b4531f\" stroke-opacity=\".55\"/>");
        let anchor = if *x > x1 - 90.0 {
            "end"
        } else if *x < x0 + 60.0 {
            "start"
        } else {
            "middle"
        };
        let _ = writeln!(out, "    <text x=\"{x:.2}\" y=\"34\" text-anchor=\"{anchor}\" font-size=\"8.5\" fill=\"#5b616e\">{}</text>", names.join(" / "));
    }
    let _ = writeln!(
        out,
        "    <text x=\"{x0}\" y=\"50\" font-size=\"8\" fill=\"#9aa2b1\">0x00000000</text>"
    );
    let _ = writeln!(out, "    <text x=\"{x1}\" y=\"50\" text-anchor=\"end\" font-size=\"8\" fill=\"#9aa2b1\">0xFFFFFFFF</text>");
    let _ = writeln!(out, "  </svg>");
    out
}

fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn human_size(size: u32) -> String {
    for (unit, div) in [("GiB", 1 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10)] {
        if size >= div && size.is_multiple_of(div) {
            return format!("{} {unit}", size / div);
        }
    }
    format!("{size} B")
}
const STYLE: &str = r#"<style>
  #pg { --F: var(--foreground, #16181d); --M: var(--muted-foreground, #5b616e);
        --A: var(--accent, #b4531f); --B: var(--border, #d3d6dd); --C: var(--card, #f4f5f7);
        --acc: var(--A); --tint: #f7e3d6; }
  #pg { font-size: 13px; line-height: 1.5; color: var(--F); max-width: 1000px; }
  #pg h2, #pg h3 { margin: 0; }
  #pg .note { color: var(--M); font-size: 12px; }
  #pg .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }

  /* the header, stuck to the top of the scroller */
  #pg .topbar { position: sticky; top: 0; z-index: 20; display: flex; align-items: center;
                justify-content: space-between; gap: 16px; margin: 0 -4px 12px; padding: 9px 8px;
                background: rgba(255, 255, 255, .94); backdrop-filter: blur(8px);
                -webkit-backdrop-filter: blur(8px); border-bottom: 1px solid var(--B); }
  #pg .brand { font-size: 14px; font-weight: 700; letter-spacing: -.01em;
               white-space: nowrap; }
  #pg .topbar nav { display: flex; gap: 3px; flex-wrap: wrap; justify-content: flex-end;
                    margin-left: auto; }
  #pg .topbar a { font-size: 12px; color: var(--M); text-decoration: none; white-space: nowrap;
                  padding: 5px 10px; border-radius: 999px; border: 1px solid transparent;
                  transition: color .12s, background .12s, border-color .12s; }
  #pg .topbar a:hover { color: var(--F); background: #fff; border-color: var(--B); }
  #pg .topbar nav a.m { --acc: #b4531f; }
  #pg .topbar nav a.p { --acc: #3f6aa8; }
  #pg .topbar nav a.r { --acc: #2f7d57; }
  #pg .topbar nav a.on, #pg .topbar nav a.on:hover { color: #fff; background: var(--acc);
                                                    border-color: var(--acc);
                                                    box-shadow: 0 1px 4px rgba(0, 0, 0, .12); }
  #pg .topbar .ref { flex: none; margin-left: 8px; padding-left: 14px; border-radius: 0;
                     border-left: 1px solid var(--B); }
  #pg .topbar .ref:hover { background: none; border-color: var(--B); border-left-color: var(--B); }
  @media (max-width: 640px) { #pg .topbar .ref { display: none; } }
  #pg section[id] { scroll-margin-top: 58px; }

  /* cards */
  #pg .grid { display: grid; grid-template-columns: repeat(6, minmax(0, 1fr));
              gap: 14px; margin: 0 0 14px; align-items: start; }
  #pg .quad, #pg .sect { border: 1px solid var(--B); border-radius: 7px; background: var(--C);
                         padding: 12px; min-width: 0; }
  #pg .quad { display: flex; flex-direction: column; gap: 9px; }
  #pg .quad.wide { grid-column: span 6; }
  @media (max-width: 780px) {
    #pg .grid { grid-template-columns: 1fr; }
    #pg .quad.wide { grid-column: span 1; }
    #pg .topbar { flex-wrap: wrap; }
  }
  #pg .quad.machine { --acc: #b4531f; --tint: #f7e3d6; }
  #pg .quad.pocket { --acc: #3f6aa8; --tint: #e2ebf7; }
  #pg .sect.roadmap { --acc: #2f7d57; --tint: #e0f0e8; }
  #pg .sect.reference { --acc: #5b616e; --tint: #eceef2; }

  /* the heading band, colour-coded per card */
  #pg .qhead, #pg .shead { margin: -12px -12px 0; padding: 12px 12px 11px;
                           background: linear-gradient(115deg, var(--tint), rgba(255, 255, 255, 0) 74%);
                           border-bottom: 1px solid var(--B); border-radius: 7px 7px 0 0; }
  #pg .qhead { display: flex; flex-direction: column; gap: 5px; }
  #pg .shead { display: flex; align-items: baseline; gap: 12px; }
  #pg .qeyebrow { font-size: 10px; font-weight: 600; text-transform: uppercase;
                   letter-spacing: .09em; color: var(--acc); }
  #pg .qtitle { display: flex; align-items: baseline; gap: 9px; min-width: 0; }
  #pg .qname, #pg .sname { font-size: 19px; font-weight: 600; letter-spacing: -.01em;
                           line-height: 1.25; }
  #pg .qtag { font-family: ui-monospace, Menlo, monospace; font-size: 10px; color: var(--M);
              border: 1px solid var(--B); border-radius: 3px; padding: 0 4px; white-space: nowrap; }
  #pg .qblurb { margin: 0; color: var(--M); font-size: 12.5px; line-height: 1.45;
                max-width: 74ch; }

  /* widgets stacked in the right pane */
  #pg .widget { display: flex; flex-direction: column; gap: 6px; }
  #pg .widget + .widget { margin-top: 16px; }
  #pg .wtitle { font-size: 12px; font-weight: 600; }
  #pg .tree { margin: 2px 0 0 2px; }
  #pg .node { position: relative; padding: 3px 0 3px 14px; }
  #pg .node::before { content: ""; position: absolute; left: 0; top: 14px; width: 10px;
                      height: 2px; background: var(--B); }
  #pg .tree > .node { padding-left: 2px; }
  #pg .tree > .node::before { display: none; }
  #pg .node b { font-family: ui-monospace, Menlo, monospace; font-size: 12px; }
  #pg .node .cv { font-family: ui-monospace, Menlo, monospace; font-size: 10.5px;
                  color: var(--M); margin-left: 8px; }
  #pg .node .cd { display: block; font-size: 10.5px; color: var(--M); }
  #pg .lvl1 { margin-left: 6px; border-left: 2px solid var(--B); padding-left: 8px; }
  #pg .lvl2 { margin-left: 6px; border-left: 2px solid var(--B); padding-left: 8px; }

  /* the map and its reading pane */
  #pg .qsplit { display: grid; grid-template-columns: minmax(0, 440px) minmax(0, 1fr);
                gap: 14px; align-items: start; }
  @media (max-width: 780px) { #pg .qsplit { grid-template-columns: 1fr; } }
  #pg .qdraw, #pg .qside { min-width: 0; }
  #pg .plegend { display: flex; flex-wrap: wrap; gap: 4px 12px; font-size: 10.5px;
                 color: var(--M); }
  #pg .plegend .pk { display: inline-flex; align-items: center; gap: 5px; }
  #pg .plegend .pk i { width: 9px; height: 9px; border-radius: 2px; display: inline-block; }

  /* the map and its reading pane */
  #pg .qsplit { display: grid; grid-template-columns: minmax(0, 560px) minmax(0, 1fr);
                gap: 14px; align-items: start; }
  @media (max-width: 780px) { #pg .qsplit { grid-template-columns: 1fr; } }
  #pg .qdraw, #pg .qside { min-width: 0; }

  #pg .qmeta { font-size: 10.5px; color: var(--M); }

  /* one row per component, with how far its support has got */
  #pg .levels { display: flex; flex-direction: column; }
  #pg .level { display: grid; grid-template-columns: minmax(0, 1fr) 160px 46px; gap: 16px;
               align-items: center; padding: 10px 0; border-bottom: 1px solid var(--B); }
  #pg .level:first-child { padding-top: 2px; }
  #pg .level:last-child { border-bottom: 0; padding-bottom: 2px; }
  #pg .lvtext { min-width: 0; }
  #pg .lvname { display: block; font-family: ui-monospace, Menlo, monospace; font-size: 13px;
                font-weight: 600; }
  #pg .lvnote { display: block; font-size: 11px; color: var(--M); overflow-wrap: anywhere; }
  #pg .lvbar { height: 8px; border-radius: 999px; background: var(--B); overflow: hidden; }
  #pg .lvbar i { display: block; height: 100%; border-radius: 999px; background: var(--acc); }
  #pg .lvpct { font-family: ui-monospace, Menlo, monospace; font-size: 11px; color: var(--M);
               text-align: right; }
  @media (max-width: 560px) {
    #pg .level { grid-template-columns: minmax(0, 1fr) 90px 40px; gap: 10px; }
  }

  /* reference: two columns of facts */
  #pg .refgrid { display: grid; grid-template-columns: 1fr 1fr; }
  #pg .refcol { min-width: 0; padding-right: 26px; }
  #pg .refcol + .refcol { border-left: 1px solid var(--B); padding-left: 26px; padding-right: 0; }
  #pg .refname { font-size: 13.5px; font-weight: 600; margin: 2px 0 4px; }
  #pg .refcol .note { margin-bottom: 6px; }
  @media (max-width: 780px) {
    #pg .refgrid { grid-template-columns: 1fr; }
    #pg .refcol { padding: 0; }
    #pg .refcol + .refcol { border-left: 0; margin-top: 18px; padding-top: 14px;
                             border-top: 1px solid var(--B); }
  }

  /* the roadmap, one column per line */
  #pg .metro { display: grid; grid-template-columns: 1fr 1fr; gap: 8px 28px; margin-top: 10px; }
  @media (max-width: 700px) { #pg .metro { grid-template-columns: 1fr; } }
  #pg .line { min-width: 0; }
  #pg .leg { display: flex; align-items: baseline; gap: 10px; margin: 2px 0 4px;
             padding-left: 24px; flex-wrap: wrap; }
  #pg .leg .nm { font-size: 15px; font-weight: 600; }
  #pg .leg .note { font-size: 11.5px; }
  #pg .stop { position: relative; padding: 7px 0 7px 24px; }
  #pg .stop::before { content: ""; position: absolute; left: 7px; top: 0; bottom: 0;
                      width: 2px; background: var(--B); }
  #pg .stop.built::before { background: var(--acc); opacity: .45; }
  #pg .stop.planned::before { width: 0; border-left: 2px dashed var(--B); background: none; }
  #pg .stop .dot { position: absolute; left: 1px; top: 50%; margin-top: -6px; width: 12px;
                   height: 12px; border-radius: 50%; background: var(--acc); }
  #pg .stop.planned .dot { background: var(--C); border: 1.5px dashed var(--M); }
  #pg .stop.now .dot { background: var(--C); border: 3px solid var(--acc); border-radius: 2px;
                       transform: rotate(45deg); }
  #pg .stop .head { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  #pg .stop .nm { font-family: ui-monospace, Menlo, monospace; font-size: 12px;
                  font-weight: 600; overflow-wrap: anywhere; }
  #pg .stop.planned .nm { font-weight: 400; color: var(--M); }
  #pg .stop .sub { display: block; font-size: 10.5px; color: var(--M); }

  #pg .chip { font-family: ui-monospace, Menlo, monospace; font-size: 10px; border: 1px solid var(--B);
              border-radius: 3px; padding: 0 4px; }
  #pg .chip.dashed { border-style: dashed; }
  #pg .chip.tag { font-size: 9px; text-transform: capitalize; letter-spacing: .04em;
                  border-color: currentColor; opacity: .9; }
  #pg .chip.t-docs { color: #3f6aa8; }
  #pg .chip.t-repo { color: #7a5ea8; }
  #pg .chip.t-soc { color: #b4531f; }
  #pg .chip.t-kernel { color: #2f7d57; }
  #pg .chip.t-bench { color: #a06a1f; }
  #pg .legend { color: var(--M); font-size: 11px; margin: 4px 0 2px; }
  #pg .legend .chip { margin-right: 3px; }
  #pg .detail { font-size: 11.5px; color: var(--M); min-height: 2.8em;
                border-left: 2px solid var(--acc); padding: 5px 9px; background: #fff;
                border-radius: 0 3px 3px 0; }
  #pg .detail b { color: var(--F); }
  #pg .blk rect { transition: fill .12s, stroke-width .12s; }
  #pg .blk:hover rect { fill: var(--tint); stroke-width: 2; cursor: pointer; }
  #pg table { border-collapse: collapse; width: 100%; }
  #pg th { text-align: left; font-weight: 600; font-size: 10px; text-transform: uppercase;
           letter-spacing: .04em; color: var(--M); border-bottom: 1px solid var(--B);
           padding: 4px 10px 4px 0; }
  #pg td { border-bottom: 1px solid var(--B); padding: 4px 10px 4px 0; vertical-align: top;
           font-size: 11.5px; }
  #pg td:first-child { font-family: ui-monospace, Menlo, monospace; }
</style>"#;

const SCRIPT_BLOCK: &str = r#"

<script>
(() => {
  const pg = document.getElementById('pg');
  if (!pg) return;

  const detail = document.getElementById('pg-detail');
  if (detail) {
    pg.querySelectorAll('.blk').forEach((el) => {
      el.addEventListener('mouseenter', () => {
        const s = el.dataset;
        detail.innerHTML = '<b>' + s.block + '</b> · ' + s.kind + '<br>' + s.what +
                           '<br><span class="mono">' + s.file + '</span>';
      });
    });
  }

  const nav = Array.from(pg.querySelectorAll('.topbar nav a'));
  const links = Array.from(pg.querySelectorAll('.topbar a'));
  const target = (a) => document.getElementById(a.getAttribute('href').slice(1));

  links.forEach((a) => {
    a.addEventListener('click', (e) => {
      const section = target(a);
      if (!section) return;
      e.preventDefault();
      section.scrollIntoView({ behavior: 'smooth', block: 'start' });
      history.replaceState(null, '', a.getAttribute('href'));
      if (nav.includes(a)) nav.forEach((l) => l.classList.toggle('on', l === a));
    });
  });

  // Spy on the heading bands: a section goes active when its band crosses the bar.
  const sections = nav.map(target).filter(Boolean);
  const bar = pg.querySelector('.topbar');
  let queued = false;
  const mark = () => {
    queued = false;
    const line = (bar ? bar.offsetHeight : 0) + 24;
    let current = sections[0] || null;
    sections.forEach((section) => {
      if (section.getBoundingClientRect().top <= line) current = section;
    });
    if (!current) return;
    const href = '#' + current.id;
    nav.forEach((l) => l.classList.toggle('on', l.getAttribute('href') === href));
  };
  const onScroll = () => {
    if (queued) return;
    queued = true;
    requestAnimationFrame(mark);
  };
  window.addEventListener('scroll', onScroll, { passive: true });
  // Capture catches scrolls from any inner container, not only the window.
  document.addEventListener('scroll', onScroll, { passive: true, capture: true });
  window.addEventListener('resize', onScroll);
  mark();
})();
</script>"#;

fn kind_of(r: &Region) -> &'static str {
    if r.device.is_none() {
        "no device"
    } else {
        match r.kind {
            Kind::Ram => "ram",
            Kind::Mmio => "mmio",
        }
    }
}

/// What the hover panel says about a chip: its purpose, its file, and its typed fields.
fn facts_for(r: &Region) -> (String, String) {
    let mut file = match r.device {
        Some(d) => format!("src/machine/{}.spade · bus calls {d}", r.name),
        None => "declared, no device yet".to_string(),
    };
    let mut what = r.doc.to_string();
    if !r.registers.is_empty() {
        let fields: Vec<String> = r
            .registers
            .iter()
            .map(|g| {
                format!(
                    "{}@{:#x} {}b {}",
                    g.name,
                    g.offset,
                    g.width,
                    g.access.as_str()
                )
            })
            .collect();
        what.push_str(&format!(" · registers: {}", fields.join(", ")));
    }
    if r.device.is_some() {
        let lines = std::fs::read_to_string(format!("riscv/src/machine/{}.spade", r.name))
            .map(|t| t.lines().count())
            .unwrap_or(0);
        file.push_str(&format!(" · {lines} lines"));
    }
    (file, what)
}

/// One box on the map: a name, a size or role, and its address range when it has one.
#[allow(clippy::too_many_arguments)]
fn chip(
    out: &mut String,
    name: &str,
    sub: &str,
    addr: Option<String>,
    kind: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    stroke: &str,
    file: &str,
    what: &str,
) {
    let dashed = matches!(kind, "no device" | "off-bus");
    let dash = if dashed {
        " stroke-dasharray=\"4 3\""
    } else {
        ""
    };
    // A box with an address gets two lines; one without centres its name. A narrow box puts
    // its role underneath, because "cpu" and "picorv32" do not share a row.
    let name_y = if addr.is_some() {
        y + 15
    } else if w < 100 {
        y + 18
    } else {
        y + h / 2 + 4
    };
    let sub_svg = if w < 100 {
        format!(
            "<text x=\"{}\" y=\"{}\" font-size=\"8\" fill=\"#5b616e\">{}</text>",
            x + 7,
            y + 32,
            esc(sub)
        )
    } else {
        format!(
            "<text x=\"{}\" y=\"{}\" text-anchor=\"end\" font-size=\"8.5\" fill=\"#5b616e\">{}</text>",
            x + w - 7,
            name_y,
            esc(sub)
        )
    };
    let addr = addr
        .map(|a| {
            format!(
                "<text x=\"{}\" y=\"{}\" font-size=\"8\" fill=\"#5b616e\">{}</text>",
                x + 7,
                y + 27,
                esc(&a)
            )
        })
        .unwrap_or_default();
    let _ = writeln!(
        out,
        "    <g class=\"blk\" data-block=\"{name}\" data-kind=\"{kind}\" data-file=\"{}\" data-what=\"{}\">\
         <rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"3\" fill=\"#ffffff\" stroke=\"{stroke}\"{dash}/>\
         <text x=\"{}\" y=\"{}\" font-size=\"10.5\" font-weight=\"600\" fill=\"#16181d\">{name}</text>\
         {sub_svg}\
         {addr}</g>",
        esc(file),
        esc(what),
        x + 7,
        name_y,
    );
}
