//! Run the kernel's two-task program on the host, with the scheduler traced.
//!
//! This is the host rung of the harness ladder: the same `Task`, `Ticker` and `Scheduler` the
//! machine runs, on a real thread, with the `#[cfg_attr(feature = "trace", instrument)]` spans on.
//! One event stream becomes two things — the console log a person reads, and a Chrome Trace Event
//! Format file that Perfetto, `chrome://tracing` and `soc trace` all read.
//!
//! Nothing here is in the kernel's build: `trace` is a host feature, so a target build has no
//! `tracing` dependency, no `Arc` dispatcher, and no atomics to provide.
//!
//! ```sh
//! cargo run --example trace --features trace -- riscv/build/trace/scheduler.json
//! ```

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hal::clock::{Clock, ClockDomain, Domain};
use hal::schedule::{Scheduler, Task, Ticker};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use tracing::{Event, Subscriber};
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::Registry;

/// The machine's core clock, on the host: a name and a rate, exactly as the table declares it.
struct Core;

impl ClockDomain for Core {
    const NAME: &'static str = "core";
    const HZ: u32 = 74_250_000;
}

/// Everything the layer records, behind one lock so a cloned handle can write the file.
#[derive(Default)]
struct Recorded {
    epoch: Option<Instant>,
    done: Vec<Complete>,
    open: HashMap<Id, Open>,
}

struct Open {
    start: Instant,
    name: &'static str,
    lane: u64,
    detail: String,
}

struct Complete {
    name: &'static str,
    lane: u64,
    start: Instant,
    duration: Duration,
    detail: String,
}

/// A [`Layer`] that turns spans into Chrome Trace Event Format when the run ends.
///
/// `ph: "X"` — a complete event — is the one shape that needs no pairing: a span records its start
/// when it is created and its duration when it closes, so nesting stays the viewer's problem
/// instead of ours. `tid` is the lane: the task index the scheduler recorded, so a viewer draws
/// one track per task without being told what a task is.
#[derive(Clone, Default)]
struct Chrome {
    state: Arc<Mutex<Recorded>>,
}

impl Chrome {
    /// The trace as JSON: an array of complete events, in the order they closed.
    fn finish(&self) -> String {
        let state = self.state.lock().expect("the layer is not poisoned");
        let epoch = state.epoch.unwrap_or_else(Instant::now);
        let mut out = String::from("[\n");
        // A track with no name is a row of bars nobody can read: the metadata event is the
        // standard way to name one, and every viewer reads it.
        let mut lanes: Vec<u64> = state.done.iter().map(|span| span.lane).collect();
        lanes.sort_unstable();
        lanes.dedup();
        for lane in lanes {
            let name = if lane == 0 {
                "scheduler".to_string()
            } else {
                format!("task {}", lane - 1)
            };
            out.push_str(&format!(
                "  {{\"name\":\"thread_name\",\"ph\":\"M\",\"pid\":1,\"tid\":{lane},\
                 \"args\":{{\"name\":\"{name}\"}}}},\n"
            ));
        }
        for (index, span) in state.done.iter().enumerate() {
            if index > 0 {
                out.push_str(",\n");
            }
            let ts = span.start.duration_since(epoch).as_micros();
            let dur = span.duration.as_micros().max(1);
            out.push_str(&format!(
                "  {{\"name\":\"{}\",\"cat\":\"crawdad\",\"ph\":\"X\",\"ts\":{ts},\
                 \"dur\":{dur},\"pid\":1,\"tid\":{},\"args\":{{\"detail\":\"{}\"}}}}",
                span.name, span.lane, span.detail
            ));
        }
        out.push_str("\n]\n");
        out
    }
}

/// Pulls the numbers a span carries into a lane and a detail string.
#[derive(Default)]
struct Fields {
    lane: u64,
    edge: Option<u64>,
}

impl Visit for Fields {
    fn record_u64(&mut self, field: &Field, value: u64) {
        match field.name() {
            // Lane 0 is the scheduler itself; task `n` is lane `n + 1`.
            "task" => self.lane = value + 1,
            "edge" => self.edge = Some(value),
            _ => {}
        }
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.record_u64(field, value as u64);
    }

    fn record_debug(&mut self, _: &Field, _: &dyn std::fmt::Debug) {}
}

impl<S> Layer<S> for Chrome
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let mut fields = Fields::default();
        attrs.record(&mut fields);
        let mut state = self.state.lock().expect("the layer is not poisoned");
        // A `wait` inside a poll is on the task's lane, not the scheduler's: the innermost span that
        // named a task is the lane, and everything under it inherits.
        if fields.lane == 0 {
            if let Some(current) = ctx.lookup_current() {
                fields.lane = state.open.get(&current.id()).map_or(0, |open| open.lane);
            }
        }
        let now = Instant::now();
        state.epoch.get_or_insert(now);
        state.open.insert(
            id.clone(),
            Open {
                start: now,
                name: attrs.metadata().name(),
                lane: fields.lane,
                detail: fields.edge.map(|edge| format!("edge {edge}")).unwrap_or_default(),
            },
        );
    }

    fn on_close(&self, id: Id, _: Context<'_, S>) {
        let mut state = self.state.lock().expect("the layer is not poisoned");
        if let Some(open) = state.open.remove(&id) {
            state.done.push(Complete {
                name: open.name,
                lane: open.lane,
                start: open.start,
                duration: open.start.elapsed(),
                detail: open.detail,
            });
        }
    }

    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let mut fields = Fields::default();
        event.record(&mut fields);
        let mut state = self.state.lock().expect("the layer is not poisoned");
        let now = Instant::now();
        state.epoch.get_or_insert(now);
        state.done.push(Complete {
            name: "event",
            lane: fields.lane + 1,
            start: now,
            duration: Duration::ZERO,
            detail: event.metadata().name().to_string(),
        });
    }
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "riscv/build/trace/scheduler.json".to_string());

    let chrome = Chrome::default();
    let subscriber = Registry::default()
        .with(tracing_subscriber::fmt::layer().with_target(false))
        .with(chrome.clone());
    tracing::subscriber::set_global_default(subscriber).expect("a single subscriber");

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

    if let Some(parent) = std::path::Path::new(&path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&path, chrome.finish()).expect("the trace file");
    println!(
        "ran {} edges, {} polls, {} prints -> {path}",
        run.edges,
        run.polls,
        said.get()
    );
}
