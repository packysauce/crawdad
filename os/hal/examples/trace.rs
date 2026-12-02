//! Run the kernel's two-task program on the host, with the scheduler traced.
//!
//! This is the host rung of the harness ladder: the same `Task`, `Ticker` and `Scheduler` the
//! machine runs, on a real thread, with the `#[cfg_attr(feature = "trace", instrument)]` spans on.
//! The recorder is `tracing-host`, so the file this writes and the one a CPU harness writes are
//! the same format — which is what lets `soc spans` read both.
//!
//! Nothing here is in the kernel's build: `trace` is a host feature, so a target build has no
//! `tracing` dependency, no `Arc` dispatcher, and no atomics to provide.
//!
//! ```sh
//! cargo run --example trace --features trace -- riscv/build/trace/scheduler.json
//! ```

use std::cell::Cell;

use hal::clock::{Clock, ClockDomain, Domain};
use hal::schedule::{Scheduler, Task, Ticker};

/// The machine's core clock, on the host: a name and a rate, exactly as the table declares it.
struct Core;

impl ClockDomain for Core {
    const NAME: &'static str = "core";
    const HZ: u32 = 74_250_000;
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "riscv/build/trace/scheduler.json".to_string());
    let recorder = tracing_host::Trace::start();

    // The program the kernel runs: one task prints and waits, the other waits and prints, so the
    // two interleave on one clock.
    let clock: &'static Clock = Box::leak(Box::new(Clock::new(Core::NAME, Core::HZ)));
    let domain: Domain<'static> = clock.branch();
    let ticker: &'static Ticker<Core> = Box::leak(Box::new(Ticker::new()));
    let scheduler = Scheduler::new(&domain, ticker);

    let greet: &'static Task = Box::leak(Box::new(Task::new()));
    let beat: &'static Task = Box::leak(Box::new(Task::new()));
    let said = Box::leak(Box::new(Cell::new(0u32)));

    greet
        .spawn(async {
            for _ in 0..3 {
                said.set(said.get() + 1);
                ticker.wait(1).await;
            }
        })
        .expect("one future per slot");
    beat.spawn(async {
        for _ in 0..3 {
            ticker.wait(1).await;
            said.set(said.get() + 1);
        }
    })
    .expect("one future per slot");

    let run = scheduler.run(&[greet, beat]);

    recorder.write(&path).expect("the trace file");
    println!(
        "ran {} edges, {} polls, {} prints -> {path}",
        run.edges,
        run.polls,
        said.get()
    );
}
