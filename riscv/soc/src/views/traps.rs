//! The trap path, as a thing you can poke.
//!
//! Seven ways for an instruction to become a trap, and one frame for all of them. Pick a cause and
//! the page shows what the machine writes: `mcause`, `mepc`, `mtval`, the two `mstatus` bits, and
//! where the program counter goes. Nothing here is a copy of the RTL — the cause numbers are
//! checked against `isa::Trap::cause()` by a test below, so the page and the simulator cannot
//! drift apart.

use std::fmt::Write as _;

/// One way to trap. `raised_by` is the sentence a reader needs; `tval` says what `mtval` holds,
/// because "the offending value" is not always the same value.
struct Cause {
    name: &'static str,
    code: u32,
    raised_by: &'static str,
    tval: &'static str,
    /// The pc the frame records, in words: the instruction that did not complete, or — for an
    /// interrupt, which lands between two instructions — the one that has not run yet.
    mepc: &'static str,
    interrupt: bool,
}

const CAUSES: &[Cause] = &[
    Cause {
        name: "instruction address misaligned",
        code: 0,
        raised_by: "a jump or return to an address that is not a multiple of four",
        tval: "the target that was asked for",
        mepc: "the jump that asked",
        interrupt: false,
    },
    Cause {
        name: "illegal instruction",
        code: 2,
        raised_by: "a word the table does not decode — and `M` and `A`, which this core decodes \
                    and does not implement, because a silent retire is worse than a trap",
        tval: "the instruction word",
        mepc: "the word that could not run",
        interrupt: false,
    },
    Cause {
        name: "breakpoint",
        code: 3,
        raised_by: "`ebreak`",
        tval: "zero",
        mepc: "the `ebreak`",
        interrupt: false,
    },
    Cause {
        name: "load address misaligned",
        code: 4,
        raised_by: "`lh` or `lw` at an address its width cannot start on",
        tval: "the address",
        mepc: "the load",
        interrupt: false,
    },
    Cause {
        name: "store address misaligned",
        code: 6,
        raised_by: "`sh` or `sw` at an address its width cannot start on",
        tval: "the address",
        mepc: "the store",
        interrupt: false,
    },
    Cause {
        name: "environment call",
        code: 11,
        raised_by: "`ecall` — how a program asks the kernel for something",
        tval: "zero",
        mepc: "the `ecall`",
        interrupt: false,
    },
    Cause {
        name: "machine timer interrupt",
        code: 0x8000_0007,
        raised_by: "the timer's level, taken between two instructions",
        tval: "zero",
        mepc: "the instruction that has not run yet",
        interrupt: true,
    },
];

pub fn render() -> String {
    let mut out = String::new();
    out.push_str(STYLE);
    out.push('\n');
    let _ = writeln!(out, "<div id=\"tp\">");
    let _ = writeln!(out, "  <div class=\"hd\">one frame, seven ways in</div>");
    let _ = writeln!(out, "  <div class=\"note\" style=\"margin-bottom:12px\">");
    let _ = writeln!(
        out,
        "    A trap is the core being made to stop mid-stream and jump somewhere else. It answers \
         three questions — where was I, why, and where do I go — and every cause below writes the \
         same four things."
    );
    let _ = writeln!(out, "  </div>");

    // The causes, as buttons.
    let _ = writeln!(out, "  <div class=\"causes\">");
    for (i, c) in CAUSES.iter().enumerate() {
        let _ = writeln!(
            out,
            "    <button class=\"cause\" data-i=\"{i}\">{}</button>",
            c.name
        );
    }
    let _ = writeln!(out, "  </div>");

    // What the chosen cause is, then the frame it fills.
    let _ = writeln!(out, "  <div class=\"why\" id=\"v-why\"></div>");
    let _ = writeln!(out, "  <div class=\"frame\">");
    for (label, hint) in [
        ("mcause", "what happened; the top bit means interrupt"),
        ("mepc", "where it happened"),
        ("mtval", "the offending value, if there is one"),
        ("mstatus", "the enable is remembered and closed"),
        ("pc", "where the program goes next"),
    ] {
        let _ = writeln!(
            out,
            "    <div class=\"row\"><span class=\"mono key\">{label}</span>\
             <span class=\"mono val\" id=\"v-{label}\">—</span>\
             <span class=\"note\">{hint}</span></div>"
        );
    }
    let _ = writeln!(out, "  </div>");

    let _ = writeln!(out, "  <div class=\"note\" style=\"margin:14px 0 4px\">");
    let _ = writeln!(
        out,
        "    And the way back: <span class=\"mono\">mret</span> is the exact inverse — the saved \
         enable is restored, and the saved one is left set so a second interrupt behaves like the \
         first."
    );
    let _ = writeln!(out, "  </div>");

    // The data the script reads, emitted rather than typed into the script.
    let _ = writeln!(out, "  <script>");
    let _ = writeln!(out, "  (function () {{");
    let _ = writeln!(out, "    var causes = [");
    for c in CAUSES {
        let _ = writeln!(
            out,
            "      {{ name: \"{}\", code: {}, why: \"{}\", tval: \"{}\", mepc: \"{}\", intr: {} }},",
            c.name, c.code, c.raised_by, c.tval, c.mepc, c.interrupt
        );
    }
    let _ = writeln!(out, "    ];");
    let _ = writeln!(
        out,
        r##"    var root = document.getElementById("tp");
        if (!root) return;
        var buttons = root.querySelectorAll("button.cause");
        function hex(v) {{ return "0x" + v.toString(16).padStart(8, "0"); }}
        function show(i) {{
          var c = causes[i];
          buttons.forEach(function (b, j) {{ b.className = "cause" + (j === i ? " on" : ""); }});
          root.querySelector("#v-why").textContent = "raised by " + c.why;
          root.querySelector("#v-mcause").textContent = hex(c.code);
          root.querySelector("#v-mepc").textContent = "← " + c.mepc;
          root.querySelector("#v-mtval").textContent = "← " + c.tval;
          root.querySelector("#v-mstatus").textContent = c.intr
            ? "MIE→MPIE, MIE←0  (an interrupt, so the level is masked until mret)"
            : "MIE→MPIE, MIE←0, MPP←11";
          root.querySelector("#v-pc").textContent = "← mtvec & ~3";
        }}
        buttons.forEach(function (b, i) {{ b.addEventListener("click", function () {{ show(i); }}); }});
        show(0);
      }})();"##
    );
    let _ = writeln!(out, "  </script>");
    let _ = writeln!(out, "</div>");
    out
}

const STYLE: &str = r#"<style>
  #tp { --F: var(--foreground, #16181d); --M: var(--muted-foreground, #5b616e);
        --A: var(--accent, #b4531f); --B: var(--border, #d3d6dd); --C: var(--card, #f4f5f7); }
  #tp { font-size: 13px; line-height: 1.5; color: var(--F); }
  #tp .hd { font-weight: 600; margin-bottom: 2px; }
  #tp .note { color: var(--M); font-size: 12px; }
  #tp .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
  #tp .causes { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 14px; }
  #tp button.cause { font: 12px ui-monospace, Menlo, monospace; padding: 5px 10px;
                     border-radius: 4px; border: 1px solid var(--B); background: var(--C);
                     color: var(--F); cursor: pointer; }
  #tp button.cause:hover { border-color: var(--A); }
  #tp button.cause.on { border-color: var(--A); color: var(--A); }
  #tp .why { color: var(--M); font-size: 12.5px; padding: 0 0 8px 2px; }
  #tp .frame { border: 1px solid var(--B); border-radius: 6px; padding: 10px 12px; }
  #tp .row { display: flex; gap: 12px; align-items: baseline; padding: 3px 0; }
  #tp .key { width: 64px; font-weight: 600; }
  #tp .val { width: 300px; color: var(--A); }
</style>"#;

#[cfg(test)]
mod tests {
    use super::*;
    use isa::{Addr, Interrupt, Trap};

    /// Every cause on the page is the cause the simulator raises. This is the only thing keeping
    /// a hand-written table honest, and it is why the numbers are not typed into the HTML.
    #[test]
    fn the_page_agrees_with_the_traps() {
        let addr = Addr(0x1000);
        let cases: &[(&str, Trap)] = &[
            ("instruction address misaligned", Trap::InstructionMisaligned(addr)),
            ("illegal instruction", Trap::Illegal(0)),
            ("breakpoint", Trap::Ebreak),
            ("load address misaligned", Trap::LoadMisaligned(addr)),
            ("store address misaligned", Trap::StoreMisaligned(addr)),
            ("environment call", Trap::Ecall),
            (
                "machine timer interrupt",
                Trap::Interrupt(Interrupt::MachineTimer),
            ),
        ];
        assert_eq!(cases.len(), CAUSES.len(), "a cause is missing from one side");
        for (name, trap) in cases {
            let listed = CAUSES
                .iter()
                .find(|c| c.name == *name)
                .unwrap_or_else(|| panic!("{name} is not on the page"));
            assert_eq!(
                listed.code,
                trap.cause(),
                "{name} says {:#x} on the page and {:#x} in the simulator",
                listed.code,
                trap.cause()
            );
        }
    }

    /// An interrupt sets the top bit of `mcause`; nothing else does. The page's prose depends on
    /// that being true.
    #[test]
    fn only_the_interrupt_has_the_top_bit() {
        for c in CAUSES {
            assert_eq!(c.code >> 31 == 1, c.interrupt, "{}", c.name);
        }
    }
}
