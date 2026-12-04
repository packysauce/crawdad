//! `#[machine]` derives the graph; the type checker decides what the graph may contain.
//!
//! A proc-macro crate cannot use its own attribute, so the proof lives here: a real module, real
//! transitions, and the `EDGES` the attribute writes beside them.

use soc_macros::machine;

pub struct Fetch { pub pc: u32 }
pub struct Fetched { pub word: u32 }
pub struct Act { pub instr: u32 }

/// Two successors, or one. A successor is a *type*, so a transition to a state that should not
/// follow does not compile.
pub enum After<Stay, Next = Stay> {
    Stay(Stay),
    Next(Next),
}

pub struct Ctx {
    pub fetch_fault: bool,
    pub ready: bool,
    pub rdata: u32,
}

#[machine(trace)]
pub mod core {
    use super::*;

    impl Fetch {
        pub fn advance(self, c: &Ctx) -> After<Fetch, Fetched> {
            if c.fetch_fault {
                After::Stay(self)
            } else if c.ready {
                After::Next(Fetched { word: c.rdata })
            } else {
                After::Stay(self)
            }
        }
    }

    impl Fetched {
        pub fn advance(self, c: &Ctx) -> After<Act> {
            let _ = c;
            After::Next(Act { instr: self.word })
        }
    }

    impl Act {
        pub fn advance(self, c: &Ctx) -> After<Act, Fetch> {
            let _ = c;
            After::Next(Fetch { pc: self.instr })
        }
    }

}

/// The transitions are spans, because the attribute put them there — not because seven people
/// remembered. Same recorder the CPU harness writes, same file `soc spans` reads.
#[test]
fn a_transition_is_a_span_without_anyone_writing_one() {
    let recorder = tracing_host::Trace::start_named("core");
    let c = Ctx {
        fetch_fault: false,
        ready: true,
        rdata: 0x13,
    };
    let _ = Fetch { pc: 0 }.advance(&c);
    let _ = Fetched { word: 0x13 }.advance(&c);

    let path = std::env::temp_dir().join("crawdad-machine-trace.json");
    recorder.write(path.to_str().unwrap()).expect("the trace");
    let text = std::fs::read_to_string(&path).expect("the file");
    assert!(text.contains("\"name\":\"advance\""), "a transition span: {text}");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn the_graph_is_every_successor_a_transition_can_return() {
    let edges = core::EDGES;
    assert_eq!(edges.len(), 5, "{edges:?}");
    assert!(edges.iter().all(|(_, _, m)| *m == "advance"));
}

#[test]
fn fetch_may_hold_or_move_on_and_both_are_rows() {
    let edges = core::EDGES;
    let rows = edges
        .iter()
        .filter(|(from, _, _)| *from == core::State::Fetch)
        .count();
    assert_eq!(rows, 2, "a two-arm `After` on one state is two rows: {edges:?}");
}
