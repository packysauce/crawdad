//! The core's state machine as ever: a register is a list of guards, not a paragraph.
//!
//! `core.spade` writes eighteen of these by hand, and every one has the same shape —
//!
//! ```spade
//! let mepc_next = if fetch_fault { pc.0 }
//!                 else if trapping { instr_pc }
//!                 else if set_csr && csr_addr == CSR_MEPC { csr_new & 0xFFFF_FFFC }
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
    /// A literal or a local parameter: `0xFFFF_FFFC`, `CSR_MEPC`.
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

/// `mepc` — the trapped instruction, or what a program wrote.
///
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
        ("fetch_fault", Expr::Bit("pc", 0)),
        ("trapping", Expr::Name("instr_pc")),
        (
            "set_csr && csr_addr == CSR_MEPC",
            Expr::Mask(Box::new(Expr::Name("csr_new")), "0xFFFF_FFFC"),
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

    /// The whole point of the emitter: what it writes is what the file already contains. Until
    /// this holds for all eighteen registers, the hand-written Spade stays.
    #[test]
    fn the_emitter_reproduces_the_hand_written_register() {
        let source = core_spade();
        let mepc = mepc();
        assert!(
            source.contains(&mepc.binding()),
            "the emitted binding is not in core.spade:\n{}",
            mepc.binding()
        );
        assert!(
            source.contains(&mepc.register()),
            "the emitted register is not in core.spade:\n{}",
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
                Box::new(Expr::Lit("CSR_MEPC")),
            )),
        );
        assert_eq!(guard.render(), "set_csr && csr_addr == CSR_MEPC");
        assert_eq!(
            Expr::Mask(Box::new(Expr::Lit("x")), "0xff").render(),
            "x & 0xff"
        );
    }
}
