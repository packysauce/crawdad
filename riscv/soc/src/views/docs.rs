//! The human view: the map as a page, in the same shape as the other `docs/` explainers.

use std::fmt::Write as _;

use crate::views::hex32;
use soc::plot::{self, Bus, Card, Figure, Plot, Span, Strip};
use soc::roles::Category;
use soc::{Board, Kind, Region};

pub fn render<M: Board>() -> String {
    let mut out = String::new();
    out.push_str(&super::head(""));
    out.push('\n');

    let _ = writeln!(out, "<div id=\"mc\" class=\"frag\">");
    let _ = writeln!(out, "  <div class=\"hd\">the SoC, in one table</div>");
    let _ = writeln!(out, "  <p class=\"note\">Start at the CPU and follow the bus to a region. A dashed device does not answer yet; the table below gives each address.</p>");
    let _ = writeln!(out, "  <div class=\"note\" style=\"margin-bottom:12px\">");
    let _ = writeln!(out, "    {}: {}", M::NAME, escape(M::DOC));
    let _ = writeln!(out, "  </div>");
    let _ = writeln!(
        out,
        "  <div class=\"note\">Region rights are requested policy, not evidence of installed hardware enforcement. Register access and bus behavior are separate.</div>"
    );
    let _ = writeln!(out, "  <div class=\"note\" style=\"margin-bottom:14px\">");
    let _ = writeln!(
        out,
        "    Generated from <span class=\"mono\">riscv/soc/src/machine.rs</span> by the"
    );
    let _ = writeln!(
        out,
        "    <span class=\"mono\">machine</span> crate. The same table produces the RTL bus"
    );
    let _ = writeln!(
        out,
        "    decode and the kernel's constants, so an address here is that address everywhere."
    );
    let _ = writeln!(out, "  </div>");
    out.push('\n');

    out.push_str(&diagram::<M>());
    out.push('\n');

    let _ = writeln!(out, "  <table>");
    let _ = writeln!(
        out,
        "    <tr><th>region</th><th>base</th><th>size</th><th>end</th><th>kind</th><th>requested rights</th><th>what</th></tr>"
    );
    for r in M::REGIONS {
        let _ = writeln!(
            out,
            "    <tr><td class=\"mono\">{}</td><td class=\"addr\">{}</td><td class=\"addr\">{}</td>\
             <td class=\"addr\">{}</td><td class=\"kind\">{}</td><td class=\"mono\">{}</td><td>{}</td></tr>",
            r.name(),
            hex32(r.base.word()),
            human_size(r.size),
            hex32(r.end().word()),
            r.kind.as_str(),
            r.rights.expect("region has no requested rights").as_str(),
            escape(r.doc)
        );
    }
    let _ = writeln!(out, "  </table>");

    let with_registers: Vec<&Region> = M::REGIONS
        .iter()
        .filter(|r| !r.registers.is_empty())
        .collect();
    if !with_registers.is_empty() {
        out.push('\n');
        let _ = writeln!(out, "  <div class=\"h2\">device registers</div>");
        for r in with_registers {
            let _ = writeln!(out, "  <table>");
            let _ = writeln!(
                out,
                "    <tr><th colspan=\"5\" class=\"mono\">{} <span class=\"note\">at {}</span></th></tr>",
                r.name(),
                hex32(r.base.word())
            );
            let _ = writeln!(
                out,
                "    <tr><th>offset</th><th>register</th><th>width</th><th>access</th><th>what</th></tr>"
            );
            for reg in r.registers {
                let _ = writeln!(
                    out,
                    "    <tr><td class=\"addr\">{}</td><td class=\"mono\">{}</td>\
                     <td class=\"mono\">{}</td><td class=\"mono\">{}</td><td>{}</td></tr>",
                    hex32(reg.offset),
                    reg.name,
                    reg.width,
                    reg.access.as_str(),
                    escape(reg.doc)
                );
            }
            let _ = writeln!(out, "  </table>");
        }
    }

    if !M::IRQS.is_empty() {
        out.push('\n');
        let _ = writeln!(out, "  <div class=\"h2\">interrupts</div>");
        let _ = writeln!(out, "  <table>");
        let _ = writeln!(
            out,
            "    <tr><th>source</th><th>code</th><th>what</th></tr>"
        );
        for irq in M::IRQS {
            let _ = writeln!(
                out,
                "    <tr><td class=\"mono\">{}</td><td class=\"addr\">{}</td><td>{}</td></tr>",
                irq.name,
                irq.code(),
                escape(irq.doc)
            );
        }
        let _ = writeln!(out, "  </table>");
    }

    let _ = writeln!(out, "</div>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_labels_region_rights_as_requests() {
        let output = render::<soc::Pocket>();
        assert!(output.contains("not evidence of installed hardware enforcement"));
        for region in soc::Pocket::REGIONS {
            assert!(output.contains(&format!(
                "<td class=\"kind\">{}</td><td class=\"mono\">{}</td>",
                region.kind.as_str(),
                region.rights.unwrap().as_str()
            )));
        }
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn human_size(size: u32) -> String {
    for (unit, div) in [("GiB", 1 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10)] {
        if size >= div && size.is_multiple_of(div) {
            return format!("{} {unit}", size / div);
        }
    }
    format!("{size} B")
}


/// The block diagram: one card per region hanging off the bus spine.
///
/// Every number in it comes from the table, so the picture cannot be a lie — and the
/// picture is the fastest way to see that a region has no device yet.
fn diagram<M: Board>() -> String {
    let mut out = String::new();
    for figure in figures::<M>() {
        out.push_str(&plot::svg(&figure));
    }
    out
}

/// The two pictures the machine page draws, as models: the bus, and where its regions sit.
pub fn figures<M: Board>() -> Vec<Figure> {
    let bus = Figure {
        title: "The bus, and what answers on it".to_string(),
        caption: "Every box is a region the decoder claims. A dashed card is a region with no \
                  device yet: the address decodes, and the access waits."
            .to_string(),
        plot: Plot::Bus(Bus {
            master: "CPU".to_string(),
            master_note: "bus master".to_string(),
            spine: "bus".to_string(),
            cards: M::REGIONS
                .iter()
                .map(|region| Card {
                    name: region.name().to_string(),
                    detail: format!(
                        "{} .. {}  ·  {}",
                        hex32(region.base.word()),
                        hex32(region.end().word()),
                        human_size(region.size)
                    ),
                    tag: region.kind.as_str().to_string(),
                    // Two kinds, two hues: memory and a register window are the only distinction
                    // the table makes, so it is the only one the picture makes.
                    category: match region.kind {
                        Kind::Ram => Category::Two,
                        Kind::Mmio => Category::One,
                    },
                    driver: region.device.map(str::to_string),
                })
                .collect(),
        }),
    };

    // Where those regions sit in the 32 bits: a card says what a thing is, the strip says where.
    let address = Figure {
        title: "The same regions in 4 GiB".to_string(),
        caption: String::new(),
        plot: Plot::Strip(Strip {
            from: 0,
            to: 4_294_967_296,
            spans: M::REGIONS
                .iter()
                .enumerate()
                .map(|(index, region)| Span {
                    name: region.name().to_string(),
                    at: u64::from(region.base.word()),
                    size: u64::from(region.size),
                    category: Category::nth(index),
                })
                .collect(),
        }),
    };

    vec![bus, address]
}
