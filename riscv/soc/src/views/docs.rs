//! The human view: the map as a page, in the same shape as the other `docs/` explainers.

use std::fmt::Write as _;

use crate::views::hex32;
use soc::{Layout, Region};

pub fn render<M: Layout>() -> String {
    let mut out = String::new();
    out.push_str(STYLE);
    out.push('\n');

    let _ = writeln!(out, "<div id=\"mc\">");
    let _ = writeln!(out, "  <div class=\"hd\">the SoC, in one table</div>");
    let _ = writeln!(out, "  <div class=\"note\" style=\"margin-bottom:12px\">");
    let _ = writeln!(out, "    {}: {}", M::NAME, escape(M::DOC));
    let _ = writeln!(out, "  </div>");
    let _ = writeln!(out, "  <div class=\"note\" style=\"margin-bottom:14px\">");
    let _ = writeln!(
        out,
        "    Generated from <span class=\"mono\">riscv/soc/src/spec.rs</span> by the"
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
        "    <tr><th>region</th><th>base</th><th>size</th><th>end</th><th>kind</th><th>what</th></tr>"
    );
    for r in M::REGIONS {
        let _ = writeln!(
            out,
            "    <tr><td class=\"mono\">{}</td><td class=\"addr\">{}</td><td class=\"addr\">{}</td>\
             <td class=\"addr\">{}</td><td class=\"kind\">{}</td><td>{}</td></tr>",
            r.name(),
            hex32(r.base.word()),
            human_size(r.size),
            hex32(r.end().word()),
            r.kind.as_str(),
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
                irq.code,
                escape(irq.doc)
            );
        }
        let _ = writeln!(out, "  </table>");
    }

    let _ = writeln!(out, "</div>");
    out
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

const STYLE: &str = "<style>
  #mc { --F: var(--foreground, #16181d); --M: var(--muted-foreground, #5b616e);
        --A: var(--accent, #b4531f); --B: var(--border, #d3d6dd); }
  #mc { font-size: 13px; line-height: 1.5; color: var(--F); }
  #mc .hd { font-weight: 600; margin-bottom: 2px; }
  #mc .note { color: var(--M); font-size: 12px; }
  #mc .mono, #mc .addr { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
  #mc table { border-collapse: collapse; width: 100%; margin: 8px 0 16px; }
  #mc th { text-align: left; font-weight: 600; font-size: 11px; text-transform: uppercase;
           letter-spacing: .04em; color: var(--M); border-bottom: 1px solid var(--B);
           padding: 4px 12px 4px 0; }
  #mc td { border-bottom: 1px solid var(--B); padding: 5px 12px 5px 0; vertical-align: top; }
  #mc td.addr { white-space: nowrap; }
  #mc .kind { color: var(--A); font-family: ui-monospace, Menlo, monospace; font-size: 11px; }
  #mc .h2 { font-weight: 600; margin: 18px 0 2px; }
</style>";

/// The block diagram: one card per region hanging off the bus spine.
///
/// Every number in it comes from the table, so the picture cannot be a lie — and the
/// picture is the fastest way to see that a region has no device yet.
fn diagram<M: Layout>() -> String {
    use std::fmt::Write as _;

    let rows = M::REGIONS.len();
    let row_h: i32 = 46;
    let top: i32 = 72;
    let height = top + rows as i32 * row_h + 34;
    let spine_x = 150;
    let card_x = 196;
    let card_w = 508;

    let mut out = String::new();
    let _ = writeln!(
        out,
        "  <svg viewBox=\"0 0 720 {height}\" width=\"100%\" role=\"img\" \
         aria-label=\"block diagram of the SoC\" \
         style=\"font-family: ui-monospace, SFMono-Regular, Menlo, monospace; max-width: 720px; display: block\">"
    );
    let _ = writeln!(out, "    <rect width=\"720\" height=\"{height}\" rx=\"4\" fill=\"#f4f5f7\" stroke=\"#d3d6dd\"/>");

    // the master
    let master_y = top + (rows as i32 - 1) * row_h / 2;
    let _ = writeln!(out, "    <rect x=\"14\" y=\"{master_y}\" width=\"104\" height=\"46\" rx=\"3\" fill=\"#ffffff\" stroke=\"#5b616e\"/>");
    let _ = writeln!(out, "    <text x=\"66\" y=\"{}\" text-anchor=\"middle\" font-size=\"13\" font-weight=\"600\" fill=\"#16181d\">CPU</text>", master_y + 19);
    let _ = writeln!(out, "    <text x=\"66\" y=\"{}\" text-anchor=\"middle\" font-size=\"9\" fill=\"#5b616e\">bus master</text>", master_y + 32);
    let _ = writeln!(
        out,
        "    <line x1=\"118\" y1=\"{}\" x2=\"{spine_x}\" y2=\"{}\" stroke=\"#5b616e\"/>",
        master_y + 23,
        master_y + 23
    );

    // the spine
    let spine_top = top - 10;
    let spine_bottom = top + rows as i32 * row_h - 12;
    let _ = writeln!(out, "    <rect x=\"{spine_x}\" y=\"{spine_top}\" width=\"8\" height=\"{}\" rx=\"2\" fill=\"#d3d6dd\" stroke=\"#b4531f\" stroke-opacity=\".35\"/>", spine_bottom - spine_top);
    let _ = writeln!(out, "    <text x=\"{}\" y=\"{}\" font-size=\"9\" fill=\"#5b616e\" transform=\"rotate(-90 {} {})\" text-anchor=\"middle\">bus</text>", spine_x + 4, spine_top - 6, spine_x + 4, spine_top - 6);

    for (i, r) in M::REGIONS.iter().enumerate() {
        let y = top + i as i32 * row_h;
        let mid = y + 17;
        let live = r.device.is_some();
        let (stroke, dash, dot) = if live {
            ("#b4531f", "", "#b4531f")
        } else {
            ("#9aa2b1", " stroke-dasharray=\"4 3\"", "#ffffff")
        };

        let _ = writeln!(out, "    <line x1=\"{}\" y1=\"{mid}\" x2=\"{card_x}\" y2=\"{mid}\" stroke=\"{stroke}\" stroke-opacity=\".6\"/>", spine_x + 8);
        let _ = writeln!(
            out,
            "    <circle cx=\"{}\" cy=\"{mid}\" r=\"3\" fill=\"{dot}\" stroke=\"{stroke}\"/>",
            spine_x + 4
        );
        let _ = writeln!(out, "    <rect x=\"{card_x}\" y=\"{y}\" width=\"{card_w}\" height=\"34\" rx=\"3\" fill=\"#ffffff\" stroke=\"{stroke}\"{dash}/>");
        let _ = writeln!(out, "    <text x=\"{}\" y=\"{}\" font-size=\"12\" font-weight=\"600\" fill=\"#16181d\">{}</text>", card_x + 12, y + 15, r.name());
        let _ = writeln!(
            out,
            "    <text x=\"{}\" y=\"{}\" font-size=\"10\" fill=\"#5b616e\">{} .. {}  ·  {}</text>",
            card_x + 12,
            y + 27,
            hex32(r.base.word()),
            hex32(r.end().word()),
            human_size(r.size)
        );
        let right = match r.device {
            Some(d) => d.to_string(),
            None => "no device yet".to_string(),
        };
        let _ = writeln!(
            out,
            "    <text x=\"{}\" y=\"{}\" text-anchor=\"end\" font-size=\"10\" fill=\"{}\">{}</text>",
            card_x + card_w - 12,
            y + 27,
            if live { "#b4531f" } else { "#5b616e" },
            right
        );
        let _ = writeln!(
            out,
            "    <text x=\"{}\" y=\"{}\" text-anchor=\"end\" font-size=\"10\" fill=\"#5b616e\">{}</text>",
            card_x + card_w - 12,
            y + 15,
            r.kind.as_str()
        );
    }

    // Where the regions sit in 4 GiB. The three device pages land within a few pixels of
    // each other, so nearby ticks are merged into one label rather than drawn on top.
    let axis_y = top + rows as i32 * row_h + 10;
    let x0 = 20.0;
    let x1 = 700.0;
    let span = x1 - x0;
    let at = |base: u32| x0 + span * (base as f64 / 4_294_967_296.0);

    let _ = writeln!(
        out,
        "    <line x1=\"{x0}\" y1=\"{axis_y}\" x2=\"{x1}\" y2=\"{axis_y}\" stroke=\"#d3d6dd\"/>"
    );
    for r in M::REGIONS {
        let x = at(r.base.word());
        let w = (span * (r.size as f64 / 4_294_967_296.0)).max(2.0);
        let _ = writeln!(
            out,
            "    <rect x=\"{x:.2}\" y=\"{}\" width=\"{w:.2}\" height=\"5\" fill=\"#b4531f\" fill-opacity=\"{}\"/>",
            axis_y - 2,
            if r.device.is_some() { "0.85" } else { "0.3" }
        );
    }
    // one tick per cluster, labelled with every region that lands on it
    let mut cluster: Vec<(f64, Vec<String>)> = Vec::new();
    for r in M::REGIONS {
        let x = at(r.base.word());
        match cluster.last_mut() {
            Some((last, names)) if (x - *last).abs() < 96.0 => names.push(r.name()),
            _ => cluster.push((x, vec![r.name()])),
        }
    }
    for (x, names) in &cluster {
        let _ = writeln!(out, "    <line x1=\"{x:.2}\" y1=\"{}\" x2=\"{x:.2}\" y2=\"{}\" stroke=\"#b4531f\" stroke-opacity=\".55\"/>", axis_y - 6, axis_y + 4);
        let anchor = if *x > x1 - 90.0 {
            "end"
        } else if *x < x0 + 60.0 {
            "start"
        } else {
            "middle"
        };
        let _ = writeln!(
            out,
            "    <text x=\"{x:.2}\" y=\"{}\" text-anchor=\"{anchor}\" font-size=\"9\" fill=\"#5b616e\">{}</text>",
            axis_y + 14,
            names.join(" / ")
        );
    }
    let _ = writeln!(out, "  </svg>");
    let _ = writeln!(
        out,
        "  <div class=\"note\" style=\"margin:6px 0 14px\">Every box above is a region the decoder \
         claims; the strip places them in the 32-bit address space. A dashed box is a region with \
         no device yet — the address decodes, and the access waits.</div>"
    );
    out
}
