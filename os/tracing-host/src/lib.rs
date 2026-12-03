//! A host run's spans, written as the file every profiler already reads.
//!
//! The harnesses — the scheduler on a thread, the CPU against a bus with wait states — are the
//! rungs of the ladder that can afford `tracing`: they have an allocator and atomics, which the
//! target does not. What they share is this recorder, so a span written by one is written the
//! same way by the other, and `soc spans` reads both without knowing which produced it.
//!
//! One event stream becomes two things: the console log a person reads while it runs, and a
//! Chrome Trace Event Format file that Perfetto, `chrome://tracing` and `soc spans` all read.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use tracing::{Event, Subscriber};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::Registry;

/// A lane's name, as the trace records it. A `task` field makes lane `n + 1`; this names lane 0.
const DEFAULT_LANE: &str = "scheduler";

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

/// The recorder: install it, run, then write.
///
/// `ph: "X"` — a complete event — needs no pairing: a span records its start when it is created and
/// its duration when it closes, so nesting stays the viewer's problem instead of ours. `tid` is the
/// lane: the number a span carries as `task`, or the scheduler's own lane. A span with no lane of
/// its own inherits the innermost one that has, so a `wait` inside a `poll` stays on the task.
#[derive(Clone)]
pub struct Trace {
    /// What lane 0 is called: the scheduler in one harness, the CPU in another.
    lane0: &'static str,
    state: Arc<Mutex<Recorded>>,
}

impl Default for Trace {
    fn default() -> Self {
        Trace::named(DEFAULT_LANE)
    }
}

impl Trace {
    /// A recorder whose lane 0 is named for this harness, without installing it.
    pub fn named(lane0: &'static str) -> Trace {
        Trace {
            lane0,
            state: Arc::new(Mutex::new(Recorded::default())),
        }
    }

    /// Install a subscriber that logs to stderr and records for [`Trace::write`].
    ///
    /// Panics if a subscriber is already installed: a harness records one run, and silently
    /// recording nothing is the failure this exists to prevent.
    pub fn start() -> Trace {
        Trace::start_named(DEFAULT_LANE)
    }

    /// The same, with lane 0 named for the harness that is recording.
    pub fn start_named(lane0: &'static str) -> Trace {
        let trace = Trace::named(lane0);
        let subscriber = Registry::default()
            .with(
                tracing_subscriber::fmt::layer()
                    .with_target(false)
                    .with_writer(std::io::stderr),
            )
            .with(trace.clone());
        tracing::subscriber::set_global_default(subscriber).expect("one recorder per process");
        trace
    }

    /// The trace as JSON: an array of complete events, in the order they closed.
    pub fn json(&self) -> String {
        let state = self.state.lock().expect("the recorder is not poisoned");
        let epoch = state.epoch.unwrap_or_else(Instant::now);
        let mut out = String::from("[\n");

        // A track with no name is a row of bars nobody can read, so the lanes are named first:
        // `thread_name` is the metadata every viewer understands.
        let mut lanes: Vec<u64> = state.done.iter().map(|span| span.lane).collect();
        lanes.sort_unstable();
        lanes.dedup();
        for lane in lanes {
            let name = if lane == 0 {
                self.lane0.to_string()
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
                "  {{\"name\":\"{}\",\"cat\":\"crawdad\",\"ph\":\"X\",\"ts\":{ts},\"dur\":{dur},\
                 \"pid\":1,\"tid\":{},\"args\":{{\"detail\":\"{}\"}}}}",
                span.name, span.lane, span.detail
            ));
        }
        out.push_str("\n]\n");
        out
    }

    /// Write the trace, making the directory if it is not there.
    pub fn write(&self, path: &str) -> std::io::Result<()> {
        if let Some(parent) = std::path::Path::new(path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(path, self.json())
    }
}

/// The numbers a span carries, as a lane and a detail string.
#[derive(Default)]
struct Fields {
    lane: u64,
    edge: Option<u64>,
    detail: Option<String>,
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

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "detail" {
            self.detail = Some(value.to_string());
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "detail" {
            self.detail = Some(format!("{value:?}").trim_matches('"').to_string());
        }
    }
}

impl<S> Layer<S> for Trace
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let mut fields = Fields::default();
        attrs.record(&mut fields);
        let mut state = self.state.lock().expect("the recorder is not poisoned");
        if fields.lane == 0 {
            if let Some(current) = ctx.lookup_current() {
                fields.lane = state.open.get(&current.id()).map_or(0, |open| open.lane);
            }
        }
        let now = Instant::now();
        state.epoch.get_or_insert(now);
        let detail = fields.detail.or_else(|| {
            fields
                .edge
                .map(|edge| format!("edge {edge}"))
        });
        state.open.insert(
            id.clone(),
            Open {
                start: now,
                name: attrs.metadata().name(),
                lane: fields.lane,
                detail: detail.unwrap_or_default(),
            },
        );
    }

    fn on_close(&self, id: Id, _: Context<'_, S>) {
        let mut state = self.state.lock().expect("the recorder is not poisoned");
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
        let mut state = self.state.lock().expect("the recorder is not poisoned");
        let now = Instant::now();
        state.epoch.get_or_insert(now);
        state.done.push(Complete {
            name: "event",
            lane: fields.lane + 1,
            start: now,
            duration: Duration::ZERO,
            detail: fields.detail.unwrap_or_else(|| {
                // The same fallback a span gets: a bus method that only knows its cost says so.
                fields
                    .edge
                    .map(|edge| format!("edge {edge}"))
                    .unwrap_or_else(|| event.metadata().name().to_string())
            }),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trace is the file, not a private structure: an array of complete events with a lane on
    /// each one, and the metadata that names those lanes.
    #[test]
    fn spans_become_complete_events_with_named_lanes() {
        let trace = Trace::start();
        tracing::info_span!("poll", task = 0u64, edge = 7u64).in_scope(|| {});
        let json = trace.json();
        assert!(json.starts_with("[\n"), "{json}");
        assert!(json.trim_end().ends_with(']'));
        assert!(json.contains("\"ph\":\"M\""), "the lane is named: {json}");
        assert!(json.contains("\"name\":\"poll\""), "{json}");
        assert!(json.contains("\"tid\":1"), "task 0 is lane 1: {json}");
        assert!(json.contains("\"detail\":\"edge 7\""), "{json}");
        // It is JSON, and the picture's reader agrees with it.
        assert_eq!(json.matches("\"ph\":\"X\"").count(), 1);
    }
}
