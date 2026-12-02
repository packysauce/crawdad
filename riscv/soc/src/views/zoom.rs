//! The same machine at four zooms, for the README's map.
//!
//! Every pane is drawn from `machine.rs` — the address space, a region's registers, one register's
//! width, the bus's packed reply — so the page is a claim that the table survives being looked at
//! closely, not four drawings that happen to agree. The renderers are different on purpose: this
//! page is HTML, the README carries the same region table as markdown, `soc --json` carries it for
//! a webview, and the gpui window draws the first zoom live.

use std::fmt::Write as _;

use soc::report::size;
use soc::{bus_bits, Board, Machine, Region, DEVICE_OUT};

use super::hex32;

/// The address space, in the same 4 GiB the machine numbers.
const SPACE: f64 = 4_294_967_296.0;
/// The strip's height in the drawing, in user units.
const STRIP: f64 = 260.0;
/// So a 4 KiB device is still visible.
const MIN_TICK: f64 = 6.0;

pub fn render<M: Board>() -> String {
    let mut out = String::new();
    out.push_str(STYLE);
    out.push('\n');
    let _ = writeln!(out, "<div id=\"zm\">");
    let _ = writeln!(out, "  <div class=\"hd\">the same table, four zooms</div>");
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
        "  <div class=\"note\">0x0000_0000 to 0xFFFF_FFFF, the whole of {}. The strip is the \
         address space; each block is a region, positioned by its base and sized by its share of \
         4 GiB, with a floor so a 4 KiB device is not invisible.</div>",
        M::NAME
    );

    let _ = writeln!(out, "  <div class=\"split\">");
    let _ = writeln!(out, "    <div class=\"strip\">");
    let _ = writeln!(
        out,
        "      <svg viewBox=\"0 0 {} {STRIP}\" width=\"72\" height=\"{STRIP}\" role=\"img\" \
         aria-label=\"the address space, one block per region\" style=\"display:block\">",
        28
    );
    let _ = writeln!(
        out,
        "        <rect x=\"0\" y=\"0\" width=\"28\" height=\"{STRIP}\" fill=\"none\" \
         stroke=\"#d3d6dd\"/>"
    );
    for r in M::REGIONS {
        let top = (r.base.get() as f64 / SPACE * STRIP).min(STRIP - MIN_TICK);
        let height = ((r.size as f64 / SPACE) * STRIP).max(MIN_TICK);
        let fill = if r.device.is_some() { "#b4531f" } else { "#8a8f9a" };
        let _ = writeln!(
            out,
            "        <rect x=\"3\" y=\"{top:.1}\" width=\"22\" height=\"{height:.1}\" fill=\"{fill}\" \
             fill-opacity=\".75\" rx=\"1\"><title>{} at {}</title></rect>",
            r.name(),
            hex32(r.base.word())
        );
    }
    let _ = writeln!(out, "      </svg>");
    let _ = writeln!(out, "    </div>");
    let _ = writeln!(out, "    <table class=\"regions\">");
    let _ = writeln!(
        out,
        "      <tr><th>region</th><th>base</th><th>size</th><th>answers</th></tr>"
    );
    for r in M::REGIONS {
        let _ = writeln!(
            out,
            "      <tr><td class=\"mono\">{}</td><td class=\"addr\">{}</td><td class=\"addr\">{}</td>\
             <td class=\"mono dev\">{}</td></tr>",
            r.name(),
            hex32(r.base.word()),
            size(r.size),
            r.device.unwrap_or("—")
        );
    }
    let _ = writeln!(out, "    </table>");
    let _ = writeln!(out, "  </div>");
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
         style=\"max-width:680px;width:100%;border:1px solid #d3d6dd;border-radius:6px\">"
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

    let bar_width = 640.0;
    let _ = writeln!(
        out,
        "  <svg viewBox=\"0 0 {bar_width} 76\" width=\"100%\" role=\"img\" \
         aria-label=\"the register map of {}\" style=\"max-width:{bar_width}px;display:block;\
         font-family:ui-monospace,Menlo,monospace\">",
        r.name()
    );
    let _ = writeln!(
        out,
        "    <rect x=\"0\" y=\"18\" width=\"{bar_width}\" height=\"26\" fill=\"#f4f5f7\" \
         stroke=\"#d3d6dd\"/>"
    );
    for reg in r.registers {
        let x = reg.offset as f64 / span as f64 * bar_width;
        let w = ((reg.width as f64 / 8.0) / span as f64 * bar_width).max(3.0);
        let _ = writeln!(
            out,
            "    <rect x=\"{x:.1}\" y=\"18\" width=\"{w:.1}\" height=\"26\" fill=\"#b4531f\" \
             fill-opacity=\".7\"><title>{} at +{} ({} bits)</title></rect>",
            reg.name, reg.offset, reg.width
        );
        let _ = writeln!(
            out,
            "    <text x=\"{:.1}\" y=\"58\" font-size=\"9\" fill=\"#5b616e\">+{}</text>",
            x.max(0.0),
            reg.offset
        );
        let _ = writeln!(
            out,
            "    <text x=\"{:.1}\" y=\"12\" font-size=\"9\" fill=\"#16181d\">{}</text>",
            x.max(0.0),
            reg.name
        );
    }
    let _ = writeln!(out, "  </svg>");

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
        let regs = (reg.width / 32) as usize;
        let cell = 150.0;
        let _ = writeln!(
            out,
            "  <svg viewBox=\"0 0 {} 96\" width=\"100%\" role=\"img\" \
             aria-label=\"{} split into words\" style=\"max-width:{}px;display:block;\
             font-family:ui-monospace,Menlo,monospace\">",
            cell * regs as f64 + 40.0,
            reg.name,
            cell * regs as f64 + 40.0
        );
        for w in 0..regs {
            let x = w as f64 * cell + 10.0;
            let lo = w * 32;
            let hi = lo + 31;
            let _ = writeln!(
                out,
                "    <rect x=\"{x:.1}\" y=\"24\" width=\"{:.1}\" height=\"34\" fill=\"#f4f5f7\" \
                 stroke=\"#b4531f\"/>",
                cell - 20.0
            );
            let _ = writeln!(
                out,
                "    <text x=\"{x:.1}\" y=\"16\" font-size=\"9\" fill=\"#5b616e\">+{:#x} · bits {hi}:{lo}</text>",
                reg.offset + (w as u32) * 4
            );
            let _ = writeln!(
                out,
                "    <text x=\"{x:.1}\" y=\"46\" font-size=\"10\" fill=\"#16181d\">word {w}</text>",
            );
            let _ = writeln!(
                out,
                "    <text x=\"{:.1}\" y=\"80\" font-size=\"9\" fill=\"#5b616e\">byte 0 lowest</text>",
                x
            );
        }
        let _ = writeln!(out, "  </svg>");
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

const STYLE: &str = r#"<style>
  #zm { --F: var(--foreground, #16181d); --M: var(--muted-foreground, #5b616e);
        --A: var(--accent, #b4531f); --B: var(--border, #d3d6dd); }
  #zm { font-size: 13px; line-height: 1.5; color: var(--F); }
  #zm .hd { font-weight: 600; margin-bottom: 2px; }
  #zm .note { color: var(--M); font-size: 12px; }
  #zm .h2 { font-weight: 600; margin: 20px 0 2px; }
  #zm .mono, #zm .addr, #zm .dev { font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
                                  white-space: nowrap; }
  #zm .dev { color: var(--A); font-size: 11.5px; }
  #zm table { border-collapse: collapse; width: 100%; margin: 8px 0 14px; }
  #zm th { text-align: left; font-weight: 600; font-size: 11px; text-transform: uppercase;
           letter-spacing: .04em; color: var(--M); border-bottom: 1px solid var(--B);
           padding: 4px 12px 4px 0; }
  #zm td { border-bottom: 1px solid var(--B); padding: 5px 12px 5px 0; vertical-align: top; }
  #zm .split { display: flex; gap: 16px; align-items: flex-start; margin-top: 6px; }
  #zm .strip { flex: 0 0 auto; }
  #zm table.regions { margin-top: 0; }
</style>"#;

#[cfg(test)]
mod tests {
    use super::*;
    use soc::machine::Pocket;

    /// The page renders for a machine, and the strip has one block per region — a pane that
    /// silently drops a region is worse than no pane.
    #[test]
    fn every_region_is_on_the_strip() {
        let page = render::<Pocket>();
        assert_eq!(
            page.matches("<rect x=\"3\"").count(),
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
