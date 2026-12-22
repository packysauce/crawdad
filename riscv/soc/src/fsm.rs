//! The core's state machine as ever: a register is a list of guards, not a paragraph.
//!
//! The registers the old core wrote by hand are units now, and each unit spells them the same
//! way —
//!
//! ```spade
//! let mepc_next = if trap_now { epc }
//!                 else if we && addr == csr.mepc { new & 0xFFFF_FFFC }
//!                 else { mepc };
//! ```
//!
//! — an ordered list of `(guard, value)` pairs ending in a hold. That is data, and data has one
//! source. This is the vocabulary and the emitter for it; the registers follow, one at a time, and
//! the hand-written Spade stays until the emitted text diffs empty against it.

/// A value the machine computes. Small on purpose: if a register's next-value cannot be said
/// here, the missing piece is an operator in `exec`, not a new variant.
///
/// Children are owned. This is model code — it runs in a host generator and never in the kernel,
/// and nothing here is `const`-evaluated — so the borrowed-child dance that a `const` table forces
/// buys nothing and costs a `static` per sub-expression.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Expr {
    /// A signal in scope, as Spade names it.
    Name(&'static str),
    /// One bit of a signal: `pc.0`.
    Bit(&'static str, u32),
    /// A literal or a local: `0xFFFF_FFFC`, `csr.mepc`.
    Lit(&'static str),
    And(Box<Expr>, Box<Expr>),
    Eq(Box<Expr>, Box<Expr>),
    /// `a & mask`.
    Mask(Box<Expr>, &'static str),
}

impl Expr {
    fn render(&self) -> String {
        match self {
            Expr::Name(name) | Expr::Lit(name) => (*name).to_string(),
            Expr::Bit(signal, bit) => format!("{signal}.{bit}"),
            Expr::And(a, b) => format!("{} && {}", a.render(), b.render()),
            Expr::Eq(a, b) => format!("{} == {}", a.render(), b.render()),
            Expr::Mask(a, mask) => format!("{} & {mask}", a.render()),
        }
    }
}

/// One register: what it is called, what it holds at reset, and the guards that feed it.
///
/// The last arm is always the hold, so it is not written here.
pub struct Held {
    /// The Spade name of the register: `mepc_q`.
    pub name: &'static str,
    /// The next-value binding the file spells: `mepc_next`.
    pub next: &'static str,
    pub ty: &'static str,
    pub reset: &'static str,
    /// The signal that holds the current value: `mepc`.
    pub hold: &'static str,
    pub when: Vec<(&'static str, Expr)>,
}

impl Held {
    /// The next-value binding, in the shape the file already uses.
    pub fn binding(&self) -> String {
        let mut out = format!("    let {}: {} = ", self.next, self.ty);
        for (guard, value) in &self.when {
            out.push_str(&format!("if {guard} {{\n        {}\n    }} else ", value.render()));
        }
        out.push_str(&format!("{{\n        {}\n    }};", self.hold));
        out
    }

    /// The register itself.
    pub fn register(&self) -> String {
        format!(
            "    reg(clk) {}: {} reset(rst: {}) = {};",
            self.name, self.ty, self.reset, self.next
        )
    }
}

/// `mepc` — the trap's record, or what a program wrote.
///
/// The register lives in the CSR file unit now, and its guards are the unit's: the trap's `epc`
/// arrives pre-ranked (the sequencer picks `pc` or the instruction's own pc before handing it
/// over), so the two trap guards the old core spelled here have become the one the unit asks.
/// A function rather than a `const`: the children are owned, a `Box` cannot be built in a
/// constant, and this is model code that runs once in a generator.
pub fn mepc() -> Held {
    Held {
    name: "mepc_q",
    next: "mepc_next",
    ty: "uint<32>",
    reset: "0",
    hold: "mepc",
    when: vec![
        // The trap's record, which the sequencer has already ranked and handed over as `epc`.
        ("i.trap_now", Expr::Name("i.epc")),
        (
            "we && i.addr == csr.mepc",
            Expr::Mask(Box::new(Expr::Name("new")), "0xFFFF_FFFC"),
        ),
    ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn core_spade() -> String {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/core.spade");
        std::fs::read_to_string(path).expect("the core's Spade")
    }

    fn unit_spade() -> String {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/csr_file.spade");
        std::fs::read_to_string(path).expect("the CSR file unit's Spade")
    }

    /// The whole point of the emitter: what it writes is what the file already contains. The
    /// register moved into the CSR file unit with the rebuild — its guards are the unit's, with
    /// the trap's `epc` arriving pre-ranked — and the hand-written Spade stays until the emitted
    /// text diffs empty against it.
    #[test]
    fn the_emitter_reproduces_the_hand_written_register() {
        let source = unit_spade();
        let mepc = mepc();
        assert!(
            source.contains(&mepc.binding()),
            "the emitted binding is not in csr_file.spade:\n{}",
            mepc.binding()
        );
        assert!(
            source.contains(&mepc.register()),
            "the emitted register is not in csr_file.spade:\n{}",
            mepc.register()
        );
    }

    /// `&&` binds looser than `==`, so the guard reads as written and needs no brackets.
    #[test]
    fn an_expression_renders_the_way_spade_spells_it() {
        assert_eq!(Expr::Bit("pc", 0).render(), "pc.0");
        let guard = Expr::And(
            Box::new(Expr::Name("set_csr")),
            Box::new(Expr::Eq(
                Box::new(Expr::Name("csr_addr")),
                Box::new(Expr::Lit("csr.mepc")),
            )),
        );
        assert_eq!(guard.render(), "set_csr && csr_addr == csr.mepc");
        assert_eq!(
            Expr::Mask(Box::new(Expr::Lit("x")), "0xff").render(),
            "x & 0xff"
        );
    }

    /// A conjunction may not name two phases, and "names" is transitive.
    ///
    /// The exclusion is the enum's, and Spade drops it on the way out: a `match` on `Phase`
    /// becomes a `priority casez` whose default is `1'bx`, so `at_act` and `checking_data` reach
    /// the fitter as two *independently* don't-care-widened nets. Quartus cannot then see that
    /// they are exclusive, so the conjunction stays a real AND — which is how the sixteen-region
    /// PMP compare tree ended up in the cone of every write enable in the core.
    ///
    /// The conjunction that did it was three hops away and never written down:
    ///
    /// ```text
    /// csr_writing = at_act && is_csr && !faulting
    /// faulting    = exception || pending || access_denied
    /// access_denied = checking_data && ...
    /// ```
    ///
    /// so this walks every binding's cone rather than the identifiers on one line. `||` between
    /// phases is legitimate — "in fetch or fetched" — and only a conjunction is refused.
    #[test]
    fn no_conjunction_names_two_phases() {
        let source = core_spade();
        let cones = phase_cones(&source);
        let mut offending: Vec<String> = Vec::new();
        for (name, expression, _) in bindings(&source) {
            for clause in expression.split("||") {
                // The phases the clause *names*, and every phase its cone can reach.
                let mut named: Vec<&str> = Vec::new();
                for word in clause.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
                    if let Some(phase) = phase_of(word) {
                        if !named.contains(&phase) {
                            named.push(phase);
                        }
                    }
                }
                let reached = cone_of(clause, &cones);
                let elsewhere: Vec<&&str> =
                    reached.iter().filter(|phase| !named.contains(phase)).collect();
                // A clause that names no phase is a value, not a gate: `if trapping` is a union
                // of phases by design and is exactly what a trap register should read.
                if named.len() > 1 || (!named.is_empty() && !elsewhere.is_empty()) {
                    offending.push(format!(
                        "{name} = … {} … gates {} but reaches {:?} — {}",
                        named.join(" && "),
                        if named.is_empty() { "nothing" } else { "one phase" },
                        elsewhere,
                        clause.trim()
                    ));
                }
            }
        }
        assert!(
            offending.is_empty(),
            "a phase gate reads another phase's cone; Spade's `casez` hides that from the fitter:\n  {}",
            offending.join("\n  ")
        );
    }

    /// The phases this machine's `Phase` variants are decoded into.
    const PHASES: [&str; 6] = [
        "at_fetch",
        "at_fetched",
        "at_act",
        "at_check",
        "at_issue",
        "at_waited",
    ];

    /// Two of the predicates are spelled twice — `checking_fetch` is `at_fetch` and
    /// `checking_data` is `at_check` — so the analysis names each phase once. Without this a
    /// clause gated by `checking_data` reads `access_denied`, whose cone says `at_check`, and
    /// one phase looks like two.
    fn phase_of(word: &str) -> Option<&'static str> {
        match word {
            "at_fetch" | "checking_fetch" => Some("at_fetch"),
            "at_check" | "checking_data" => Some("at_check"),
            word => PHASES.iter().copied().find(|phase| *phase == word),
        }
    }

    /// Every binding in the file: its name, the expression on the right of `=`, and whether it
    /// is a register.
    ///
    /// Only `let name: ty = …` and `reg(clk) name: ty … = …` bind a name the file can then read.
    /// The flag matters: a flop is a boundary, and the whole point of `hold_regions` is that a
    /// register stops a cone. Treating one as combinational makes `instr` reach the fetch phases
    /// and then saturates every expression that reads an instruction.
    fn bindings(source: &str) -> Vec<(String, String, bool)> {
        let mut out = Vec::new();
        for statement in statements(source) {
            let Some((lhs, rhs)) = statement.split_once(" = ") else {
                continue;
            };
            let lhs = lhs.trim_start();
            let (name, is_reg) = if let Some(rest) = lhs.strip_prefix("let ") {
                (
                    rest.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .next(),
                    false,
                )
            } else if let Some(rest) = lhs.strip_prefix("reg(") {
                // `reg(clk) name: ty reset(…)` — the name is after the closing paren.
                (
                    rest.split_once(')')
                        .and_then(|(_, rest)| rest.split(':').next())
                        .map(str::trim),
                    true,
                )
            } else {
                (None, false)
            };
            if let Some(name) = name.filter(|name| !name.is_empty()) {
                out.push((name.to_string(), rhs.to_string(), is_reg));
            }
        }
        out
    }

    /// Each binding's phase cone, to a fixpoint, so a conjunction three hops away is still seen.
    fn phase_cones(source: &str) -> std::collections::BTreeMap<String, std::collections::BTreeSet<&'static str>> {
        use std::collections::{BTreeMap, BTreeSet};
        let binds = bindings(source);
        let mut cones: BTreeMap<String, BTreeSet<&'static str>> = BTreeMap::new();
        for _ in 0..=binds.len() {
            let mut changed = false;
            for (name, expression, is_reg) in &binds {
                if *is_reg {
                    // A register is where a cone ends, so nothing downstream of it reaches the
                    // phase the register's own guard names.
                    continue;
                }
                let phases: Vec<&'static str> = PHASES
                    .iter()
                    .copied()
                    .filter(|phase| cone_of(expression, &cones).contains(phase))
                    .collect();
                let entry = cones.entry(name.clone()).or_default();
                for phase in phases {
                    changed |= entry.insert(phase);
                }
            }
            if !changed {
                break;
            }
        }
        cones
    }

    /// The phases an expression reaches: the predicates it names, and the cones it reads.
    fn cone_of(
        expression: &str,
        cones: &std::collections::BTreeMap<String, std::collections::BTreeSet<&'static str>>,
    ) -> std::collections::BTreeSet<&'static str> {
        let mut set = std::collections::BTreeSet::new();
        for word in expression.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
            if let Some(phase) = phase_of(word) {
                set.insert(phase);
            }
            if let Some(inner) = cones.get(word) {
                set.extend(inner.iter().copied());
            }
        }
        set
    }

    /// The file with comments removed, cut where an expression ends: `;`, and a block's braces.
    fn statements(source: &str) -> Vec<String> {
        source
            .lines()
            .map(|line| line.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n")
            .split(|c| c == ';' || c == '{' || c == '}')
            .map(str::to_string)
            .collect()
    }
}
