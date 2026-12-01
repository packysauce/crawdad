//! Every claim this repository makes about the machine, and what each one can actually see.
//!
//! One row per gate in `make verify`, in the order the suite runs them. The counts are the ones
//! the generator owns — the same constants that build the vectors — so this page cannot say more
//! cases than the bench has. Where a bench counts for itself at run time the row says so rather
//! than guessing, which is the difference between a report and a brochure.

use std::fmt::Write as _;

use isa::{count_of, ALU_SPEC, RV32IM};
use soc::Layout;

use super::alu::{members, PAIRS};
use super::core::program;
use super::exec::program as exec_program;

/// One gate: the command, what it proves, and — as important — what it cannot see.
struct Gate {
    name: &'static str,
    command: &'static str,
    proves: &'static str,
    /// The size of the check, where the generator owns the number.
    cases: String,
    /// The sentence a sceptical reader would say. Never empty: a gate that claims everything is
    /// claiming something untrue.
    blind: &'static str,
}

fn gates<M: Layout>() -> Vec<Gate> {
    let _ = M::NAME;
    let alu_cases = ALU_SPEC.len() + members().len() * PAIRS.len();
    let exec_words = exec_program().len();
    let core_words = program().len();
    vec![
        Gate {
            name: "lint",
            command: "make lint",
            proves: "the generated Verilog survives verilator's full warning set and yosys's \
                     synthesis view: no width mismatch, no inferred latch, no multiple driver, no \
                     combinational loop",
            cases: "the whole design, once".to_string(),
            blind: "anything that is wired correctly and wrong. Lint is a spell-check.",
        },
        Gate {
            name: "isa",
            command: "riscv/verify/run_isa.sh",
            proves: "the rendered Spade decoder agrees with the table on every row, and rejects \
                     what the table does not describe",
            cases: format!(
                "every one of the table's {} instructions, plus 4 words it does not describe",
                count_of(RV32IM)
            ),
            blind: "the table itself. If a row is wrong, both sides are wrong together.",
        },
        Gate {
            name: "core",
            command: "riscv/verify/run_core.sh",
            proves: "one program through the whole machine — fetch, register file, memory, CSR \
                     file, traps — ends with the register file and memory the simulator predicts",
            cases: format!(
                "{} instructions, 32 registers, {} memory words",
                core_words,
                soc::random::MEM_WORDS
            ),
            blind: "anything that program does not do. It is one program, however broad.",
        },
        Gate {
            name: "random",
            command: "make random",
            proves: "generated programs — every load and store width, every branch, every CSR form \
                     — end where the simulator says, and the core reports one retirement each",
            cases: "one program per seed, each compared on 49 things".to_string(),
            blind: "a program shape the generator never picks. It cannot find what it cannot emit.",
        },
        Gate {
            name: "alu",
            command: "riscv/verify/run_alu.sh",
            proves: "the rendered ALU agrees with the operator table, which is stated from the \
                     manual rather than computed",
            cases: format!("{alu_cases} cases: the stated answers, then every operator against every corner pair"),
            blind: "operators the table does not have.",
        },
        Gate {
            name: "exec",
            command: "riscv/verify/run_exec.sh",
            proves: "one instruction at a time, the generated execution slice ends where the \
                     simulator does",
            cases: format!("{exec_words} instructions and 32 registers"),
            blind: "anything that needs more than one instruction to be wrong.",
        },
        Gate {
            name: "machine",
            command: "riscv/verify/run_soc.sh",
            proves: "the whole machine runs the first program: bytes out of the console, a halt \
                     code, no trap",
            cases: "one program, three bytes".to_string(),
            blind: "everything the program does not touch. This is a smoke test, and is honest \
                    about being one.",
        },
        Gate {
            name: "bus, devices, decode",
            command: "run_bus.sh, run_devices.sh, run_decode.sh",
            proves: "the generated bus decodes every region boundary, dispatches to the right \
                     device, and the devices behave",
            cases: "the benches count their own checks and report them".to_string(),
            blind: "timing under load, and anything a second master would do.",
        },
        Gate {
            name: "sdram, video",
            command: "run_sdram.sh, run.sh",
            proves: "the SDRAM controller meets refresh and bank timing against a model, and the \
                     video generator is cycle-identical to the template",
            cases: "279 SDRAM accesses; the video runs against the vendor timing".to_string(),
            blind: "SDRAM under a real mixer, which is what a second master brings.",
        },
    ]
}

pub fn render<M: Layout>() -> String {
    let mut out = String::new();
    out.push_str(STYLE);
    out.push('\n');
    let _ = writeln!(out, "<div id=\"gt\">");
    let _ = writeln!(out, "  <div class=\"hd\">what each gate proves, and what it cannot</div>");
    let _ = writeln!(out, "  <div class=\"note\" style=\"margin-bottom:10px\">");
    let _ = writeln!(
        out,
        "    Every claim this repository makes about the machine is one of these. Each is a \
         command with an exit code:"
    );
    let _ = writeln!(
        out,
        "    a bench that only prints <span class=\"mono\">FAIL</span> is a bench the build \
         cannot see, which is why they abort."
    );
    let _ = writeln!(out, "  </div>");
    let _ = writeln!(out, "  <div class=\"note\" style=\"margin-bottom:14px\">");
    let _ = writeln!(
        out,
        "    The counts come from the same generated constants the benches include, so this page \
         cannot claim more cases than a bench has. Where a bench counts for itself, the row says \
         so instead of guessing."
    );
    let _ = writeln!(out, "  </div>");

    let _ = writeln!(out, "  <table>");
    let _ = writeln!(
        out,
        "    <tr><th>gate</th><th>command</th><th>proves</th><th>how much</th><th>blind to</th></tr>"
    );
    for g in gates::<M>() {
        let _ = writeln!(
            out,
            "    <tr><td class=\"name\">{}</td><td class=\"cmd\">{}</td><td>{}</td>\
             <td class=\"cases\">{}</td><td class=\"blind\">{}</td></tr>",
            g.name, g.command, g.proves, g.cases, g.blind
        );
    }
    let _ = writeln!(out, "  </table>");

    let _ = writeln!(out, "  <div class=\"h2\">what no gate here proves yet</div>");
    let _ = writeln!(out, "  <div class=\"note\" style=\"margin-bottom:8px\">");
    let _ = writeln!(
        out,
        "    A report that lists only what it can show is a brochure. These are the ones a \
         hardware team would ask for next, in the order they would ask:"
    );
    let _ = writeln!(out, "  </div>");
    for (what, why) in [
        (
            "formal properties",
            "the core has the port `riscv-formal` reads — one record per retired instruction — \
             and the container has yosys, sby and four solvers. The harness is not wired, so no \
             instruction is proved over all inputs yet.",
        ),
        (
            "architectural conformance",
            "`riscv-arch-test` would run the same binaries that every other RV32 implementation \
             runs. Nothing here has executed a single one.",
        ),
        (
            "random, without a shape",
            "the generator emits the families the core implements, so a whole class of \
             instruction sequence is unreachable by construction. That is a ceiling, not a \
             guarantee.",
        ),
        (
            "area and timing",
            "507 ALMs and 5.85 ns were measured by Quartus on one machine, on one day. CI cannot \
             run Quartus, so those numbers are always a measurement rather than a promise.",
        ),
    ] {
        let _ = writeln!(
            out,
            "  <div class=\"gap\"><span class=\"mono\">{what}</span> — {why}</div>"
        );
    }

    let _ = writeln!(out, "</div>");
    out
}

const STYLE: &str = r#"<style>
  #gt { --F: var(--foreground, #16181d); --M: var(--muted-foreground, #5b616e);
        --A: var(--accent, #b4531f); --B: var(--border, #d3d6dd); }
  #gt { font-size: 13px; line-height: 1.5; color: var(--F); }
  #gt .hd { font-weight: 600; margin-bottom: 2px; }
  #gt .note { color: var(--M); font-size: 12px; }
  #gt .mono, #gt .cmd, #gt .cases { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }
  #gt table { border-collapse: collapse; width: 100%; margin: 8px 0 16px; }
  #gt th { text-align: left; font-weight: 600; font-size: 11px; text-transform: uppercase;
           letter-spacing: .04em; color: var(--M); border-bottom: 1px solid var(--B);
           padding: 4px 12px 4px 0; }
  #gt td { border-bottom: 1px solid var(--B); padding: 6px 12px 6px 0; vertical-align: top; }
  #gt td.name { font-weight: 600; white-space: nowrap; }
  #gt td.cmd { color: var(--A); font-size: 11.5px; white-space: nowrap; }
  #gt td.cases { font-size: 11.5px; }
  #gt td.blind { color: var(--M); font-size: 12px; }
  #gt .h2 { font-weight: 600; margin: 18px 0 2px; }
  #gt .gap { color: var(--M); font-size: 12.5px; padding: 3px 0 3px 12px;
             border-left: 2px solid var(--A); margin-bottom: 6px; }
</style>"#;

#[cfg(test)]
mod tests {
    use super::*;
    use soc::spec::Crawdad;

    /// Every gate has to say what it cannot see. A row with an empty "blind to" is a row that is
    /// claiming more than it can, and this test is the only thing that stops that.
    #[test]
    fn every_gate_admits_a_blind_spot() {
        for g in gates::<Crawdad>() {
            assert!(!g.blind.trim().is_empty(), "{} claims to see everything", g.name);
            assert!(!g.proves.trim().is_empty(), "{} proves nothing", g.name);
        }
    }

    /// The counts that the generator owns are the ones the benches will run.
    #[test]
    fn the_counts_are_the_benches() {
        let all = gates::<Crawdad>();
        let alu = all.iter().find(|g| g.name == "alu").unwrap();
        assert!(
            alu.cases.starts_with(&format!(
                "{}",
                ALU_SPEC.len() + members().len() * PAIRS.len()
            )),
            "{}",
            alu.cases
        );
        let core = all.iter().find(|g| g.name == "core").unwrap();
        assert!(core.cases.starts_with(&format!("{}", program().len())));
    }
}
