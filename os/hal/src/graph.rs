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
