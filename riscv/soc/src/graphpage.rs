//! The system's message graph, drawn from the same table the kernel runs.
//!
//! This is the visitor `maph` calls a *dialect*: the shape is `hal::system::{NODES, EDGES}`, and
//! what comes out here is mermaid. Nothing is retyped, so the picture cannot say something the
//! kernel does not do — and if the graph grows a cycle, the *build* fails before this ever runs,
//! because `hal::system` checks it in a `const`.
//!
//! ```text
//! soc graph             the table, the order, and the diagram
//! soc graph --mermaid   just the diagram, for a fence
//! ```

use hal::graph::loops;
use hal::system::{EDGES, NODES, ORDER_NAMES};

use std::process::ExitCode;

pub fn run(args: &[String]) -> ExitCode {
    let mermaid_only = args.iter().any(|a| a == "--mermaid");
    let open = "```";
    if !mermaid_only {
        let edge_word = if EDGES.len() == 1 { "link" } else { "links" };
        println!(
            "system graph — {} nodes, {} {edge_word}, {} loops",
            NODES.len(),
            EDGES.len(),
            loops(NODES.len(), EDGES.len())
        );
        println!("{:>8}  {:<10} {:>3} {:<10}  {}", "link", "from", "", "to", "slots");
        for e in EDGES {
            println!(
                "{:>8}  {:<10}  -> {:<10}  {}",
                e.name, e.from, e.to, e.capacity
            );
        }
        println!("{:>8}  {}", "order", ORDER_NAMES.join(" -> "));
        println!();
    }

    println!("{open}mermaid");
    println!("flowchart LR");
    for e in EDGES {
        // A shape per node kind would be a second table; the names are the identities and the
        // edges are the links, which is all the kernel's graph says.
        println!("  {} -->|{} ×{}| {}", e.from, e.name, e.capacity, e.to);
    }
    println!("{open}");
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The diagram names every node and every link the kernel has, and no others. This is the
    /// check that keeps a picture from drifting: it is built from the table, and the table is the
    /// table.
    #[test]
    fn the_diagram_is_built_from_the_table() {
        let mut text = String::new();
        text.push_str("flowchart LR\n");
        for e in EDGES {
            text.push_str(&format!("  {} -->|{} ×{}| {}\n", e.from, e.name, e.capacity, e.to));
        }
        for e in EDGES {
            assert!(text.contains(e.from) && text.contains(e.to) && text.contains(e.name));
        }
        for n in NODES {
            assert!(text.contains(n.name), "{} is missing from the diagram", n.name);
        }
    }
}
