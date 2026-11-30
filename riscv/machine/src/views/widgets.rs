//! The widget set over the markup kernel: what a section *says*, as typed values.
//!
//! A widget owns its structure and its classes; a view never formats a tag or escapes text.
//! Adding a fact to a chip means adding a field to a widget, not another `writeln!`.

use crate::html::{Element, Fragment, Node, SafeHtml, Widget};

/// How loudly something speaks. Views pick a tone; the renderer owns the class.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Done,
    Planned,
    Muted,
}

impl Tone {
    fn class(self) -> &'static str {
        match self {
            Tone::Done => "done",
            Tone::Planned => "planned",
            Tone::Muted => "muted",
        }
    }
}

pub struct Section {
    pub title: &'static str,
    pub note: &'static str,
    pub body: Vec<Node>,
}

impl Widget for Section {
    fn into_node(self) -> Node {
        let head = Element::new("div").class("h2").child(self.title).child(
            Element::new("span")
                .class("note")
                .child(format!(" · {}", self.note)),
        );
        Element::new("section")
            .attr("data-section", SafeHtml::from_text(self.title))
            .child(head)
            .children(self.body)
            .into_node()
    }
}

/// One line of the plan: a state, a name, and a note.
pub struct PlanRow {
    pub tone: Tone,
    pub name: String,
    pub note: String,
}

impl Widget for PlanRow {
    fn into_node(self) -> Node {
        let mark = match self.tone {
            Tone::Done => "\u{25cf}",
            _ => "\u{25cb}",
        };
        Element::new("div")
            .class("step")
            .class(self.tone.class())
            .child(Element::new("span").class("mark").child(mark))
            .child(Element::new("span").class("nm").child(self.name))
            .child(Element::new("span").class("note").child(self.note))
            .into_node()
    }
}

pub struct Plan(pub Vec<PlanRow>);

impl Widget for Plan {
    fn into_node(self) -> Node {
        let rows: Vec<Node> = self.0.into_iter().map(Node::from).collect();
        Fragment(vec![Element::new("div")
            .class("steps")
            .children(rows)
            .into_node()])
        .into_node()
    }
}

/// A table with a header row. Cells are already-escaped text or numbers.
pub struct Table {
    pub head: Vec<&'static str>,
    pub rows: Vec<Vec<Node>>,
}

impl Widget for Table {
    fn into_node(self) -> Node {
        let head: Vec<Node> = self
            .head
            .iter()
            .map(|h| Node::from(Element::new("th").child(*h)))
            .collect();
        let rows: Vec<Node> = self
            .rows
            .into_iter()
            .map(|cells| {
                let cells: Vec<Node> = cells
                    .into_iter()
                    .map(|c| Node::from(Element::new("td").child(c)))
                    .collect();
                Node::from(Element::new("tr").children(cells))
            })
            .collect();
        Element::new("table")
            .child(Element::new("tr").children(head))
            .children(rows)
            .into_node()
    }
}

/// A proportional bar, in an SVG small enough to write inline.
pub struct Bar {
    pub fraction: f64,
}

impl Widget for Bar {
    fn into_node(self) -> Node {
        let width = 60.0 * self.fraction.clamp(0.0, 1.0);
        let svg = format!(
            r##"<svg width="64" height="10"><rect x="0" y="2" width="{width:.1}" height="6" rx="1" fill="#b4531f" fill-opacity=".7"/></svg>"##
        );
        Node::Text(SafeHtml::from_raw(svg))
    }
}

/// A chip's typed field: a name, a width in bits, and what the bits mean.
pub struct Bit {
    pub name: &'static str,
    pub bits: u32,
    pub note: &'static str,
}

/// The bit ladder: fields laid out by width, most significant first.
pub struct Ladder {
    pub total: u32,
    pub bits: Vec<Bit>,
}

impl Widget for Ladder {
    fn into_node(self) -> Node {
        uses_self(&self, |s| s)
    }
}

fn uses_self(l: &Ladder, _f: fn(&Ladder) -> &Ladder) -> Node {
    use crate::html::to_html;

    // A one-bit field still needs room for its name, so segments get a floor and the rest is
    // shared out by width.
    const MIN: f64 = 52.0;
    let floor = MIN * l.bits.len() as f64;
    let scale = (660.0 - floor) / l.total as f64;
    let mut x = 20.0;

    let mut svg = String::from(
        r##"<svg viewBox="0 0 700 84" width="100%" role="img" aria-label="DeviceOut bit layout" style="font-family: ui-monospace, SFMono-Regular, Menlo, monospace; max-width: 700px; display: block">"##,
    );
    for b in &l.bits {
        let w = MIN + b.bits as f64 * scale;
        let fill = match b.bits {
            1 => "#fdf1ea",
            32 => "#f6e6dc",
            _ => "#ffffff",
        };
        svg.push_str(&format!(
            r##"<g class="blk" data-block="{name}" data-kind="{bits} bits" data-file="riscv/machine/src/spec.rs · DEVICE_OUT" data-what="{note}"><rect x="{x:.1}" y="16" width="{w:.1}" height="30" fill="{fill}" stroke="#b4531f"/><text x="{cx:.1}" y="36" text-anchor="middle" font-size="10" fill="#16181d">{name}</text><text x="{cx:.1}" y="60" text-anchor="middle" font-size="9" fill="#5b616e">{bits}</text></g>"##,
            name = SafeHtml::from_text(b.name).as_str(),
            note = SafeHtml::from_text(b.note).as_str(),
            bits = b.bits,
            cx = x + w / 2.0,
        ));
        x += w;
    }
    svg.push_str(r##"<text x="20" y="78" font-size="9" fill="#5b616e">most significant</text><text x="680" y="78" text-anchor="end" font-size="9" fill="#5b616e">least significant</text></svg>"##);
    let _ = to_html;
    Node::Text(SafeHtml::from_raw(svg))
}
