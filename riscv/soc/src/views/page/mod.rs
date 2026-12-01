//! The page: the machine as one tree, for the document targets.
//!
//! [`tree`] is the page — a header and three sections, each marked with the tab it belongs to.
//! [`render`] wraps it in the stylesheet for the published document; `views/json.rs` hands the
//! same tree to the webview, which draws it with the same stylesheet. Neither target knows a
//! fact: addresses, sizes and frequencies were formatted in [`crate::report`], where the table is.
//!
//! This is a *document* seam, and it is worth saying what it is not. The other two renderers do
//! not walk this tree and should not: `sim/ui` reads [`crate::Report`] and draws gpui elements, and
//! the Spade views render tables (`views/isa.rs`, `alu.rs`, `exec.rs`) straight to text. What all
//! of them share is `spec.rs` / [`Facts`] and the [`crate::views::View`] registry — the tree is
//! only what a document or a DOM can use.
//!
//! # The contract, for the next person writing a section
//!
//! - **Name things, never spell them.** `Element::new(Tag::Div)`, `.class(Class::RowHead)`,
//!   `.attr(Attr::Name, …)`: the vocabulary is `html.rs`, so a typo is a missing variant and the
//!   build says so. `format!` is only for values (a kind, a category), never for a name.
//! - **Every class must exist in `style.css`.** `every_class_is_styled` walks `Class::ALL` — the
//!   whole vocabulary, not just the classes today's data happens to emit — against the sheet.
//! - **No tags, no escapes, no facts.** `to_html` is the only escape, and a number arrives here
//!   already formatted.

use crate::facts::Facts;
use crate::report::{mhz, size, PlanRow, RegionRow, Report};
use crate::{Kind, Layout};

use crate::html::{to_html, Attr, Class, Element, Node, Tag};
use crate::html::hex32;

/// The rules, inlined into the published page and shipped with the model.
pub const STYLE: &str = include_str!("style.css");

/// The page's stylesheet: the palette this crate emits, then the rules. One definition, because
/// the document and the model have to be the same page.
pub fn stylesheet() -> String {
    format!("{}{}", crate::roles::variables(":root"), STYLE)
}

/// The page's tabs. The webview builds its navigation from the tree, so the keys are the contract
/// between this file and `sim/vscode/src/app.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Layout,
    Roadmap,
    Reference,
}

impl Tab {
    pub const ALL: &'static [Tab] = &[Tab::Layout, Tab::Roadmap, Tab::Reference];

    pub const fn key(self) -> &'static str {
        match self {
            Tab::Layout => "layout",
            Tab::Roadmap => "roadmap",
            Tab::Reference => "reference",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Tab::Layout => "Layout",
            Tab::Roadmap => "Roadmap",
            Tab::Reference => "Reference",
        }
    }
}

/// The page as data. The order is the reading order and the tab order.
pub fn tree(report: &Report) -> Node {
    let panel = Tab::ALL.iter().fold(
        Element::new(Tag::Main).class(Class::Panel),
        |panel, tab| panel.child(section(*tab, body(*tab, report))),
    );

    Element::new(Tag::Div)
        .attr(Attr::Id, "pg")
        .child(bar(report))
        .child(panel)
        .into_node()
}

/// The published document: the palette, the stylesheet, and the tree.
pub fn render<M: Layout>(facts: &Facts) -> String {
    let report = Report::of::<M>(facts);
    let mut out = String::from("<style>\n");
    out.push_str(&stylesheet());
    out.push_str("</style>\n");
    out.push_str(&to_html(&tree(&report)));
    out
}

fn body(tab: Tab, report: &Report) -> Element {
    match tab {
        Tab::Layout => layout(report),
        Tab::Roadmap => roadmap(report),
        Tab::Reference => reference(report),
    }
}

/// A tab's body. The webview reads `data-tab`/`data-label` and builds its own navigation, so the
/// tree never carries a wall of buttons a document cannot use.
fn section(tab: Tab, body: Element) -> Node {
    body.attr(Attr::Tab, tab.key())
        .attr(Attr::Label, tab.label())
        .into_node()
}

fn bar(report: &Report) -> Node {
    let devices = report.regions.iter().filter(|r| r.device.is_some()).count();
    let mut stats = Element::new(Tag::Div).class(Class::Stats);
    for text in [
        format!("{} regions", report.regions.len()),
        format!("{devices} devices"),
        format!("{} clocks", report.clocks.len()),
        format!("{} spade files", report.spade_files),
    ] {
        stats = stats.child(Element::new(Tag::Span).class(Class::Stat).child(text));
    }
    stats = stats
        .child(Element::new(Tag::Span).class(Class::LiveFact))
        .child(
            Element::new(Tag::Span)
                .class(Class::Hint)
                .child("r to regenerate"),
        );

    Element::new(Tag::Header)
        .class(Class::Bar)
        .child(
            Element::new(Tag::Div)
                .class(Class::Brand)
                .child(
                    Element::new(Tag::Span)
                        .class(Class::BrandName)
                        .child(report.name),
                )
                .child(
                    Element::new(Tag::Span)
                        .class(Class::BrandTag)
                        .child(report.tagline.clone()),
                ),
        )
        .child(stats)
        .into_node()
}

fn layout(report: &Report) -> Element {
    Element::new(Tag::Section).child(
        Element::new(Tag::Section)
            .class(Class::Split)
            .child(map(report))
            .child(rows(report))
            .child(
                Element::new(Tag::Aside)
                    .class(Class::Side)
                    .child(clocks(report))
                    .child(interrupts(report)),
            ),
    )
}

/// The `kind-ram`/`kind-mmio` family, from the table's own `Kind`.
fn kind_class(kind: Kind) -> Class {
    match kind {
        Kind::Ram => Class::KindRam,
        Kind::Mmio => Class::KindMmio,
    }
}

/// The `cat-1`…`cat-5` cycle, without a `format!` in sight.
fn cat_class(index: usize) -> Class {
    match index % 5 {
        0 => Class::Cat1,
        1 => Class::Cat2,
        2 => Class::Cat3,
        3 => Class::Cat4,
        _ => Class::Cat5,
    }
}

/// A not-to-scale map: each block takes the row in proportion to log2 of its size, so 4 KiB and
/// 64 MiB are both clickable and the exact address is never hidden.
fn map(report: &Report) -> Node {
    let weights: Vec<f64> = report
        .regions
        .iter()
        .map(|r| ((r.end() - r.base + 1) as f64).log2().max(1.0))
        .collect();
    let total: f64 = weights.iter().sum();

    let mut map = Element::new(Tag::Div).class(Class::Map);
    for (region, weight) in report.regions.iter().zip(&weights) {
        map = map.child(
            Element::new(Tag::Div)
                .class(Class::Block)
                .class(kind_class(region.kind))
                .class_if(Class::Dark, region.device.is_none())
                .attr(Attr::Style, format!("flex-grow:{:.5}", weight / total))
                .attr(Attr::Name, region.name)
                .attr(Attr::Title, range(region))
                .child(
                    Element::new(Tag::Span)
                        .class(Class::BlockName)
                        .child(region.name),
                )
                .child(
                    Element::new(Tag::Span)
                        .class(Class::BlockRange)
                        .child(hex32(region.base)),
                ),
        );
    }
    map.into_node()
}

fn rows(report: &Report) -> Node {
    let mut rows = Element::new(Tag::Div).class(Class::Rows);
    for region in &report.regions {
        rows = rows.child(row(region));
    }
    rows.into_node()
}

fn row(region: &RegionRow) -> Element {
    let head = Element::new(Tag::Div)
        .class(Class::RowHead)
        .child(
            Element::new(Tag::Span)
                .class(Class::RowName)
                .child(region.name),
        )
        .child(
            Element::new(Tag::Span)
                .class(Class::Pill)
                .class(kind_class(region.kind))
                .child(region.kind.as_str()),
        )
        .child(
            Element::new(Tag::Span)
                .class(Class::RowRange)
                .child(format!("{} .. {}", hex32(region.base), hex32(region.end()))),
        )
        .child(
            Element::new(Tag::Span)
                .class(Class::RowSize)
                .child(size(region.size)),
        );

    let mut body = Element::new(Tag::Div)
        .class(Class::RowBody)
        .child(
            Element::new(Tag::Paragraph)
                .class(Class::Doc)
                .child(region.doc),
        )
        .child(facts(region));
    if !region.registers.is_empty() {
        body = body.child(registers(region));
    }

    Element::new(Tag::Div)
        .class(Class::RowItem)
        .class_if(Class::Dark, region.device.is_none())
        // A closed row still says what it is; the app opens one at a time.
        .class(Class::Shut)
        .attr(Attr::Name, region.name)
        .attr(Attr::TabIndex, "0")
        .child(head)
        .child(body)
}

fn facts(region: &RegionRow) -> Node {
    let kind = if matches!(region.kind, Kind::Ram) {
        "ram — memory"
    } else {
        "mmio — a window of registers"
    };
    Element::new(Tag::Div)
        .class(Class::Facts)
        .child(fact("device", region.device.unwrap_or("nothing answers here")))
        .child(fact("kind", kind))
        .child(fact("size", size(region.size)))
        .into_node()
}

fn fact(label: &'static str, value: impl Into<String>) -> Node {
    Element::new(Tag::Div)
        .class(Class::Fact)
        .child(
            Element::new(Tag::Span)
                .class(Class::FactLabel)
                .child(label),
        )
        .child(
            Element::new(Tag::Span)
                .class(Class::FactValue)
                .child(value.into()),
        )
        .into_node()
}

fn registers(region: &RegionRow) -> Node {
    let head = Element::new(Tag::TableRow).children(
        ["register", "offset", "width"]
            .into_iter()
            .map(|title| Element::new(Tag::TableHeader).child(title).into_node()),
    );
    let mut table = Element::new(Tag::Table)
        .class(Class::Registers)
        .child(head);
    for (name, offset, width) in &region.registers {
        table = table.child(
            Element::new(Tag::TableRow)
                .child(
                    Element::new(Tag::TableCell)
                        .class(Class::Mono)
                        .child(*name),
                )
                .child(
                    Element::new(Tag::TableCell)
                        .class(Class::Mono)
                        .child(hex32(*offset)),
                )
                .child(Element::new(Tag::TableCell).child(format!("{width} bits"))),
        );
    }
    table.into_node()
}

fn clocks(report: &Report) -> Node {
    let mut box_ = Element::new(Tag::Section)
        .class(Class::Clocks)
        .child(Element::new(Tag::Heading).child("Clocks"));
    for clock in &report.clocks {
        let head = Element::new(Tag::Div)
            .class(Class::ClockHead)
            .child(
                Element::new(Tag::Span)
                    .class(Class::ClockName)
                    .class(Class::Mono)
                    .child(clock.name),
            )
            .child(
                Element::new(Tag::Span)
                    .class(Class::ClockMhz)
                    .child(mhz(clock.hz)),
            );
        // A PLL branch reads `clk_74a ×2 ÷1`; a pin is its own source.
        let source = if clock.source == clock.name {
            format!("pin {}", clock.source)
        } else {
            format!("from {}", clock.source)
        };
        box_ = box_.child(
            Element::new(Tag::Div)
                .class(Class::Clock)
                .child(head)
                .child(Element::new(Tag::Div).class(Class::Source).child(source))
                .child(
                    Element::new(Tag::Paragraph)
                        .class(Class::Doc)
                        .child(clock.doc),
                ),
        );
    }
    box_.into_node()
}

fn interrupts(report: &Report) -> Node {
    let mut box_ = Element::new(Tag::Section)
        .class(Class::Clocks)
        .child(Element::new(Tag::Heading).child("Interrupts"));
    if report.interrupts.is_empty() {
        box_ = box_.child(
            Element::new(Tag::Paragraph)
                .class(Class::Doc)
                .child("Nothing is wired to the interrupt line yet."),
        );
    }
    for irq in &report.interrupts {
        box_ = box_.child(
            Element::new(Tag::Div).class(Class::Clock).child(
                Element::new(Tag::Div)
                    .class(Class::ClockHead)
                    .child(
                        Element::new(Tag::Span)
                            .class(Class::ClockName)
                            .class(Class::Mono)
                            .child(irq.name),
                    )
                    .child(
                        Element::new(Tag::Span)
                            .class(Class::ClockMhz)
                            .child(format!("code {}", irq.code)),
                    ),
            ),
        );
    }
    box_.into_node()
}

fn roadmap(report: &Report) -> Element {
    let built: Vec<&PlanRow> = report.plan.iter().filter(|p| p.built).collect();
    let ahead: Vec<&PlanRow> = report.plan.iter().filter(|p| !p.built).collect();
    Element::new(Tag::Section)
        .class(Class::Plan)
        .child(column(
            "Recent",
            "Newest last; the older stops are in the log.",
            &built,
        ))
        .child(column(
            "Upcoming",
            "Empty slices, described and waiting. Each one is a commit on the plans bookmark.",
            &ahead,
        ))
}

fn column(title: &'static str, note: &'static str, slices: &[&PlanRow]) -> Node {
    let mut column = Element::new(Tag::Section)
        .class(Class::Column)
        .child(
            Element::new(Tag::Div)
                .class(Class::ColumnHead)
                .child(Element::new(Tag::Heading).child(title))
                .child(Element::new(Tag::Paragraph).class(Class::Note).child(note)),
        );

    for slice in slices {
        let kind = slice.title.split(':').next().unwrap_or(&slice.title);
        let top = Element::new(Tag::Div)
            .class(Class::SliceTop)
            .child(
                Element::new(Tag::Span)
                    .class(Class::SliceKind)
                    .child(kind),
            )
            .child(
                Element::new(Tag::Span)
                    .class(Class::SliceTitle)
                    .child(slice.title.clone()),
            );
        let mut facts = Element::new(Tag::Div)
            .class(Class::SliceFacts)
            .child(
                Element::new(Tag::Span)
                    .class(Class::Mono)
                    .child(slice.change.clone()),
            );
        if slice.built {
            facts = facts
                .child(Element::new(Tag::Span).child(format!("{} files", slice.files)))
                .child(
                    Element::new(Tag::Span)
                        .class(Class::Plus)
                        .child(format!("+{}", slice.added)),
                )
                .child(
                    Element::new(Tag::Span)
                        .class(Class::Minus)
                        .child(format!("−{}", slice.removed)),
                );
        }
        column = column.child(
            Element::new(Tag::Div)
                .class(Class::Slice)
                .class_if(Class::Built, slice.built)
                .class_if(Class::Ahead, !slice.built)
                .child(top)
                .child(facts),
        );
    }
    column.into_node()
}

fn reference(report: &Report) -> Element {
    Element::new(Tag::Section)
        .class(Class::Reference)
        .child(ladder(report))
        .child(address_space(report))
}

/// The packed device interface, one segment per field, widest first.
fn ladder(report: &Report) -> Node {
    let mut ladder = Element::new(Tag::Div).class(Class::Ladder);
    for (i, field) in report.fields.iter().enumerate() {
        ladder = ladder.child(
            Element::new(Tag::Div)
                .class(Class::Seg)
                .class(cat_class(i))
                .attr(Attr::Style, format!("flex-grow:{}", field.bits))
                .attr(
                    Attr::Title,
                    format!("{} — {} bits", field.name, field.bits),
                )
                .child(
                    Element::new(Tag::Span)
                        .class(Class::SegName)
                        .child(field.name),
                )
                .child(
                    Element::new(Tag::Span)
                        .class(Class::SegBits)
                        .child(field.bits.to_string()),
                ),
        );
    }

    let mut keys = Element::new(Tag::Div).class(Class::Keys);
    for field in &report.fields {
        keys = keys.child(
            Element::new(Tag::Span)
                .class(Class::Key)
                .child(format!("{} {} · {}", field.name, field.bits, field.note)),
        );
    }

    Element::new(Tag::Section)
        .class(Class::Card)
        .child(Element::new(Tag::Heading).child("Device bus reply"))
        .child(Element::new(Tag::Paragraph).class(Class::Note).child(format!(
            "{} bits, highest first. Every device hands back the same fields, packed into one word.",
            report.bus_bits
        )))
        .child(ladder)
        .child(keys)
        .into_node()
}

fn address_space(report: &Report) -> Node {
    let head = Element::new(Tag::TableRow).children(
        ["region", "base", "end", "size", "kind", "device"]
            .into_iter()
            .map(|title| Element::new(Tag::TableHeader).child(title).into_node()),
    );
    let mut table = Element::new(Tag::Table)
        .class(Class::Regions)
        .child(head);
    for region in &report.regions {
        table = table.child(
            Element::new(Tag::TableRow)
                .child(Element::new(Tag::TableCell).child(region.name))
                .child(
                    Element::new(Tag::TableCell)
                        .class(Class::Mono)
                        .child(hex32(region.base)),
                )
                .child(
                    Element::new(Tag::TableCell)
                        .class(Class::Mono)
                        .child(hex32(region.end())),
                )
                .child(Element::new(Tag::TableCell).child(size(region.size)))
                .child(
                    Element::new(Tag::TableCell).child(region.kind.as_str()),
                )
                .child(
                    Element::new(Tag::TableCell)
                        .class(Class::Mono)
                        .child(region.device.unwrap_or("—")),
                ),
        );
    }
    Element::new(Tag::Section)
        .class(Class::Card)
        .child(Element::new(Tag::Heading).child("Address space"))
        .child(table)
        .into_node()
}

fn range(region: &RegionRow) -> String {
    format!(
        "{} {}..{}",
        region.name,
        hex32(region.base),
        hex32(region.end())
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::to_json;
    use crate::Crawdad;

    fn report() -> Report {
        let facts = Facts::collect(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(2)
                .unwrap(),
        );
        Report::of::<Crawdad>(&facts)
    }

    #[test]
    fn every_tab_is_a_section_with_a_label() {
        let page = tree(&report());
        let html = to_html(&page);
        for tab in Tab::ALL {
            assert!(
                html.contains(&format!("data-tab=\"{}\"", tab.key())),
                "{} is missing",
                tab.key()
            );
            assert!(
                html.contains(&format!("data-label=\"{}\"", tab.label())),
                "{} is missing",
                tab.label()
            );
        }
        // The webview derives its navigation from the tree, so the count is the contract.
        let json = to_json(&page);
        assert_eq!(
            json.matches("\"data-tab\"").count(),
            Tab::ALL.len(),
            "{json}"
        );
    }

    #[test]
    fn a_region_can_be_found_from_either_half_of_the_split() {
        let html = to_html(&tree(&report()));
        for region in report().regions {
            // One block on the map and one row, both addressable by name — that is what makes
            // hovering one light the other.
            assert_eq!(
                html.matches(&format!("data-name=\"{}\"", region.name)).count(),
                2,
                "{} is not on both the map and the rows",
                region.name
            );
        }
    }

    #[test]
    fn a_slice_is_a_slice_only_once_there_is_one() {
        // The roadmap's classes (`slice`, `built`, `ahead`, …) are emitted only when the plan
        // has entries, which is a jj checkout and not a git worktree. The vocabulary stays
        // whole either way; this says so rather than pretending today's data is the contract.
        let report = report();
        let html = to_html(&tree(&report));
        if report.plan.is_empty() {
            assert!(!html.contains("class=\"slice"), "a slice appeared from nowhere");
        } else {
            assert!(html.contains("class=\"slice"), "a plan with no slices on the page");
        }
    }
}

/// The join a reader cannot see: every class in the vocabulary must have a rule in the sheet.
///
/// This is the seam's weakest link, so it is a test rather than a convention — and because it
/// walks `Class::ALL` it covers the classes no branch of today's data reaches.
#[cfg(test)]
mod seam {
    use crate::html::Class;

    #[test]
    fn every_class_is_styled() {
        let sheet = include_str!("style.css");
        let mut unstyled: Vec<&str> = Class::ALL
            .iter()
            .map(|class| class.as_str())
            .filter(|name| !sheet.contains(&format!(".{name}")))
            .collect();
        unstyled.sort();
        assert!(unstyled.is_empty(), "no rule for: {unstyled:?}");
    }

    #[test]
    fn the_tab_keys_are_distinct_and_lowercase() {
        let keys: Vec<&str> = super::Tab::ALL.iter().map(|tab| tab.key()).collect();
        for (i, key) in keys.iter().enumerate() {
            assert_eq!(*key, key.to_ascii_lowercase(), "{key} is not a tab key");
            assert!(!keys[i + 1..].contains(key), "{key} is used twice");
        }
    }
}
