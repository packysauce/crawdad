//! The page: the machine as one tree, for every target.
//!
//! [`tree`] is the page, and it is the whole page — a header and three sections, each marked
//! with the tab it belongs to. [`render`] wraps that tree in a stylesheet for the published
//! document; `views/json.rs` hands the same tree to the webview, which draws it with the same
//! stylesheet. Neither target knows a fact: addresses, sizes and frequencies were formatted in
//! [`soc::report`], where the table is.
//!
//! Adding a tab means adding a section here. Adding a text target means a walk over [`Node`].

use soc::facts::Facts;
use soc::report::{mhz, size, PlanRow, RegionRow, Report};
use soc::{Kind, Layout};

use crate::html::{to_html, Element, Node, Widget};
use crate::views::hex32;

/// The stylesheet, inlined into the published page and shipped with the model.
pub const STYLE: &str = include_str!("style.css");

/// The page as data. The order is the reading order and the tab order.
pub fn tree(report: &Report) -> Node {
    Element::new("div")
        .attr("id", "pg")
        .child(bar(report))
        .child(
            Element::new("main")
                .class("panel")
                .child(section("layout", "Layout", layout(report)))
                .child(section("roadmap", "Roadmap", roadmap(report)))
                .child(section("reference", "Reference", reference(report))),
        )
        .into_node()
}

/// The published document: the palette, the stylesheet, and the tree.
pub fn render<M: Layout>(facts: &Facts) -> String {
    let report = Report::of::<M>(facts);
    let mut out = String::from("<style>\n");
    out.push_str(&soc::roles::variables(":root"));
    out.push_str(STYLE);
    out.push_str("</style>\n");
    out.push_str(&to_html(tree(&report)));
    out
}

/// A tab's body. The webview reads `data-tab`/`data-label` and builds its own navigation, so the
/// tree never carries a wall of buttons a document cannot use.
fn section(tab: &'static str, label: &'static str, body: Element) -> Node {
    body.attr("data-tab", tab).attr("data-label", label).into_node()
}

fn bar(report: &Report) -> Node {
    let devices = report.regions.iter().filter(|r| r.device.is_some()).count();
    let mut stats = Element::new("div").class("stats");
    for text in [
        format!("{} regions", report.regions.len()),
        format!("{devices} devices"),
        format!("{} clocks", report.clocks.len()),
        format!("{} spade files", report.spade_files),
    ] {
        stats = stats.child(Element::new("span").class("stat").child(text));
    }
    stats = stats
        .child(Element::new("span").class("live-fact"))
        .child(Element::new("span").class("hint").child("r to regenerate"));

    Element::new("header")
        .class("bar")
        .child(
            Element::new("div")
                .class("brand")
                .child(Element::new("span").class("brand-name").child(report.name))
                .child(Element::new("span").class("brand-tag").child(report.tagline.clone())),
        )
        .child(stats)
        .into_node()
}

fn layout(report: &Report) -> Element {
    Element::new("section")
        .child(
            Element::new("section")
                .class("split")
                .child(map(report))
                .child(rows(report))
                .child(
                    Element::new("aside")
                        .class("side")
                        .child(clocks(report))
                        .child(interrupts(report)),
                ),
        )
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

    let mut map = Element::new("div").class("map");
    for (region, weight) in report.regions.iter().zip(&weights) {
        map = map.child(
            Element::new("div")
                .class("block")
                .class(format!("kind-{}", region.kind.as_str()))
                .class_if(region.device.is_none(), "dark")
                .attr("style", format!("flex-grow:{:.5}", weight / total))
                .attr("data-name", region.name)
                .attr("title", range(region))
                .child(Element::new("span").class("block-name").child(region.name))
                .child(Element::new("span").class("block-range").child(hex32(region.base))),
        );
    }
    map.into_node()
}

fn rows(report: &Report) -> Node {
    let mut rows = Element::new("div").class("rows");
    for region in &report.regions {
        rows = rows.child(row(region));
    }
    rows.into_node()
}

fn row(region: &RegionRow) -> Element {
    let head = Element::new("div")
        .class("row-head")
        .child(Element::new("span").class("row-name").child(region.name))
        .child(
            Element::new("span")
                .class("pill")
                .class(format!("kind-{}", region.kind.as_str()))
                .child(region.kind.as_str()),
        )
        .child(
            Element::new("span")
                .class("row-range")
                .child(format!("{} .. {}", hex32(region.base), hex32(region.end()))),
        )
        .child(Element::new("span").class("row-size").child(size(region.size)));

    let mut body = Element::new("div")
        .class("row-body")
        .child(Element::new("p").class("doc").child(region.doc))
        .child(facts(region));
    if !region.registers.is_empty() {
        body = body.child(registers(region));
    }

    Element::new("div")
        .class("row")
        .class_if(region.device.is_none(), "dark")
        // A closed row still says what it is; the app opens one at a time.
        .class("shut")
        .attr("data-name", region.name)
        .attr("tabindex", "0")
        .child(head)
        .child(body)
}

fn facts(region: &RegionRow) -> Node {
    let kind = if matches!(region.kind, Kind::Ram) {
        "ram — memory"
    } else {
        "mmio — a window of registers"
    };
    Element::new("div")
        .class("facts")
        .child(fact("device", region.device.unwrap_or("nothing answers here")))
        .child(fact("kind", kind))
        .child(fact("size", size(region.size)))
        .into_node()
}

fn fact(label: &'static str, value: impl Into<String>) -> Node {
    Element::new("div")
        .class("fact")
        .child(Element::new("span").class("fact-label").child(label))
        .child(Element::new("span").class("fact-value").child(value.into()))
        .into_node()
}

fn registers(region: &RegionRow) -> Node {
    let head = Element::new("tr").children(
        ["register", "offset", "width"]
            .into_iter()
            .map(|title| Element::new("th").child(title).into_node()),
    );
    let mut table = Element::new("table").class("registers").child(head);
    for (name, offset, width) in &region.registers {
        table = table.child(
            Element::new("tr")
                .child(Element::new("td").class("mono").child(*name))
                .child(Element::new("td").class("mono").child(hex32(*offset)))
                .child(Element::new("td").child(format!("{width} bits"))),
        );
    }
    table.into_node()
}

fn clocks(report: &Report) -> Node {
    let mut box_ = Element::new("section")
        .class("clocks")
        .child(Element::new("h2").child("Clocks"));
    for clock in &report.clocks {
        let head = Element::new("div")
            .class("clock-head")
            .child(Element::new("span").class("clock-name").class("mono").child(clock.name))
            .child(Element::new("span").class("clock-mhz").child(mhz(clock.hz)));
        // A PLL branch reads `clk_74a ×2 ÷1`; a pin is its own source.
        let source = if clock.source == clock.name {
            format!("pin {}", clock.source)
        } else {
            format!("from {}", clock.source)
        };
        box_ = box_.child(
            Element::new("div")
                .class("clock")
                .child(head)
                .child(Element::new("div").class("source").child(source))
                .child(Element::new("p").class("doc").child(clock.doc)),
        );
    }
    box_.into_node()
}

fn interrupts(report: &Report) -> Node {
    let mut box_ = Element::new("section")
        .class("clocks")
        .child(Element::new("h2").child("Interrupts"));
    if report.interrupts.is_empty() {
        box_ = box_.child(
            Element::new("p")
                .class("doc")
                .child("Nothing is wired to the interrupt line yet."),
        );
    }
    for irq in &report.interrupts {
        box_ = box_.child(
            Element::new("div").class("clock").child(
                Element::new("div")
                    .class("clock-head")
                    .child(Element::new("span").class("clock-name").class("mono").child(irq.name))
                    .child(Element::new("span").class("clock-mhz").child(format!("code {}", irq.code))),
            ),
        );
    }
    box_.into_node()
}

fn roadmap(report: &Report) -> Element {
    let built: Vec<&PlanRow> = report.plan.iter().filter(|p| p.built).collect();
    let ahead: Vec<&PlanRow> = report.plan.iter().filter(|p| !p.built).collect();
    Element::new("section")
        .class("plan")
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
    let mut column = Element::new("section").class("column").child(
        Element::new("div")
            .class("column-head")
            .child(Element::new("h2").child(title))
            .child(Element::new("p").class("note").child(note)),
    );

    for slice in slices {
        let kind = slice.title.split(':').next().unwrap_or(&slice.title);
        let top = Element::new("div")
            .class("slice-top")
            .child(Element::new("span").class("slice-kind").child(kind))
            .child(Element::new("span").class("slice-title").child(slice.title.clone()));
        let mut facts = Element::new("div")
            .class("slice-facts")
            .child(Element::new("span").class("mono").child(slice.change.clone()));
        if slice.built {
            facts = facts
                .child(Element::new("span").child(format!("{} files", slice.files)))
                .child(Element::new("span").class("plus").child(format!("+{}", slice.added)))
                .child(Element::new("span").class("minus").child(format!("−{}", slice.removed)));
        }
        column = column.child(
            Element::new("div")
                .class("slice")
                .class_if(slice.built, "built")
                .class_if(!slice.built, "ahead")
                .child(top)
                .child(facts),
        );
    }
    column.into_node()
}

fn reference(report: &Report) -> Element {
    Element::new("section")
        .class("reference")
        .child(ladder(report))
        .child(address_space(report))
}

/// The packed device interface, one segment per field, widest first.
fn ladder(report: &Report) -> Node {
    let mut ladder = Element::new("div").class("ladder");
    for (i, field) in report.fields.iter().enumerate() {
        ladder = ladder.child(
            Element::new("div")
                .class("seg")
                .class(format!("cat-{}", i % 5 + 1))
                .attr("style", format!("flex-grow:{}", field.bits))
                .attr("title", format!("{} — {} bits", field.name, field.bits))
                .child(Element::new("span").class("seg-name").child(field.name))
                .child(
                    Element::new("span")
                        .class("seg-bits")
                        .child(field.bits.to_string()),
                ),
        );
    }

    let mut keys = Element::new("div").class("keys");
    for field in &report.fields {
        keys = keys.child(Element::new("span").class("key").child(format!(
            "{} {} · {}",
            field.name, field.bits, field.note
        )));
    }

    Element::new("section")
        .class("card")
        .child(Element::new("h2").child("Device bus reply"))
        .child(Element::new("p").class("note").child(format!(
            "{} bits, highest first. Every device hands back the same fields, packed into one word.",
            report.bus_bits
        )))
        .child(ladder)
        .child(keys)
        .into_node()
}

fn address_space(report: &Report) -> Node {
    let head = Element::new("tr").children(
        ["region", "base", "end", "size", "kind", "device"]
            .into_iter()
            .map(|title| Element::new("th").child(title).into_node()),
    );
    let mut table = Element::new("table").class("regions").child(head);
    for region in &report.regions {
        table = table.child(
            Element::new("tr")
                .child(Element::new("td").child(region.name))
                .child(Element::new("td").class("mono").child(hex32(region.base)))
                .child(Element::new("td").class("mono").child(hex32(region.end())))
                .child(Element::new("td").child(size(region.size)))
                .child(Element::new("td").child(region.kind.as_str()))
                .child(
                    Element::new("td")
                        .class("mono")
                        .child(region.device.unwrap_or("—")),
                ),
        );
    }
    Element::new("section")
        .class("card")
        .child(Element::new("h2").child("Address space"))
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
    use soc::Crawdad;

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
        let html = to_html(page.clone());
        for (tab, label) in [("layout", "Layout"), ("roadmap", "Roadmap"), ("reference", "Reference")] {
            assert!(html.contains(&format!("data-tab=\"{tab}\"")), "{tab} is missing");
            assert!(html.contains(&format!("data-label=\"{label}\"")), "{label} is missing");
        }
        // The webview derives its navigation from the tree, so the count is the contract.
        let json = to_json(&page);
        assert_eq!(json.matches("\"data-tab\"").count(), 3, "{json}");
    }

    #[test]
    fn a_region_can_be_found_from_either_half_of_the_split() {
        let html = to_html(tree(&report()));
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

}
