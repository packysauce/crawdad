//! The clock tree as a fitter reads it: which clocks the netlist carries, and what the fabric has
//! to have for them.
//!
//! `machine.rs` states the tree — a `Clock`'s source, rate and ball. That is what an edge *is*; it
//! is not the same question as what the netlist *contains*. Every clock the design enters is a
//! clock buffer in the fabric, and the count of those decides whether a fit is possible at all:
//! the first full-core nextpnr-mistral fit stopped at `MISTRAL_CLKENA 5/2`, five clock buffers for
//! a backend that builds two.

use crate::{Board, Clock, Region};

/// The clocks the generated bus has to carry: the machine's first clock, and every other domain a
/// region or one of its ports names.
///
/// A machine whose devices are all on one clock carries one clock, and the Spade the view writes
/// for it is what it always was. A region naming another domain puts that clock on the bus, which
/// is the one place a domain's identity reaches the emitted netlist.
pub fn carried(
    regions: &[Region],
    clocks: &[&'static Clock<'static>],
) -> Vec<&'static Clock<'static>> {
    let Some(first) = clocks.first() else {
        return Vec::new();
    };
    let mut out = vec![*first];
    for r in regions {
        for c in std::iter::once(r.clock)
            .chain(r.ports.iter().map(|p| p.clock))
            .flatten()
        {
            if !out.iter().any(|held| held.name == c.name) {
                out.push(c);
            }
        }
    }
    out
}

/// What the fabric offers a clock tree, on the toolchain this repository can actually run.
///
/// These are not the die's numbers; they are nextpnr-mistral's. It makes one clock-buffer bel per
/// CMUXH and only at `z = 2` (`nextpnr/mistral/globals.cc: create_clkbuf`), which is two on this
/// die, and it has one clock-enable bel type (`arch.cc: isValidBelForCellType`), modelled twice.
/// The die has more of the tree — the backend never taught itself the rest — so a design entering
/// more clocks than this cannot be placed at all, and the first full-core fit said so in one line:
/// `MISTRAL_CLKENA 5/2 250%`.
///
/// Enables are not in here from the table's side, and cannot be: a clock enable is a property of a
/// register's body (an `if` in a `reg`), so the netlist has it and the table does not. The backend
/// counts them at pack time; the number in that report is the only place they exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub buffers: u32,
    pub enables: u32,
}

/// The backend's model: two clock buffers, two enables.
pub const MODELLED: Limits = Limits {
    buffers: 2,
    enables: 2,
};

/// A machine's ask against that answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// Every clock the machine declares. Each is a buffer in the fabric whether or not a region
    /// sits on it — the video generator's clock is declared here, clocked by the carrier, and it
    /// is a buffer all the same.
    pub declared: u32,
    /// How many of those the generated bus carries. A strict subset in general: the rest are the
    /// carrier's to wire, which is why the netlist holds more buffers than this table can count —
    /// its audio divider, the PLL's second output and the bridge clock are not ours to declare.
    pub carried: u32,
    pub limits: Limits,
}

impl Budget {
    /// The declared clocks over the modelled buffer count: zero when the table alone fits, and a
    /// positive number is a fit that cannot succeed until the backend's clock model grows.
    ///
    /// Zero is not a green light. The carrier's own clocks are outside this table, so a machine
    /// can fit here and still fail at `5/2` — which is what happened.
    pub const fn over(&self) -> i32 {
        self.declared as i32 - self.limits.buffers as i32
    }
}

/// The machine's ask, from the table alone.
pub fn budget<M: Board>() -> Budget {
    Budget {
        declared: M::CLOCKS.len() as u32,
        carried: carried(M::REGIONS, M::CLOCKS).len() as u32,
        limits: MODELLED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{clock, pin, Pocket};

    /// The Pocket's own domains fill the modelled buffer count with nothing to spare, and only one
    /// of the two is carried by the bus: the pixel clock belongs to the carrier's video entity.
    #[test]
    fn the_pocket_takes_both_its_domains_to_the_modelled_limit() {
        let b = budget::<Pocket>();
        assert_eq!(b.declared, 2, "core and pixel");
        assert_eq!(b.carried, 1, "only the bus's own devices are on core");
        assert_eq!(b.limits, MODELLED);
        assert_eq!(b.over(), 0, "the table alone fills the model's two buffers");
    }

    #[test]
    fn a_region_on_a_second_domain_is_carried_by_the_bus() {
        const CORE: Clock<'static> = clock("core", pin("clk", 1));
        const OTHER: Clock<'static> = clock("other", pin("clk2", 1));
        let plain = [crate::region("a").at(0).size(0x1000)];
        assert_eq!(carried(&plain, &[&CORE, &OTHER]).len(), 1);
        let named = [crate::region("a").at(0).size(0x1000).clock(&OTHER)];
        let list = carried(&named, &[&CORE, &OTHER]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].name, "other");
    }
}
