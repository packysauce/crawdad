//! The same machine at four zooms, for the README's map.
//!
//! Every pane is drawn from `machine.rs` — the address space, a region's registers, one register's
//! width, the bus's packed reply — so the page is a claim that the table survives being looked at
//! closely, not four drawings that happen to agree. The renderers are different on purpose: this
//! page is HTML, the README carries the same region table as markdown, `soc --json` carries it for
//! a webview, and the gpui window draws the first zoom live.

use std::fmt::Write as _;

use soc::plot::{self, Bitfield, Field, Figure, Plot, Span, Strip};
use soc::report::size;
use soc::roles::Category;
use soc::{bus_bits, Board, Kind, Machine, Region, DEVICE_OUT};

use super::hex32;

pub fn render<M: Board>() -> String {
    let mut out = String::new();
    // A fragment is opened on its own as often as it is embedded, so it carries the palette it
    // draws with: the same `:root` the webview emits, then the picture's rules, then its own.
    out.push_str(&super::head(EXTRA));
    let _ = writeln!(out, "<div id=\"zm\" class=\"frag\">");
    let _ = writeln!(out, "  <div class=\"hd\">the same table, four zooms</div>");
    let _ = writeln!(out, "  <p class=\"note\">Begin with the full address space, then follow one region down to a register and the reply on the bus.</p>");
    let _ = writeln!(out, "  <div class=\"note\" style=\"margin-bottom:14px\">");
    let _ = writeln!(
        out,
        "    Every pane below is generated from <span class=\"mono\">machine.rs</span>. The address \
         in the first is the same value as the register offset in the second and the bit range in \
         the fourth — that is what \"one table, many views\" has to mean to be worth saying."
    );
    let _ = writeln!(out, "  </div>");

    out.push_str(&space::<M>());
    out.push_str(&region::<M>());
    out.push_str(&register::<M>());
    out.push_str(&wire::<M>());

    let _ = writeln!(out, "</div>");
    out
}

/// Zoom 1: the whole address space, every region where it lives.
fn space<M: Board>() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "  <div class=\"h2\">zoom 1 — the machine</div>");
    let _ = writeln!(
        out,
        "  <div class=\"note\">0x0000_0000 to 0xFFFF_FFFF, the whole of {}.</div>",
        M::NAME
    );

    // One strip, the same model the machine page draws: a region is a span of the address space,
    // and its kind is what colours it. No second idiom for the same table.
    let figure = Figure {
        title: format!("{} in 4 GiB", M::NAME),
        caption: "Each block is a region, positioned by its base and sized by its share of the \
                  address space; a 4 KiB device is floored so it stays visible."
            .to_string(),
        plot: Plot::Strip(Strip {
            from: 0,
            to: 4_294_967_296,
            spans: M::REGIONS
                .iter()
                .map(|region| Span {
                    name: region.name().to_string(),
                    at: u64::from(region.base.word()),
                    size: u64::from(region.size),
                    category: match region.kind {
                        Kind::Ram => Category::Two,
                        Kind::Mmio => Category::One,
                    },
                })
                .collect(),
        }),
    };
    out.push_str(&plot::svg(&figure));

    let _ = writeln!(out, "  <table class=\"regions\">");
    let _ = writeln!(
        out,
        "    <tr><th>region</th><th>base</th><th>size</th><th>answers</th></tr>"
    );
    for r in M::REGIONS {
        let _ = writeln!(
            out,
            "    <tr><td class=\"mono\">{}</td><td class=\"addr\">{}</td><td class=\"addr\">{}</td>\
             <td class=\"mono dev\">{}</td></tr>",
            r.name(),
            hex32(r.base.word()),
            size(r.size),
            r.device.unwrap_or("—")
        );
    }
    let _ = writeln!(out, "  </table>");
    let _ = writeln!(out, "  <div class=\"note\" style=\"margin-bottom:4px\">");
    let _ = writeln!(
        out,
        "    The same zoom, painted by a second renderer: the gpui window, captured headlessly by \
         its screenshot test. Different code, different toolkit, the same table."
    );
    let _ = writeln!(out, "  </div>");
    let _ = writeln!(
        out,
        "  <img src=\"images/machine-view.png\" alt=\"the machine view drawn by the gpui window\" \
         style=\"max-width:680px;width:100%;border:1px solid var(--border);border-radius:6px\">"
    );
    out
}

/// Zoom 2: one region, and the registers inside it.
fn region<M: Board>() -> String {
    // The widest register map in the table, so the pane is not empty on a machine with none.
    let r = M::REGIONS
        .iter()
        .max_by_key(|r| r.registers.len())
        .unwrap_or(&M::REGIONS[0]);

    // The registers live in the first page, so that is what is drawn: a 4 KiB region scaled to
    // 640 px makes every one of them a hairline.
    let span = r.size.min(64).max(1);

    let mut out = String::new();
    let _ = writeln!(
        out,
        "  <div class=\"h2\">zoom 2 — a region: <span class=\"mono\">{}</span></div>",
        r.name()
    );
    let _ = writeln!(
        out,
        "  <div class=\"note\">{} — {} at {}, {}. The bar is the first {}, where the registers \
         are; a register's offset is measured from the region's base, which is why a device never \
         has to know where it lives.</div>",
        escape(r.doc),
        size(r.size),
        hex32(r.base.word()),
        r.kind.as_str(),
        size(span)
    );

    let figure = Figure {
        title: format!("{} — the first {}", r.name(), size(span)),
        caption: String::new(),
        plot: Plot::Strip(Strip {
            from: 0,
            to: u64::from(span),
            spans: r
                .registers
                .iter()
                .enumerate()
                .map(|(index, reg)| Span {
                    name: reg.name.to_string(),
                    at: u64::from(reg.offset),
                    size: (u64::from(reg.width) / 8).max(1),
                    category: Category::nth(index),
                })
                .collect(),
        }),
    };
    out.push_str(&plot::svg(&figure));

    let _ = writeln!(out, "  <table>");
    let _ = writeln!(
        out,
        "    <tr><th>register</th><th>offset</th><th>width</th><th>access</th><th>what</th></tr>"
    );
    for reg in r.registers {
        let _ = writeln!(
            out,
            "    <tr><td class=\"mono\">{}</td><td class=\"addr\">+{:#x}</td><td class=\"addr\">{} bit</td>\
             <td class=\"mono dev\">{}</td><td>{}</td></tr>",
            reg.name,
            reg.offset,
            reg.width,
            reg.access.as_str(),
            escape(reg.doc)
        );
    }
    let _ = writeln!(out, "  </table>");
    out
}

/// Zoom 3: one register, down to the words it is read as.
fn register<M: Board>() -> String {
    // The widest one: anything that is not a single word has an order worth drawing.
    let r: &Region = M::REGIONS
        .iter()
        .find(|r| r.registers.iter().any(|g| g.width > 32))
        .unwrap_or(&M::REGIONS[0]);
    let reg = r
        .registers
        .iter()
        .find(|g| g.width > 32)
        .or_else(|| r.registers.first());

    let mut out = String::new();
    let Some(reg) = reg else {
        let _ = writeln!(out, "  <div class=\"h2\">zoom 3 — a register</div>");
        return out;
    };

    let _ = writeln!(
        out,
        "  <div class=\"h2\">zoom 3 — a register: <span class=\"mono\">{}.{}</span></div>",
        r.name(), reg.name
    );
    let half = reg.width > 32;
    let order = if half {
        "It is read as two words, low half first — writing them out of order is the bug this pane \
         exists to make obvious."
    } else {
        "It fits in one bus word and needs no order."
    };
    let _ = writeln!(
        out,
        "  <div class=\"note\">{} bits at +{:#x}. {}</div>",
        reg.width, reg.offset, order
    );

    if half {
        // The two halves are fields of one register, so the picture is the register: high half on
        // the left, the word each half is read as underneath it.
        let words = u32::from(reg.width) / 32;
        let offset = |word: u32| reg.offset + word * 4;
        let figure = Figure {
            title: format!("{}.{}", r.name(), reg.name),
            caption: order.to_string(),
            plot: Plot::Bitfield(Bitfield {
                width: reg.width as u16,
                fields: (0..words)
                    .rev()
                    .map(|word: u32| Field {
                        name: format!("word {word} · +{:#x}", offset(word)),
                        hi: (word * 32 + 31) as u16,
                        lo: (word * 32) as u16,
                        category: Category::nth(word as usize),
                    })
                    .collect(),
            }),
        };
        out.push_str(&plot::svg(&figure));
    }
    out
}

/// Zoom 4: the wire a device answers on, in bits.
fn wire<M: Machine>() -> String {
    let total = bus_bits(M::BUS);
    let mut out = String::new();
    let _ = writeln!(out, "  <div class=\"h2\">zoom 4 — the wire</div>");
    let _ = writeln!(
        out,
        "  <div class=\"note\">Every device returns the same struct, {} bits packed in this order. \
         The bench's offsets come from this list, so a field cannot sit in one place on the wire \
         and another in the test.</div>",
        total
    );
    out.push_str(&plot::svg(&soc::figures::device_out(M::BUS)));
    let _ = writeln!(out, "  <table>");
    let _ = writeln!(out, "    <tr><th>field</th><th>bits</th><th>width</th><th>what</th></tr>");
    let mut offset = total;
    for f in DEVICE_OUT {
        let hi = offset - 1;
        let lo = offset - f.repr.bits(M::BUS);
        let _ = writeln!(
            out,
            "    <tr><td class=\"mono\">{}</td><td class=\"addr\">[{hi}:{lo}]</td>\
             <td class=\"addr\">{} bit</td><td>{}</td></tr>",
            f.name,
            f.repr.bits(M::BUS),
            f.repr.note()
        );
        offset = lo;
    }
    let _ = writeln!(out, "  </table>");
    out
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

const EXTRA: &str = r#"
  #zm .h2 { margin-top: 20px; }
  #zm .mono, #zm .addr, #zm .dev { white-space: nowrap; }
  #zm .dev { color: var(--accent); font-size: 11.5px; }
  #zm table { margin: 8px 0 14px; }
  #zm table.regions { margin-top: 0; }
"#;
#[cfg(test)]
mod tests {
    use super::*;
    use soc::machine::Pocket;

    /// The page renders for a machine, and the strip has one block per region — a pane that
    /// silently drops a region is worse than no pane.
    #[test]
    fn every_region_is_on_the_strip() {
        let page = render::<Pocket>();
        // The first figure is the address space; the panes after it are regions and registers.
        let first = page
            .split_once("<figure")
            .and_then(|(_, rest)| rest.split_once("</figure>"))
            .map(|(figure, _)| figure)
            .expect("the page draws a strip");
        assert_eq!(
            first.matches("class=\"plot-cell cat-").count(),
            Pocket::REGIONS.len(),
            "the strip must have one block per region"
        );
        for r in Pocket::REGIONS {
            assert!(page.contains(&r.name()), "{} is missing from the page", r.name());
        }
    }

    /// And the wire table is the wire: one row per field, in the order the struct packs them.
    #[test]
    fn the_wire_is_the_packed_struct() {
        let page = render::<Pocket>();
        let mut offset = bus_bits(Pocket::BUS);
        for f in DEVICE_OUT {
            let hi = offset - 1;
            let lo = offset - f.repr.bits(Pocket::BUS);
            assert!(
                page.contains(&format!("[{hi}:{lo}]")),
                "{} at [{hi}:{lo}] is missing",
                f.name
            );
            offset = lo;
        }
    }
}
