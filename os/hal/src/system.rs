//! The system's message graph, once.
//!
//! The kernel declares it, `soc` draws it, and both read the same two slices — because a topology
//! that exists in a source file *and* in a diagram is two topologies. This is the OS's structure
//! rather than a machine's, which is why it lives beside [`crate::graph`] and [`crate::link`] and
//! not in the machine table: the table says where the hardware is, and this says what runs on it.
//!
//! The checks run in the compiler:
//!
//! - [`crate::graph::check`] — endpoints, names, capacities, no cycle;
//! - [`ORDER`] — the topological order a scheduler needs, so a producer starts before the consumer
//!   that drains it, and a cycle fails *here* rather than at boot.
//!
//! What it deliberately does not decide is the *type* of each link. An edge is `Tick` or `Work`, and
//! those are the kernel's vocabulary; the graph is about shape. A future lowering would generate the
//! `Link<T, N>` statics from this table — that is the one thing here still written by hand.

use crate::graph::{check, edge, node, order, Edge, Node};

/// The nodes. Names are the identities every error message uses.
pub const NODES: &[Node] = &[
    node("timer"),
    node("keyboard"),
    node("stage1"),
    node("stage2"),
    node("console"),
];

/// The edges: a chain from the timer to the console, with no reply path.
pub const EDGES: &[Edge] = &[
    edge("tick", "timer", "stage1", 8),
    // A second producer into the same node. Legal and cheap: an edge is one `from` and one `to`, and
    // `Link` is single-producer/single-consumer, so a *node* with two input rings is two links with
    // one reader each — no lock, no merge machinery. Worth having in the graph early, because the
    // day it is not cheap is the day the shape is wrong.
    edge("key", "keyboard", "stage1", 8),
    edge("work", "stage1", "stage2", 4),
    edge("log", "stage2", "console", 8),
];

/// A cycle does not compile.
const _: () = match check(NODES, EDGES) {
    Ok(()) => (),
    Err(_) => panic!("the system's message graph is not a graph"),
};

/// The order a scheduler starts things in: every consumer after what it drains.
///
/// Computed by peeling rather than written down, so it cannot drift from [`EDGES`], and a cycle
/// makes this a compile error in the *same* place the check fails.
pub const ORDER: [usize; 5] = match order(NODES, EDGES) {
    Ok(ordered) => [ordered[0], ordered[1], ordered[2], ordered[3], ordered[4]],
    Err(_) => panic!("the system's message graph has a cycle, so it has no start order"),
};

/// The order as names, for a log line or a test.
pub const ORDER_NAMES: [&str; 5] = [
    NODES[ORDER[0]].name,
    NODES[ORDER[1]].name,
    NODES[ORDER[2]].name,
    NODES[ORDER[3]].name,
    NODES[ORDER[4]].name,
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::loops;

    /// The graph the kernel actually runs, checked here so a change to it fails in `cargo test`
    /// and in the compiler rather than in QEMU.
    #[test]
    fn the_system_graph_is_a_merge_and_then_a_chain() {
        assert_eq!(check(NODES, EDGES), Ok(()));
        // Two producers, one consumer: both come before the node that drains them.
        assert_eq!(
            ORDER_NAMES,
            ["timer", "keyboard", "stage1", "stage2", "console"]
        );
        assert_eq!(loops(NODES.len(), EDGES.len()), 0, "a tree owes no loop checks");
    }

    /// The merge is a node with two input links, which is the shape the check has to allow: the
    /// single-consumer rule is per *link*, and a second edge into one node does not break it.
    #[test]
    fn two_edges_into_one_node_is_not_a_problem() {
        let into_stage1: Vec<&str> = EDGES
            .iter()
            .filter(|e| e.to == "stage1")
            .map(|e| e.name)
            .collect();
        assert_eq!(into_stage1, ["tick", "key"]);
    }

    /// Every edge's endpoints are names the order can be used with, which is what makes `ORDER`
    /// worth computing: a scheduler indexes tasks by it.
    #[test]
    fn every_endpoint_has_a_position_in_the_order() {
        for e in EDGES {
            assert!(ORDER_NAMES.contains(&e.from), "{} is not in the order", e.from);
            assert!(ORDER_NAMES.contains(&e.to), "{} is not in the order", e.to);
        }
    }
}
