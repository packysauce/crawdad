//! The progress page: the plan, the map, the changelog, and how much there is of everything.
//!
//! Sections are widgets over the markup kernel ([`crate::html`]); the map and the address
//! strip are SVG this module emits itself and hands over as trusted fragments. Three sources:
//! `jj` for the plan and the log, the machine table for the map, the tree for the counts.
//! Because the log moves with every commit, this view is regenerated, never drift-checked.

use std::fmt::Write as _;

use machine::{bus_bits, Kind, Machine, Region, DEVICE_OUT};

use crate::facts::{Commit, Facts, Language};
use crate::html::{to_html, Element, Fragment, Node, SafeHtml, Widget};
use crate::views::hex32;
use crate::views::widgets::{Bar, Bit, Ladder, Plan, PlanRow, Section, Table, Tone};

const MARGIN: i32 = 16;
const MASTER_W: i32 = 104;
const SPINE_X: i32 = 176;
const CARD_X: i32 = 236;
const CARD_W: i32 = 228;
const CARD_H: i32 = 32;
const PITCH: i32 = 44;
const TOP: i32 = 26;

pub fn render<M: Machine>(facts: &Facts) -> String {
    let mut body: Vec<Node> = vec![
        Element::new("div")
            .class("hd")
            .child("where this is")
            .into_node(),
        Element::new("div")
            .class("note")
            .attr("style", "margin-bottom:14px")
            .child(
                "Generated: the plan and the log from jj log, the map from \
                 riscv/machine/src/spec.rs, the counts by walking the tree. Hover a block for \
                 its facts.",
            )
            .into_node(),
    ];

    body.push(plan(facts).into_node());
    body.push(raw(map::<M>()));
    body.push(raw(detail_panel()));
    body.push(raw(legend()));
    body.push(answers().into_node());
    body.push(raw(strip::<M>()));
    body.push(log(facts).into_node());
    body.push(about(&facts.sources).into_node());

    let mut out = String::from(STYLE);
    out.push_str(&to_html(Fragment(body).into_node()));
    out.push_str(SCRIPT_BLOCK);
    out
}

fn raw(html: String) -> Node {
    Node::Text(SafeHtml::from_raw(html))
}

/// The plan is the stack: changes with no description are slices still to come.
fn plan(facts: &Facts) -> Section {
    // The working copy itself carries no description; it is not a slice of the plan.
    let described = facts
        .stack
        .iter()
        .filter(|c| !c.title.starts_with("(no description)"));
    let done: Vec<&Commit> = described.clone().filter(|c| !c.empty).collect();
    let todo: Vec<&Commit> = described.filter(|c| c.empty).collect();
    let mut rows = Vec::new();
    for c in done {
        rows.push(PlanRow {
            tone: Tone::Done,
            name: c.title.clone(),
            note: c.change.clone(),
        });
    }
    for c in todo {
        rows.push(PlanRow {
            tone: Tone::Planned,
            name: c.title.clone(),
            note: format!("planned · {}", c.change),
        });
    }
    if rows.is_empty() {
        rows.push(PlanRow {
            tone: Tone::Muted,
            name: "no jj history found".into(),
            note: String::new(),
        });
    }
    Section {
        title: "the plan",
        note: "from jj log",
        body: vec![Plan(rows).into_node()],
    }
}

/// The bus interface, from the same field list the Spade view emits.
fn answers() -> Section {
    let bits = DEVICE_OUT
        .iter()
        .map(|f| Bit {
            name: f.name,
            bits: f.repr.bits(),
            note: f.repr.note(),
        })
        .collect();
    Section {
        title: "what a device answers",
        note: "DeviceOut, from the table",
        body: vec![Ladder {
            total: bus_bits(),
            bits,
        }
        .into_node()],
    }
}

fn log(facts: &Facts) -> Section {
    let max = facts
        .stack
        .iter()
        .map(|c| c.added + c.removed)
        .max()
        .unwrap_or(1)
        .max(1);
    let rows = facts
        .stack
        .iter()
        .filter(|c| !c.empty)
        .map(|c: &Commit| {
            let churn = c.added + c.removed;
            vec![
                Node::from(c.when.clone()),
                Node::from(c.change.clone()),
                Node::from(format!(
                    "{}\n{} files · +{} −{}",
                    c.title, c.files, c.added, c.removed
                )),
                Bar {
                    fraction: churn as f64 / max as f64,
                }
                .into_node(),
            ]
        })
        .collect();
    Section {
        title: "the log",
        note: "newest first, from jj log",
        body: vec![Table {
            head: vec!["when", "change", "what", "churn"],
            rows,
        }
        .into_node()],
    }
}

fn about(langs: &[Language]) -> Section {
    let rows = langs
        .iter()
        .filter(|l| l.files + l.lines > 0)
        .map(|l| {
            vec![
                Node::from(l.name.to_string()),
                Node::from(l.files.to_string()),
                Node::from(l.lines.to_string()),
                Node::from(l.note.to_string()),
            ]
        })
        .collect();
    Section {
        title: "how much there is",
        note: "by walking the tree",
        body: vec![Table {
            head: vec!["language", "files", "lines", "what"],
            rows,
        }
        .into_node()],
    }
}
fn map<M: Machine>() -> String {
    let mut out = String::new();
    let rows = M::REGIONS.len() as i32;
    let first = TOP + CARD_H / 2;
    let last = TOP + (rows - 1) * PITCH + CARD_H / 2;
    let master_y = TOP + (rows - 1) * PITCH / 2 + CARD_H / 2 - 26;
    let video_y = TOP + rows * PITCH;
    let height = video_y + CARD_H + 18;

    let _ = writeln!(
        out,
        "  <svg id=\"pg-map\" viewBox=\"0 0 720 {height}\" width=\"100%\" role=\"img\" \
         aria-label=\"schematic map of the machine\" \
         style=\"font-family: ui-monospace, SFMono-Regular, Menlo, monospace; max-width: 720px; display: block; margin: 10px 0 6px\">"
    );
    let _ = writeln!(out, "    <defs><pattern id=\"pg-dots\" width=\"10\" height=\"10\" patternUnits=\"userSpaceOnUse\"><circle cx=\"1\" cy=\"1\" r=\"1\" fill=\"#d3d6dd\"/></pattern></defs>");
    let _ = writeln!(out, "    <rect width=\"720\" height=\"{height}\" rx=\"4\" fill=\"#f4f5f7\" stroke=\"#d3d6dd\"/>");
    let _ = writeln!(
        out,
        "    <rect width=\"720\" height=\"{height}\" fill=\"url(#pg-dots)\" opacity=\".45\"/>"
    );

    block(
        &mut out,
        "cpu",
        "picorv32",
        "master",
        MARGIN,
        master_y,
        MASTER_W,
        52,
        "#5b616e",
        "hand-written shim · hdl/picorv32_core.v + src/cpu.spade",
        "the only master on the bus",
    );
    let _ = writeln!(
        out,
        "    <line x1=\"{}\" y1=\"{}\" x2=\"{SPINE_X}\" y2=\"{}\" stroke=\"#5b616e\"/>",
        MARGIN + MASTER_W,
        master_y + 26,
        master_y + 26
    );
    let _ = writeln!(out, "    <line x1=\"{SPINE_X}\" y1=\"{first}\" x2=\"{SPINE_X}\" y2=\"{last}\" stroke=\"#b4531f\" stroke-opacity=\".5\" stroke-width=\"1.5\"/>");
    let _ = writeln!(out, "    <text x=\"{SPINE_X}\" y=\"{}\" text-anchor=\"middle\" font-size=\"9\" fill=\"#5b616e\">bus</text>", TOP - 12);
    let _ = writeln!(
        out,
        "    <circle cx=\"{SPINE_X}\" cy=\"{}\" r=\"2.5\" fill=\"#b4531f\"/>",
        master_y + 26
    );

    for (i, r) in M::REGIONS.iter().enumerate() {
        let y = TOP + i as i32 * PITCH;
        let mid = y + CARD_H / 2;
        let live = r.device.is_some();
        let stroke = if live { "#b4531f" } else { "#9aa2b1" };
        let fact = facts_for(r);
        let _ = writeln!(out, "    <line x1=\"{SPINE_X}\" y1=\"{mid}\" x2=\"{CARD_X}\" y2=\"{mid}\" stroke=\"{stroke}\" stroke-opacity=\".6\"/>");
        let _ = writeln!(
            out,
            "    <circle cx=\"{SPINE_X}\" cy=\"{mid}\" r=\"2.5\" fill=\"{}\" stroke=\"{stroke}\"/>",
            if live { "#b4531f" } else { "#ffffff" }
        );
        block(
            &mut out,
            r.name,
            &human_size(r.size),
            kind_of(r),
            CARD_X,
            y,
            CARD_W,
            CARD_H,
            stroke,
            &fact.0,
            &fact.1,
        );
        let _ = writeln!(
            out,
            "    <text x=\"{}\" y=\"{}\" font-size=\"9\" fill=\"#5b616e\">{} .. {}</text>",
            CARD_X + CARD_W + 12,
            mid + 4,
            hex32(r.base),
            hex32(r.end())
        );
    }

    let _ = writeln!(out, "    <text x=\"{SPINE_X}\" y=\"{}\" text-anchor=\"end\" font-size=\"9\" fill=\"#5b616e\">off-bus</text>", video_y + CARD_H / 2 + 4);
    block(
        &mut out,
        "video",
        "scans out",
        "off-bus",
        CARD_X,
        video_y,
        CARD_W,
        CARD_H,
        "#5b616e",
        "hand-written · src/main.spade",
        "its own clock domain; the CPU only writes the framebuffer",
    );
    let _ = writeln!(out, "  </svg>");
    out
}
fn detail_panel() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "  <div id=\"pg-detail\" class=\"note\" style=\"min-height:3.4em;border-left:2px solid #b4531f;padding:6px 10px;background:#f4f5f7;border-radius:3px;margin-bottom:14px\">hover a block</div>");
    out
}

fn legend() -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "  <div class=\"note\" style=\"margin-bottom:14px\">\
         <span class=\"chip\">ram</span> memory \
         <span class=\"chip\">mmio</span> registers \
         <span class=\"chip dashed\">off-bus</span> not on the memory bus \
         <span class=\"chip dashed\">no device</span> decodes, nothing answers</div>"
    );
    out
}

/// Where the regions sit in 4 GiB, with nearby ones merged into one label.
/// Where the regions sit in 4 GiB, with nearby ones merged into one label.
fn strip<M: Machine>() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "  <div class=\"h2\">the address space</div>");
    let _ = writeln!(out, "  <svg viewBox=\"0 0 700 40\" width=\"100%\" role=\"img\" aria-label=\"regions in the address space\" \
        style=\"font-family: ui-monospace, SFMono-Regular, Menlo, monospace; max-width: 700px; display: block\">");
    let (x0, x1) = (20.0, 680.0);
    let span = x1 - x0;
    let at = |base: u32| x0 + span * (base as f64 / 4_294_967_296.0);
    let _ = writeln!(
        out,
        "    <line x1=\"{x0}\" y1=\"14\" x2=\"{x1}\" y2=\"14\" stroke=\"#d3d6dd\"/>"
    );
    for r in M::REGIONS {
        let x = at(r.base);
        let w = (span * (r.size as f64 / 4_294_967_296.0)).max(2.0);
        let _ = writeln!(out, "    <rect x=\"{x:.2}\" y=\"11\" width=\"{w:.2}\" height=\"6\" fill=\"#b4531f\" fill-opacity=\"{}\"/>",
            if r.device.is_some() { "0.85" } else { "0.3" });
    }
    let mut clusters: Vec<(f64, Vec<&str>)> = Vec::new();
    for r in M::REGIONS {
        let x = at(r.base);
        match clusters.last_mut() {
            Some((last, names)) if (x - *last).abs() < 96.0 => names.push(r.name),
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
        let _ = writeln!(out, "    <text x=\"{x:.2}\" y=\"34\" text-anchor=\"{anchor}\" font-size=\"9\" fill=\"#5b616e\">{}</text>", names.join(" / "));
    }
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
        --A: var(--accent, #b4531f); --B: var(--border, #d3d6dd); --C: var(--card, #f4f5f7); }
  #pg { font-size: 13px; line-height: 1.5; color: var(--F); }
  #pg .hd { font-weight: 600; font-size: 15px; margin-bottom: 2px; }
  #pg .note { color: var(--M); font-size: 12px; }
  #pg .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
  #pg .h2 { font-weight: 600; margin: 20px 0 6px; }
  #pg .steps { margin: 0 0 8px; }
  #pg .step { display: flex; gap: 10px; align-items: baseline; padding: 2px 0; }
  #pg .step .mark { color: var(--B); }
  #pg .step.done .mark { color: var(--A); }
  #pg .step .nm { font-family: ui-monospace, Menlo, monospace; }
  #pg .step.done .nm { font-weight: 600; }
  #pg .step.todo .nm { color: var(--M); }
  #pg .blk rect { transition: fill .12s, stroke-width .12s; }
  #pg .blk:hover rect { fill: #fdf1ea; stroke-width: 2; cursor: pointer; }
  #pg .chip { font-family: ui-monospace, Menlo, monospace; font-size: 10px; border: 1px solid var(--B);
              border-radius: 3px; padding: 0 4px; margin-left: 8px; }
  #pg .chip.dashed { border-style: dashed; }
  #pg table { border-collapse: collapse; width: 100%; }
  #pg th { text-align: left; font-weight: 600; font-size: 11px; text-transform: uppercase;
           letter-spacing: .04em; color: var(--M); border-bottom: 1px solid var(--B); padding: 4px 12px 4px 0; }
  #pg td { border-bottom: 1px solid var(--B); padding: 5px 12px 5px 0; vertical-align: top; }
</style>"#;

const SCRIPT_BLOCK: &str = r#"

<script>
(() => {
  const wire = () => {
    const d = document.getElementById('pg-detail');
    if (!d) return;
    document.querySelectorAll('#pg .blk').forEach((el) => {
      el.addEventListener('mouseenter', () => {
        const s = el.dataset;
        d.innerHTML = '<b>' + s.block + '</b> · ' + s.kind + '<br>' + s.what +
                      '<br><span class="mono">' + s.file + '</span>';
      });
    });
  };
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', wire);
  } else {
    wire();
  }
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

#[allow(clippy::too_many_arguments)]
fn block(
    out: &mut String,
    name: &str,
    sub: &str,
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
    let _ = writeln!(
        out,
        "    <g class=\"blk\" data-block=\"{name}\" data-kind=\"{kind}\" data-file=\"{}\" data-what=\"{}\">\
         <rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"3\" fill=\"#ffffff\" stroke=\"{stroke}\"{dash}/>\
         <text x=\"{}\" y=\"{}\" font-size=\"11\" font-weight=\"600\" fill=\"#16181d\">{name}</text>\
         <text x=\"{}\" y=\"{}\" text-anchor=\"end\" font-size=\"9\" fill=\"#5b616e\">{sub}</text>\
         </g>",
        esc(file),
        esc(what),
        x + 10,
        y + 20,
        x + w - 10,
        y + 20
    );
}
