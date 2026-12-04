//! `#[machine]` derives the graph from the `match`, so the table cannot drift from the hardware.
//!
//! The state is an enum on purpose: it *is* the register, and everything downstream — the Spade
//! emitter, the cycle-accurate simulator, the trace, the diagram — reads it as a value.

use soc_macros::machine;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Fetch,
    Fetched,
    Act,
    Check,
    Issue,
    Waited,
    Drain,
}

pub struct Ctx {
    pub fetch_fault: bool,
    pub ready: bool,
    pub faulting: bool,
    pub memory: bool,
    pub access_denied: bool,
}

#[machine]
pub fn next(state: State, c: &Ctx) -> State {
    match state {
        State::Fetch => {
            if c.fetch_fault {
                State::Fetch
            } else if c.ready {
                State::Act
            } else {
                State::Fetched
            }
        }
        State::Fetched => if c.ready { State::Act } else { State::Fetched },
        State::Act => {
            if c.faulting {
                State::Fetch
            } else if c.memory {
                State::Check
            } else {
                State::Fetch
            }
        }
        State::Check => if c.access_denied { State::Fetch } else { State::Issue },
        State::Issue => State::Waited,
        State::Waited => if c.ready { State::Drain } else { State::Waited },
        State::Drain => State::Fetch,
    }
}

#[test]
fn the_graph_is_every_state_each_arm_can_return() {
    let rows: Vec<(State, State)> = EDGES.iter().map(|(a, b, _)| (*a, *b)).collect();
    assert!(rows.contains(&(State::Fetch, State::Fetch)), "{rows:?}");
    assert!(rows.contains(&(State::Fetch, State::Fetched)), "{rows:?}");
    assert!(rows.contains(&(State::Fetch, State::Act)), "{rows:?}");
    assert!(rows.contains(&(State::Check, State::Issue)), "{rows:?}");
    assert!(rows.contains(&(State::Drain, State::Fetch)), "{rows:?}");
    // Seven arms, and no row the match does not contain.
    // Fetch 3, Fetched 2, Act 2, Check 2, Issue 1, Waited 2, Drain 1.
    assert_eq!(EDGES.len(), 13, "{rows:?}");
    assert!(EDGES.iter().all(|(_, _, m)| *m == "next"));
}

/// The property the enum gives and a table does not: the arms are exhaustive, so a state added to
/// the enum does not compile until every arm says where it goes.
#[test]
fn every_state_has_an_arm() {
    let sources: Vec<State> = EDGES.iter().map(|(from, _, _)| *from).collect();
    for state in [
        State::Fetch, State::Fetched, State::Act, State::Check,
        State::Issue, State::Waited, State::Drain,
    ] {
        assert!(sources.contains(&state), "{state:?} has no arm");
    }
}
