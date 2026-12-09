//! The core's architectural properties, as data, checked every cycle.
//!
//! The benches in `riscv/verify` compare the RTL against the simulator. That catches a core that
//! disagrees with its own model, and nothing catches a core that is wrong *the way the model is
//! wrong* — a trapping instruction that retires, a redirect to a misaligned target, `x0` written.
//! Both implementations were written from the same table, so the same mistake lands in both and
//! the differential bench agrees with itself.
//!
//! These are the properties that do not need a second implementation. Each one is a condition
//! that must hold on **every cycle of every program**, expressed against the RVFI port and the bus
//! request, and rendered into a header the arch bench includes. The list is data, so:
//!
//! - a property names the bug it would catch, in the words of the bug that happened;
//! - a property that names a `CoreOut` field which does not exist **fails generation**, because
//!   the tag is checked against [`CORE_OUT`];
//! - adding a microarchitecture means adding properties to this list, not a new bench.
//!
//! The bench is `riscv/verify/tb_arch.v` and the runner is `riscv/verify/run_arch.sh`.

use crate::views::bench::CORE_OUT;

/// One invariant: when `guard` holds, `holds` must be true.
///
/// `guard` and `holds` are Verilog expressions over the names in [`SIGNALS`], which the renderer
/// declares as wires reading the packed `CoreOut`. They are strings because the target is Verilog
/// and a property is a sentence about signals; the *set* of them is data, which is the part that
/// grows.
pub struct Property {
    /// Short name, used in the failure line.
    pub tag: &'static str,
    /// The bug this would have caught. If there is no such bug, the property is speculation.
    pub why: &'static str,
    /// When the invariant is about something — `rvfi_valid` for most.
    pub guard: &'static str,
    /// What must hold when the guard does.
    pub holds: &'static str,
}

/// The signals a property may name, and the `CoreOut` field each reads.
///
/// The tag is looked up in [`CORE_OUT`] when the header is generated, so a property referring to
/// `rvfi_rdaddr` instead of `rvfi_rd_addr` fails the build rather than producing a bench with an
/// implicit wire that is always zero — which is a check that passes by doing nothing.
pub const SIGNALS: &[(&str, &str)] = &[
    ("rvfi_valid", "rvfi_valid"),
    ("insn", "rvfi_insn"),
    ("order", "rvfi_order"),
    ("rs1_addr", "rvfi_rs1_addr"),
    ("rs1_rdata", "rvfi_rs1_rdata"),
    ("rs2_addr", "rvfi_rs2_addr"),
    ("rs2_rdata", "rvfi_rs2_rdata"),
    ("pc_rdata", "rvfi_pc_rdata"),
    ("pc_wdata", "rvfi_pc_wdata"),
    ("rd_addr", "rvfi_rd_addr"),
    ("rd_wdata", "rvfi_rd_wdata"),
    ("rmask", "rvfi_rmask"),
    ("wmask", "rvfi_wmask"),
    ("mem_addr", "rvfi_mem_addr"),
    ("trap", "trap"),
    ("bus_valid", "valid"),
    ("bus_addr", "addr"),
    ("bus_write", "write"),
    ("bus_strb", "strb"),
    ("bus_wdata", "wdata"),
];

/// Every property the core must have. Ordered from "the machine is coherent at all" outward.
pub const PROPERTIES: &[Property] = &[
    Property {
        tag: "trap-retires-nothing",
        why: "a trapping instruction was also retired, so its effects were counted twice",
        guard: "rvfi_valid",
        holds: "!trap",
    },
    Property {
        tag: "x0-rs1-reads-zero",
        why: "a stale forwarding register made x0 read back as a value, so every `addi x1, x0, 1` \
              in the program was off by that register",
        guard: "rvfi_valid",
        holds: "!(rs1_addr == 0 && rs1_rdata != 0)",
    },
    Property {
        tag: "x0-rs2-reads-zero",
        why: "a store's address came from a forwarded x0 and landed wherever that register held",
        guard: "rvfi_valid",
        holds: "!(rs2_addr == 0 && rs2_rdata != 0)",
    },
    Property {
        tag: "pc-rdata-aligned",
        why: "an instruction was fetched from an address that is not four-aligned",
        guard: "rvfi_valid",
        holds: "pc_rdata[1:0] == 2'b00",
    },
    Property {
        tag: "pc-wdata-aligned",
        why: "a redirect target was not four-aligned — the `bad_fetch` case, after the trap",
        guard: "rvfi_valid",
        holds: "pc_wdata[1:0] == 2'b00",
    },
    Property {
        tag: "x0-is-not-a-register",
        why: "x0 was written; it read back as the written value",
        guard: "rvfi_valid",
        holds: "!(rd_addr == 0 && rd_wdata != 0)",
    },
    Property {
        tag: "one-access-direction",
        why: "one instruction both read and wrote memory, which no encoding allows",
        guard: "rvfi_valid",
        holds: "!(rmask != 0 && wmask != 0)",
    },
    Property {
        tag: "word-access-is-aligned",
        why: "a four-byte access crossed the word it names — the straddle the PMP refuses",
        guard: "rvfi_valid && (rmask == 4'b1111 || wmask == 4'b1111)",
        holds: "mem_addr[1:0] == 2'b00",
    },
    Property {
        tag: "retired-insn-is-32-bit",
        why: "a compressed or truncated word retired as an instruction",
        guard: "rvfi_valid",
        holds: "insn[1:0] == 2'b11",
    },
    Property {
        tag: "retired-insn-is-not-zero",
        why: "the zero word retired instead of trapping as illegal",
        guard: "rvfi_valid",
        holds: "insn != 0",
    },
    Property {
        tag: "order-increments-by-one",
        why: "an instruction retired twice — the wrong-path capture a redirect has to flush",
        guard: "rvfi_valid && past_valid",
        holds: "order == past_order + 1",
    },
    Property {
        tag: "bus-strobes-agree-with-direction",
        why: "a store went out with no byte lane asserted, so the write was silently dropped and \
              the program read back the word it had just overwritten",
        guard: "bus_valid",
        holds: "bus_write ? bus_strb != 4'b0000 : bus_strb == 4'b0000",
    },
    Property {
        tag: "bus-strobes-cover-the-addressed-lane",
        why: "a byte store's strobe landed on a different lane than the address it named, so the \
              RAM wrote into the neighbouring word and the program's own byte was untouched",
        guard: "bus_valid && bus_write",
        // The strobes are `width << lane`, so the run starts at the lane the address names: a
        // one, two or four byte run, never a shape that skips a byte or starts elsewhere. Written
        // as three shifts of the address's lane because that is the arithmetic the core does —
        // `4'b1111 << 2` truncates to `1100`, so a word store at lane 2 is still refused.
        holds: "bus_strb == (4'b0001 << bus_addr[1:0]) \
                || bus_strb == (4'b0011 << bus_addr[1:0]) \
                || bus_strb == (4'b1111 << bus_addr[1:0])",
    },
];

/// Render `arch_props.vh`: the signal wires, the per-cycle check, and the summary.
///
/// The tags are validated here rather than at compile time in a `const` block, because the check
/// needs a loop over a slice and a readable panic message; a machine that names a field it does
/// not have fails `make machine`, which is the earliest place it can.
pub fn render() -> String {
    let mut out = String::new();
    out.push_str("// Generated from riscv/soc/src/views/arch.rs by the `machine` crate — do not edit.\n");
    out.push_str("//\n// The core's architectural properties, checked every cycle. Each one names the\n");
    out.push_str("// bug it would catch; see `arch.rs` for why they exist beside the differential benches.\n\n");

    out.push_str("`ifndef ARCH_PROPS_VH\n`define ARCH_PROPS_VH\n\n");
    out.push_str("integer arch_checks = 0;\ninteger arch_failures = 0;\nreg past_valid = 0;\nreg [31:0] past_order = 0;\n\n");

    for (name, field) in SIGNALS {
        let found = CORE_OUT
            .iter()
            .find(|(tag, _)| tag == field)
            .unwrap_or_else(|| {
                panic!(
                    "arch.rs names the CoreOut field `{field}` for `{name}`, which the bench \
                     header does not have — a property about a signal that does not exist is a \
                     check that passes by doing nothing"
                )
            });
        out.push_str(&format!(
            "wire [{}:0] {name} = out[CORE_{}_MSB:CORE_{}_LSB];\n",
            found.1 - 1,
            field.to_uppercase(),
            field.to_uppercase()
        ));
    }
    out.push('\n');

    // One counter per property, so a guard that never opens is visible. A property that is
    // always true because it is always guarded off passes by doing nothing, which is the failure
    // mode a checker is least able to notice about itself.
    for property in PROPERTIES {
        out.push_str(&format!(
            "integer arch_hit_{} = 0;\n",
            property.tag.replace('-', "_")
        ));
    }
    out.push('\n');

    out.push_str("task arch_check;\n    begin\n        arch_checks = arch_checks + 1;\n");
    for property in PROPERTIES {
        let message = format!("ARCH FAIL {}: {}", property.tag, property.why);
        let why = property.why.replace('\n', " ");
        let counter = property.tag.replace('-', "_");
        out.push_str(&format!(
            "        // {} — {}\n        if ({}) begin\n            arch_hit_{counter} = arch_hit_{counter} + 1;\n            if (!({})) begin\n                arch_failures = arch_failures + 1;\n                $display(\"{}\");\n            end\n        end\n",
            property.tag, why, property.guard, property.holds, message,
        ));
    }
    // The *last retirement*, not the previous cycle: `rvfi_valid` is a pulse, and a core that
    // retires once every few cycles would never have two consecutive valid cycles — so a
    // `past_*` that tracked the clock would leave every temporal property guarded off. It would
    // pass, having checked nothing.
    out.push_str("        if (rvfi_valid) begin\n            past_valid = 1;\n            past_order = order;\n        end\n");
    out.push_str("    end\nendtask\n\n");

    out.push_str("task arch_report;\n    begin\n");
    for property in PROPERTIES {
        out.push_str(&format!(
            "        if (arch_hit_{} == 0) $display(\"ARCH DEAD {}: its guard never held, so it checked nothing\");\n",
            property.tag.replace('-', "_"),
            property.tag,
        ));
    }
    out.push_str("        if (arch_failures != 0)\n");
    out.push_str("            $display(\"ARCH: %0d of %0d checks violated a property\", arch_failures, arch_checks);\n");
    out.push_str("        else\n");
    out.push_str("            $display(\"ARCH: %0d checks, no failures\", arch_checks);\n");
    out.push_str("    end\nendtask\n\n");
    out.push_str("`endif\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every property names a guard and an assertion. A blank one is a check that cannot fail.
    #[test]
    fn no_property_is_blank() {
        for property in PROPERTIES {
            assert!(!property.tag.is_empty());
            assert!(!property.guard.is_empty(), "{} has no guard", property.tag);
            assert!(!property.holds.is_empty(), "{} asserts nothing", property.tag);
            assert!(
                !property.why.is_empty(),
                "{} does not name the bug it catches",
                property.tag
            );
        }
    }

    /// A property that is `1'b1` regardless is a placeholder, and a placeholder that renders is a
    /// check that always passes. None is allowed: if there is nothing to assert, the property is
    /// prose and belongs in the comment above the ones that are real.
    #[test]
    fn placeholders_are_counted() {
        let vacuous: Vec<&str> = PROPERTIES
            .iter()
            .filter(|p| p.holds == "1'b1")
            .map(|p| p.tag)
            .collect();
        assert_eq!(
            vacuous,
            Vec::<&str>::new(),
            "a property that holds unconditionally checks nothing; make it real or delete it"
        );
    }

    /// The header must define every `past_*` name a property leans on. The state it carries is
    /// written by hand in the renderer, which is exactly the kind of thing that drifts.
    #[test]
    fn past_state_is_declared() {
        let header = render();
        let used: Vec<&str> = PROPERTIES
            .iter()
            .flat_map(|p| [p.guard, p.holds])
            .flat_map(|e| e.split(|c: char| !c.is_alphanumeric() && c != '_'))
            .filter(|word| word.starts_with("past_"))
            .collect();
        for name in used {
            assert!(
                header
                    .lines()
                    .any(|line| line.trim_start().starts_with("reg") && line.contains(name)),
                "the header does not declare `{name}`"
            );
        }
    }

    /// The renderer refuses a signal the bench header does not have.
    #[test]
    fn every_signal_names_a_core_out_field() {
        for (name, field) in SIGNALS {
            assert!(
                CORE_OUT.iter().any(|(tag, _)| tag == field),
                "{name} names `{field}`, which CoreOut does not have"
            );
        }
    }

    #[test]
    fn the_header_carries_every_property() {
        let header = render();
        for property in PROPERTIES {
            assert!(
                header.contains(property.tag),
                "{} is not in the rendered header",
                property.tag
            );
        }
    }
}
