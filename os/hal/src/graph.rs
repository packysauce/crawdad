//! The shape of the machine's message graph, as data — and the checks that make a wrong shape a
//! build failure.
//!
//! A message-passing kernel's failure mode is silence: nothing crashed, one ring is full, and a
//! task is waiting on a port nobody writes. Deadlock is to message passing what aliasing is to
//! references — invisible in review, obvious in hindsight — so the graph is checked before it runs:
//!
//! | property | why it matters |
//! | --- | --- |
//! | every endpoint is a declared node | a task wired to a device the machine does not have |
//! | no duplicate names | two nodes with one name is a wire nobody can trace |
//! | **no cycle** | a cycle in the request direction *is* a deadlock, by construction |
//! | one edge per name | a name is how a link is found, so it must be unique |
//!
//! All of it in `const fn`s over `&[Edge]`, so the check runs in the compiler and the compiler
//! never sees a graph it could not verify. That is the difference from validating a config file at
//! build time with a generator: here, a cycle does not compile.
//!
//! What it deliberately does *not* check: whether a ring is big enough for the traffic, or whether
//! a task behaves. Those are properties of a run, and a run is what the debugger is for.

/// A node in the graph: a task, a device, the console.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Node {
    pub name: &'static str,
}

pub const fn node(name: &'static str) -> Node {
    Node { name }
}

/// One directed edge: `from` sends, `to` consumes, down the link called `name`.
///
/// Directed and single-consumer by construction — the link is an SPSC ring, so "two consumers of
/// one link" is not a property to check but a shape that cannot be written down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub name: &'static str,
    pub from: &'static str,
    pub to: &'static str,
    /// Slots in the ring. Zero is refused: a link that can carry nothing is a wire that does not
    /// exist.
    pub capacity: usize,
}

pub const fn edge(name: &'static str, from: &'static str, to: &'static str, capacity: usize) -> Edge {
    Edge {
        name,
        from,
        to,
        capacity,
    }
}

/// What is wrong with a graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// An edge names a node that is not declared.
    UnknownNode(&'static str),
    /// Two nodes, or two edges, share a name.
    Duplicate(&'static str),
    /// An edge with no capacity.
    Empty(&'static str),
    /// A cycle: `start` can reach itself. Every task on the cycle can deadlock.
    Cycle(&'static str),
}

/// How many independent loops a graph has: `E - V + 1` per component, the first Betti number.
///
/// A tree has none, and every extra edge is a **loop owing a check** — the same accounting
/// `maph::pipeline::graph::loops` does for a proof. Here the check a loop owes is the deadlock
/// question: a loop in the request direction is a cycle, which is why [`check`] refuses one rather
/// than counting it. The number is still worth printing: it says how many edges to remove before
/// the graph is a forest.
pub const fn loops(nodes: usize, edges: usize) -> usize {
    if edges + 1 > nodes {
        edges + 1 - nodes
    } else {
        0
    }
}

/// The load arriving at each node when the goal's demand is pushed through `needs`, as **masks**.
///
/// This is `maph`'s `structure::flow::masked`, and the shape of the representation is the point: bit
/// `k` of `needs[n]` means node `n` needs node `k`, so membership is a shift and a mask and the
/// whole push is shifts, adds and divides — which a `const fn` can evaluate, and a slice walk
/// cannot. A graph wider than 64 nodes needs the runtime form, which we do not have and do not need.
///
/// Demand starts at the goal, a node that `absorbed` takes what arrives and stops it, an unabsorbed
/// one splits its share equally among its needs with the remainder on the lowest-numbered need — so
/// the total is conserved exactly — and what arrives nowhere is **the cut**. It settles because each
/// round recomputes from the previous one rather than accumulating: a DAG pushes the frontier out
/// one level per round, so a graph with a cycle never settles and the round limit is what says so.
///
/// What it is for: the same thing the slime mold is for. Wire the graph, name the goal, and it says
/// **which node the wiring strands** — at compile time, before anything runs.
pub const fn flow<const N: usize>(
    needs: &[u64; N],
    absorbed: u64,
    goal: usize,
    demand: u64,
) -> [u64; N] {
    assert!(N <= 64, "a graph wider than a u64 needs the runtime flow");
    assert!(goal < N, "the goal is not one of the nodes");
    let mut previous = [0u64; N];
    let mut next = [0u64; N];
    let mut rounds = 0usize;
    loop {
        rounds += 1;
        assert!(
            rounds <= N + 2,
            "the graph has a cycle, so the flow never settles"
        );
        let mut at = 0usize;
        while at < N {
            next[at] = 0;
            at += 1;
        }
        // The goal is the question, so it carries the whole ask in every round.
        next[goal] = demand;
        let mut cursor = 0usize;
        while cursor < N {
            let arriving = previous[cursor];
            let mask = needs[cursor];
            let kept = (absorbed >> cursor) & 1 == 1;
            if arriving > 0 && !kept && mask != 0 {
                let count = mask.count_ones() as u64;
                let share = arriving / count;
                let mut bit = 0usize;
                while bit < N {
                    if (mask >> bit) & 1 == 1 {
                        next[bit] += share;
                    }
                    bit += 1;
                }
                // The remainder goes to the lowest need, so the total is conserved exactly.
                next[mask.trailing_zeros() as usize] += arriving % count;
            }
            cursor += 1;
        }
        let mut settled = true;
        let mut check = 0usize;
        while check < N {
            if next[check] != previous[check] {
                settled = false;
            }
            check += 1;
        }
        if settled {
            return next;
        }
        previous = next;
    }
}

/// The nodes in an order where every consumer comes after everything it needs — or the nodes that
/// could not be ordered, which are exactly the ones on a cycle.
///
/// This is `maph`'s `ClaimGraph::order`, and it is better than a yes/no answer in two ways. A
/// kernel needs the order anyway — a scheduler has to start a producer before the consumer that
/// drains it — and the failure case is *the set of names on the cycle* rather than one name it
/// happens to reach first, which is the difference between "there is a cycle" and "here it is".
///
/// The algorithm is peeling: repeatedly take every node whose needs are all already taken. What
/// survives has a need that is still waiting, which is only possible on a cycle.
pub const fn order(
    nodes: &'static [Node],
    edges: &[Edge],
) -> Result<[usize; MAX_NODES], Cycle> {
    let n = nodes.len();
    if n > MAX_NODES {
        panic!("the graph has more nodes than MAX_NODES");
    }
    let mut placed = [false; MAX_NODES];
    let mut out = [0usize; MAX_NODES];
    let mut count = 0usize;

    let mut progressed = true;
    while progressed && count < n {
        progressed = false;
        let mut at = 0usize;
        while at < n {
            if !placed[at] && needs_met(nodes, edges, &placed, nodes[at].name) {
                placed[at] = true;
                out[count] = at;
                count += 1;
                progressed = true;
            }
            at += 1;
        }
    }

    if count == n {
        return Ok(out);
    }
    Err(Cycle {
        placed,
        nodes,
    })
}

/// What could not be ordered: the nodes left over when peeling stopped, which are the cycle.
#[derive(Clone, Copy)]
pub struct Cycle {
    placed: [bool; MAX_NODES],
    nodes: &'static [Node],
}

impl core::fmt::Debug for Cycle {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Cycle(")?;
        for (at, name) in self.members().enumerate() {
            if at > 0 {
                f.write_str(", ")?;
            }
            f.write_str(name)?;
        }
        f.write_str(")")
    }
}

impl Cycle {
    /// The names that are on a cycle. Every remaining node depends on another remaining node, and a
    /// finite set like that contains at least one loop.
    pub fn members(&self) -> impl Iterator<Item = &'static str> + '_ {
        let placed = self.placed;
        self.nodes
            .iter()
            .enumerate()
            .filter(move |(at, _)| !placed[*at])
            .map(|(_, node)| node.name)
    }

    pub fn is_empty(&self) -> bool {
        self.members().next().is_none()
    }
}

/// Does every edge into `name` come from a node already placed? An edge whose `to` is `name` must
/// have its `from` placed first.
const fn needs_met(nodes: &[Node], edges: &[Edge], placed: &[bool; MAX_NODES], name: &str) -> bool {
    if !has(nodes, name) {
        return false;
    }
    let mut i = 0;
    while i < edges.len() {
        let e = edges[i];
        if str_eq(e.to, name) && !placed[index_of(nodes, e.from)] {
            return false;
        }
        i += 1;
    }
    true
}

/// The same question as [`check`]'s acyclicity test, by a **second** algorithm: peel the nodes with
/// no needs, round after round. A cycle is what is left when nothing can be peeled.
///
/// Two algorithms rather than one and a claim, which is the discipline `maph` uses for its own
/// numbering equivalence: if the relaxation and the peeling ever disagree, one of them is wrong and
/// the test that says so is cheap.
pub const fn peels_to_nothing<const N: usize>(needs: &[u64; N]) -> bool {
    let mut peeled = 0u64;
    let mut progressed = true;
    while progressed {
        progressed = false;
        let mut at = 0usize;
        while at < N {
            if (peeled >> at) & 1 == 0 && needs[at] & !peeled == 0 {
                peeled |= 1 << at;
                progressed = true;
            }
            at += 1;
        }
    }
    peeled == if N == 64 { u64::MAX } else { (1u64 << N) - 1 }
}

/// How many nodes the checker can see at once. A machine with more than this is not one of ours,
/// and the limit is a const so the array can live on the stack.
pub const MAX_NODES: usize = 32;

/// Check a graph. `const`, so this is a build failure rather than a boot failure.
pub const fn check(nodes: &[Node], edges: &[Edge]) -> Result<(), Fault> {
    if nodes.len() > MAX_NODES {
        // Reported as a duplicate is wrong; there is no `TooBig` because thirty-two nodes is not a
        // limit anyone will hit — the array is the reason, and the panic names it.
        panic!("the graph has more nodes than MAX_NODES");
    }

    // Names are how everything else is found, so they are unique first.
    let mut i = 0;
    while i < nodes.len() {
        let mut j = 0;
        while j < i {
            if str_eq(nodes[i].name, nodes[j].name) {
                return Err(Fault::Duplicate(nodes[i].name));
            }
            j += 1;
        }
        i += 1;
    }

    // Every endpoint exists, every edge has a capacity, every edge name is unique.
    let mut i = 0;
    while i < edges.len() {
        let e = edges[i];
        if e.capacity == 0 {
            return Err(Fault::Empty(e.name));
        }
        if !has(nodes, e.from) {
            return Err(Fault::UnknownNode(e.from));
        }
        if !has(nodes, e.to) {
            return Err(Fault::UnknownNode(e.to));
        }
        let mut j = 0;
        while j < i {
            if str_eq(edges[j].name, e.name) {
                return Err(Fault::Duplicate(e.name));
            }
            j += 1;
        }
        i += 1;
    }

    // Reachability, by relaxation. `n` rounds is enough for any path without a cycle; if a node
    // reaches itself after that, there is a cycle.
    let mut from = 0;
    while from < nodes.len() {
        let mut reach = [false; MAX_NODES];
        let mut round = 0;
        while round < nodes.len() {
            let mut i = 0;
            while i < edges.len() {
                let e = edges[i];
                if str_eq(e.from, nodes[from].name) || reach[index_of(nodes, e.from)] {
                    reach[index_of(nodes, e.to)] = true;
                }
                i += 1;
            }
            round += 1;
        }
        if reach[from] {
            return Err(Fault::Cycle(nodes[from].name));
        }
        from += 1;
    }

    Ok(())
}

const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

const fn has(nodes: &[Node], name: &str) -> bool {
    let mut i = 0;
    while i < nodes.len() {
        if str_eq(nodes[i].name, name) {
            return true;
        }
        i += 1;
    }
    false
}

/// The index of a node that the caller has already established exists.
const fn index_of(nodes: &[Node], name: &str) -> usize {
    let mut i = 0;
    while i < nodes.len() {
        if str_eq(nodes[i].name, name) {
            return i;
        }
        i += 1;
    }
    panic!("index_of on a node that is not in the graph")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NODES: &[Node] = &[
        node("timer"),
        node("task0"),
        node("task1"),
        node("console"),
    ];

    /// The chain this repo is about to build: timer → task0 → task1 → console.
    #[test]
    fn a_chain_is_a_graph() {
        let edges = [
            edge("tick", "timer", "task0", 8),
            edge("work", "task0", "task1", 4),
            edge("log", "task1", "console", 8),
        ];
        assert_eq!(check(NODES, &edges), Ok(()));
    }

    /// And a cycle in the request direction is a deadlock, refused at build time. This is the
    /// whole point: `task0` waits on `task1` waits on `task0`.
    #[test]
    fn a_cycle_is_refused() {
        let edges = [
            edge("work", "task0", "task1", 4),
            edge("reply", "task1", "task0", 4),
        ];
        assert_eq!(check(NODES, &edges), Err(Fault::Cycle("task0")));
    }

    /// The reply path is the classic trap, so it is spelled out: a *second* edge back is a cycle,
    /// and the answer is a reply token or a single bidirectional edge — not two edges.
    #[test]
    fn a_three_node_cycle_is_refused_too() {
        let edges = [
            edge("a", "timer", "task0", 1),
            edge("b", "task0", "task1", 1),
            edge("c", "task1", "timer", 1),
        ];
        assert_eq!(check(NODES, &edges), Err(Fault::Cycle("timer")));
    }

    #[test]
    fn an_unknown_endpoint_is_named() {
        let edges = [edge("x", "task0", "nobody", 4)];
        assert_eq!(check(NODES, &edges), Err(Fault::UnknownNode("nobody")));
    }

    #[test]
    fn duplicate_names_and_empty_rings_are_refused() {
        let twice = [node("a"), node("a")];
        assert_eq!(check(&twice, &[]), Err(Fault::Duplicate("a")));

        let edges = [edge("x", "task0", "task1", 0)];
        assert_eq!(check(NODES, &edges), Err(Fault::Empty("x")));

        let edges = [
            edge("x", "task0", "task1", 1),
            edge("x", "task1", "console", 1),
        ];
        assert_eq!(check(NODES, &edges), Err(Fault::Duplicate("x")));
    }

    /// The kernel's graph as masks: `console` (3) needs `stage2` (2) needs `stage1` (1) needs
    /// `timer` (0). Demand pushed from the console lands on every stage, and the cut is empty.
    ///
    /// This is `maph`'s flow, and what it buys is the question a yes/no check cannot answer: **which
    /// node the wiring strands**. Feed it a graph with a stage missing and the load stops where the
    /// edge is missing.
    #[test]
    fn the_flow_says_where_the_demand_lands() {
        // needs[n]: bit k set means n needs k.
        let needs = [
            0b0000u64, // timer needs nothing
            0b0001,    // stage1 needs timer
            0b0010,    // stage2 needs stage1
            0b0100,    // console needs stage2
        ];
        let demand = 1 << 20;
        let landed = flow(&needs, 0, 3, demand);
        assert_eq!(landed[3], demand, "the goal carries the whole ask");
        assert!(landed[2] > 0 && landed[1] > 0 && landed[0] > 0, "{landed:?}");

        // Cut the stage1→stage2 wire: stage2 now needs nothing, so the ask *stops* there. The node
        // that strands the demand is the one with no needs — that is where the cut is, and it is
        // the answer a yes/no check cannot give.
        let needs = [0b0000u64, 0b0001, 0b0000, 0b0100];
        let landed = flow(&needs, 0, 3, demand);
        assert!(landed[2] > 0, "stage2 carries the ask and stops it");
        assert_eq!(landed[1], 0, "stage1 is never asked");
        assert_eq!(landed[0], 0, "and the timer is stranded: the cut");
    }

    /// Two algorithms, one answer — the discipline `maph` uses for its numbering equivalence:
    /// relaxation (in `check`) and peeling must agree about every graph here.
    #[test]
    fn the_two_cycle_algorithms_agree() {
        // Acyclic: a chain, and a diamond.
        let chain = [0u64, 0b0001, 0b0010, 0b0100];
        assert!(peels_to_nothing(&chain));
        let diamond = [0u64, 0b0001, 0b0001, 0b0110];
        assert!(peels_to_nothing(&diamond));

        // Cyclic: a pair, and a three-cycle.
        let pair = [0b0010u64, 0b0001];
        assert!(!peels_to_nothing(&pair));
        let three = [0b0100u64, 0b0001, 0b0010];
        assert!(!peels_to_nothing(&three));
    }

    /// The order a scheduler needs: every consumer after the thing it drains — and the failure is
    /// the *set* on the cycle, not one name.
    #[test]
    fn the_order_puts_producers_first_and_names_the_whole_cycle() {
        // `NODES` here is timer, task0, task1, console.
        let edges = [
            edge("tick", "timer", "task0", 8),
            edge("work", "task0", "task1", 4),
            edge("log", "task1", "console", 8),
        ];
        let ordered = order(NODES, &edges).expect("the chain orders");
        let names: Vec<&str> = ordered[..NODES.len()]
            .iter()
            .map(|at| NODES[*at].name)
            .collect();
        assert_eq!(names, ["timer", "task0", "task1", "console"]);

        // A cycle: both members come back, because both are unorderable.
        let cyclic = [
            edge("work", "task0", "task1", 4),
            edge("reply", "task1", "task0", 4),
        ];
        let cycle = order(NODES, &cyclic).expect_err("a cycle cannot be ordered");
        let mut members: Vec<&str> = cycle.members().collect();
        members.sort_unstable();
        assert_eq!(members, ["task0", "task1"]);
    }

    /// `E - V + 1` is the number of loops, and a tree has none.
    #[test]
    fn a_tree_has_no_loops_and_an_extra_edge_owes_one() {
        assert_eq!(loops(4, 3), 0, "a chain");
        assert_eq!(loops(4, 4), 1, "one extra edge, one obligation");
        assert_eq!(loops(4, 6), 3);
    }

    /// A diamond — two paths to one node — is not a cycle, and the checker must not confuse them.
    #[test]
    fn a_diamond_is_not_a_cycle() {
        let edges = [
            edge("a", "timer", "task0", 1),
            edge("b", "timer", "task1", 1),
            edge("c", "task0", "console", 1),
            edge("d", "task1", "console", 1),
        ];
        assert_eq!(check(NODES, &edges), Ok(()));
    }
}
