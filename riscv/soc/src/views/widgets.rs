//! The widget set over the markup kernel: what a section *says*, as typed values.
//!
//! A widget owns its structure and its classes; a view never formats a tag or escapes text.
//! Adding a fact to a chip means adding a field to a widget, not another `writeln!`.
//!
//! # The contract, for the next person adding a widget
//!
//! - **One method.** `Widget::into_node(self) -> Node`, plus `From<T> for Node`, so a widget
//!   drops straight into `Element::children`. Nothing else is expected of it.
//! - **Take data, not markup.** Fields are typed and named after what they mean (`Fraction`,
//!   `StopTone`, `Span`); a `String` field is prose, never a tag.
//! - **Never escape, never format a tag.** `SafeHtml::from_text` runs at every string boundary in
//!   the kernel, and `Element::new(&'static str)` keeps tags to a fixed vocabulary. Reaching for
//!   `SafeHtml::from_raw` means the value is markup this crate rendered, and nothing else.
//! - **One class per `class()` call.** The kernel joins them, so `class("a b")` would work and
//!   would be invisible to the stylesheet check below.
//! - **Every class you emit must exist in `views/progress/style.css`.** `every_class_is_styled`
//!   scans the `class("…")` literals in this file *and* in `progress.rs` against the sheet, so a
//!   typo is a test failure and not a silently unstyled box. (`progress.rs` still composes some
//!   markup of its own; until that moves in here, its classes are checked the same way.)
//! - **Say what it is for in the type's own doc.** These are debug surfaces: the reader is
//!   whoever is looking at the machine at 2am, not a designer.

use crate::html::{Element, Node, SafeHtml, Widget};

/// The dashboard, as a grid of quadrants.
pub struct Grid(pub Vec<Node>);

impl Widget for Grid {
    fn into_node(self) -> Node {
        Element::new("div")
            .class("grid")
            .children(self.0)
            .into_node()
    }
}

/// How much of the dashboard row a quadrant takes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Span {
    /// The whole row: one section, one heading to scroll past.
    Full,
}

impl Span {
    fn class(self) -> &'static str {
        match self {
            Span::Full => "wide",
        }
    }
}

/// One system: a heading band with its fraction, a band of tiles, and the detail below.
///
/// A quadrant knows nothing about which system it holds — machine, board, renderers are all
/// just a name, a fraction, a band of tiles, and the boxes folded away beneath them.
pub struct Quadrant {
    /// The anchor the stuck header scrolls to.
    pub id: &'static str,
    /// The section this card belongs to, shown above the name.
    pub eyebrow: &'static str,
    pub name: &'static str,
    /// The directory the system lives in, as a small chip.
    pub tag: &'static str,
    /// The colour family: `machine`, `pocket`, `renderers`.
    pub kind: &'static str,
    pub span: Span,
    /// A sentence or two on what this system is and what it does.
    pub blurb: &'static str,
    /// Whatever the system wants to show: the map, a band of tiles, a table.
    pub body: Vec<Node>,
    /// One line of small print under the body.
    pub meta: Option<String>,
}

impl Widget for Quadrant {
    fn into_node(self) -> Node {
        let title = Element::new("div")
            .class("qtitle")
            .child(Element::new("h2").class("qname").child(self.name))
            .child(Element::new("span").class("qtag").child(self.tag));
        let head = Element::new("header")
            .class("qhead")
            .child(Element::new("div").class("qeyebrow").child(self.eyebrow))
            .child(title)
            .child(Element::new("p").class("qblurb").child(self.blurb));
        let mut quad = Element::new("section")
            .attr("id", self.id)
            .class("quad")
            .class(self.kind)
            .class(self.span.class())
            .child(head)
            .children(self.body);
        if let Some(meta) = self.meta {
            quad = quad.child(Element::new("div").class("qmeta").child(meta));
        }
        quad.into_node()
    }
}

/// One component of a platform, with how far its support has got.
pub struct Level {
    pub name: String,
    /// What the component is, or what is still missing.
    pub note: String,
    /// 0.0 = absent, 1.0 = done.
    pub done: f64,
}

impl Widget for Level {
    fn into_node(self) -> Node {
        let pct = (self.done.clamp(0.0, 1.0) * 100.0).round() as u32;
        Element::new("div")
            .class("level")
            .child(
                Element::new("div")
                    .class("lvtext")
                    .child(Element::new("span").class("lvname").child(self.name))
                    .child(Element::new("span").class("lvnote").child(self.note)),
            )
            .child(Element::new("div").class("lvbar").child(
                Element::new("i").attr("style", SafeHtml::from_text(format!("width:{pct}%"))),
            ))
            .child(Element::new("span").class("lvpct").child(format!("{pct}%")))
            .into_node()
    }
}

pub struct Levels(pub Vec<Level>);

impl Widget for Levels {
    fn into_node(self) -> Node {
        Element::new("div")
            .class("levels")
            .children(self.0.into_iter().map(Node::from))
            .into_node()
    }
}

/// One label/value pair, for the small print inside a quadrant's details.
pub struct Fact {
    pub label: &'static str,
    pub value: String,
}

impl Widget for Fact {
    fn into_node(self) -> Node {
        Element::new("div")
            .class("fact")
            .child(Element::new("span").class("k").child(self.label))
            .child(" ")
            .child(Element::new("span").class("v").child(self.value))
            .into_node()
    }
}

pub struct FactList(pub Vec<Fact>);

impl Widget for FactList {
    fn into_node(self) -> Node {
        Element::new("div")
            .class("qfacts")
            .children(self.0.into_iter().map(Node::from))
            .into_node()
    }
}

/// Two panes inside one quadrant: the drawing on the left, the reading on the right.
pub struct Split {
    pub left: Vec<Node>,
    pub right: Vec<Node>,
}

impl Widget for Split {
    fn into_node(self) -> Node {
        Element::new("div")
            .class("qsplit")
            .child(Element::new("div").class("qdraw").children(self.left))
            .child(Element::new("div").class("qside").children(self.right))
            .into_node()
    }
}

/// How far a station has got.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StopTone {
    /// Work is in the commit.
    Built,
    /// The bookmark the line ends at today.
    Now,
    /// A slice of the plan: the stop is named, the track is not laid.
    Planned,
}

impl StopTone {
    fn class(self) -> &'static str {
        match self {
            StopTone::Built => "built",
            StopTone::Now => "now",
            StopTone::Planned => "planned",
        }
    }
}

/// One stop on a line: a commit, a bookmark, or a slice still to come.
pub struct Stop {
    pub tone: StopTone,
    /// The slice's own prefix — `docs`, `repo`, `soc`, `kernel` — as a chip.
    pub tag: Option<String>,
    pub name: String,
    /// Date, change id and churn, one line under the name.
    pub note: String,
    pub badge: Option<String>,
    pub bar: Option<Bar>,
}

impl Widget for Stop {
    fn into_node(self) -> Node {
        let mut head = Vec::new();
        if let Some(tag) = self.tag {
            head.push(Node::from(
                Element::new("span")
                    .class("chip")
                    .class("tag")
                    .class(tag_class(&tag))
                    .child(tag),
            ));
        }
        head.push(Node::from(
            Element::new("span").class("nm").child(self.name),
        ));
        if let Some(badge) = self.badge {
            head.push(Node::from(Element::new("span").class("chip").child(badge)));
        }
        if let Some(bar) = self.bar {
            head.push(bar.into_node());
        }
        Element::new("div")
            .class("stop")
            .class(self.tone.class())
            .child(Element::new("span").class("dot"))
            .child(
                Element::new("div")
                    .child(Element::new("div").class("head").children(head))
                    .child(Element::new("span").class("sub").child(self.note)),
            )
            .into_node()
    }
}

/// A stretch of line under one heading: what is laid, and what is only on the map.
pub struct Leg {
    pub label: &'static str,
    pub note: String,
    pub stops: Vec<Stop>,
}

pub struct Metro(pub Vec<Leg>);

impl Widget for Metro {
    fn into_node(self) -> Node {
        let lines: Vec<Node> = self
            .0
            .into_iter()
            .map(|leg| {
                let head = Element::new("div")
                    .class("leg")
                    .child(Element::new("h3").class("nm").child(leg.label))
                    .child(Element::new("span").class("note").child(leg.note));
                Element::new("section")
                    .class("line")
                    .child(head)
                    .children(leg.stops.into_iter().map(Node::from))
                    .into_node()
            })
            .collect();
        Element::new("div")
            .class("metro")
            .children(lines)
            .into_node()
    }
}

/// Colour the prefix chips by lane, so the eye finds `docs` or `kernel` without reading.
fn tag_class(tag: &str) -> &'static str {
    match tag {
        "docs" => "t-docs",
        "repo" => "t-repo",
        "soc" => "t-soc",
        "kernel" => "t-kernel",
        _ => "t-other",
    }
}

pub struct Section {
    /// The anchor the stuck header scrolls to.
    pub id: &'static str,
    /// The colour family, e.g. `roadmap`.
    pub kind: &'static str,
    pub title: &'static str,
    pub note: &'static str,
    pub body: Vec<Node>,
}

impl Widget for Section {
    fn into_node(self) -> Node {
        let mut head = Element::new("header")
            .class("shead")
            .child(Element::new("h2").class("sname").child(self.title));
        if !self.note.is_empty() {
            head = head.child(Element::new("span").class("note").child(self.note));
        }
        Element::new("section")
            .attr("id", self.id)
            .attr("data-section", SafeHtml::from_text(self.title))
            .class("sect")
            .class(self.kind)
            .child(head)
            .children(self.body)
            .into_node()
    }
}

/// One line of the plan: a state, a name, and a note.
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
    /// Width of the drawing in user units. Text is fixed-size, so a narrow card gets a
    /// drawing sized for it rather than a shrunken one.
    pub width: f64,
}

impl Widget for Ladder {
    fn into_node(self) -> Node {
        // A one-bit field still needs room for its name, so segments get a floor and the rest
        // is shared out by width.
        let min = if self.width < 420.0 { 30.0 } else { 52.0 };
        let pad = 8.0;
        let floor = min * self.bits.len() as f64;
        let scale = (self.width - 2.0 * pad - floor) / self.total as f64;
        let mut x = pad;

        let mut svg = format!(
            r##"<svg viewBox="0 0 {} 84" width="100%" role="img" aria-label="DeviceOut bit layout" style="font-family: ui-monospace, SFMono-Regular, Menlo, monospace; max-width: {}px; display: block">"##,
            self.width, self.width
        );
        for b in &self.bits {
            let w = min + b.bits as f64 * scale;
            let fill = match b.bits {
                1 => "#fdf1ea",
                32 => "#f6e6dc",
                _ => "#ffffff",
            };
            svg.push_str(&format!(
                r##"<g class="blk" data-block="{name}" data-kind="{bits} bits" data-file="riscv/soc/src/spec.rs · DEVICE_OUT" data-what="{note}"><rect x="{x:.1}" y="16" width="{w:.1}" height="30" fill="{fill}" stroke="#b4531f"/><text x="{cx:.1}" y="36" text-anchor="middle" font-size="10" fill="#16181d">{name}</text><text x="{cx:.1}" y="60" text-anchor="middle" font-size="9" fill="#5b616e">{bits}</text></g>"##,
                name = SafeHtml::from_text(b.name).as_str(),
                note = SafeHtml::from_text(b.note).as_str(),
                bits = b.bits,
                cx = x + w / 2.0,
            ));
            x += w;
        }
        let end = self.width - pad;
        svg.push_str(&format!(
            r##"<text x="{pad}" y="78" font-size="9" fill="#5b616e">most significant</text><text x="{end}" y="78" text-anchor="end" font-size="9" fill="#5b616e">least significant</text></svg>"##
        ));
        Node::Text(SafeHtml::from_raw(svg))
    }
}

#[cfg(test)]
mod seam {
    //! The two rules a widget cannot break silently.

    /// The `class("…")` literals in this file, skipping comments — the contract above spells one
    /// out in prose, and a prose example is not a widget.
    fn class_literals(source: &str) -> Vec<String> {
        let mut out = Vec::new();
        for line in source.lines() {
            let code = match line.find("//") {
                Some(at) => &line[..at],
                None => line,
            };
            let mut rest = code;
            while let Some(i) = rest.find("class(\"") {
                let after = &rest[i + "class(\"".len()..];
                match after.find('"') {
                    Some(end) => {
                        out.push(after[..end].to_string());
                        rest = &after[end + 1..];
                    }
                    None => break,
                }
            }
        }
        out
    }

    /// Every class a widget can emit has a rule in the stylesheet it is rendered against.
    ///
    /// This is the seam's weakest link: `class()` takes a string, the sheet matches it by string,
    /// and nothing used to connect the two. A second person writing widgets would find out by
    /// looking at an unstyled box.
    #[test]
    fn every_class_is_styled() {
        const SOURCES: [&str; 2] = [include_str!("widgets.rs"), include_str!("progress.rs")];
        const SHEET: &str = include_str!("progress/style.css");

        let mut classes = Vec::new();
        for source in SOURCES {
            for class in class_literals(source) {
                classes.push(class);
            }
        }
        assert!(!classes.is_empty(), "no classes found to check");

        let mut unstyled = Vec::new();
        for class in &classes {
            // The sheet scopes every rule to `#pg`. A class with no rule at all there is a bug.
            if !SHEET.contains(&format!(".{class}")) {
                unstyled.push(class.clone());
            }
        }
        unstyled.sort();
        unstyled.dedup();
        assert!(unstyled.is_empty(), "no rule for: {unstyled:?}");
    }

    /// A class is one token. `class("a b")` would pass the check above by accident of substring
    /// matching and then never match a rule.
    #[test]
    fn a_class_is_one_token() {
        for SOURCE in [include_str!("widgets.rs"), include_str!("progress.rs")] {
            let mut offenders = Vec::new();
            for class in class_literals(SOURCE) {
                if class.contains(' ') || class.is_empty() {
                    offenders.push(class);
                }
            }
            assert!(offenders.is_empty(), "not one class: {offenders:?}");
        }
    }
}
