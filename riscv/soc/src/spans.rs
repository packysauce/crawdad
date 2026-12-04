//! A span trace, read: Chrome Trace Event Format in, a picture and a summary out.
//!
//! The trace is the *standard* artefact — `tracing` on the host writes it, Perfetto and
//! `chrome://tracing` open it, and this job reads it — so the sequence diagram a page shows and
//! the timeline a person scrubs are the same file, not two renderings that agree by accident.
//!
//! Not to be confused with [`crate::trace`], which reads the *bench* trace the RTL benches write.
//! Two different files, two different questions: this one answers "what ran, and for how long".
//!
//! The parser reads the shape we write: a JSON array of flat objects, one per line, whose values
//! are strings, numbers or a flat `args` object. That is deliberately less than JSON: a general
//! parser here would be a dependency and a parser to test, and the file has exactly one producer.

use std::collections::BTreeMap;

use soc::plot::{Bar, Figure, Lane, Level, Plot, Timeline, Wave};
use soc::roles::Category;

/// The fragment vocabulary, so a trace page is the same page as its neighbours.
const DOC_CSS: &str = include_str!("views/doc.css");

/// One span or instant, as much of it as a picture needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub name: String,
    pub detail: String,
    pub start: f64,
    pub duration: f64,
    pub lane: u64,
}

/// A trace: what happened, what the lanes are called, and what the numbers are in.
#[derive(Clone, Debug, PartialEq)]
pub struct Trace {
    pub events: Vec<Event>,
    /// Lane names, from the trace's own `thread_name` metadata.
    pub lanes: BTreeMap<u64, String>,
    /// What the timestamps are in. A host run counts wall clock; the hardware counts cycles, and
    /// says so with a `clock` metadata event because Chrome's format has no unit of its own.
    pub unit: String,
}

impl Default for Trace {
    fn default() -> Self {
        Trace {
            events: Vec::new(),
            lanes: BTreeMap::new(),
            // A trace that says nothing about its unit came from a host run, which counts µs.
            unit: "µs".to_string(),
        }
    }
}

impl Trace {
    /// The span of time covered, in the trace's units.
    pub fn duration(&self) -> f64 {
        self.events
            .iter()
            .map(|event| event.start + event.duration)
            .fold(0.0, f64::max)
    }

    /// The lanes in the order they should be read.
    pub fn lanes(&self) -> Vec<(u64, String)> {
        let mut lanes: Vec<(u64, String)> = self
            .lanes
            .iter()
            .map(|(id, name)| (*id, name.clone()))
            .collect();
        for event in &self.events {
            if !lanes.iter().any(|(id, _)| *id == event.lane) {
                lanes.push((event.lane, format!("lane {}", event.lane)));
            }
        }
        lanes.sort_by_key(|(id, _)| *id);
        lanes
    }

    /// How many of each kind, in the order they first appear.
    pub fn census(&self) -> Vec<(&str, usize)> {
        let mut kinds: Vec<(&str, usize)> = Vec::new();
        for event in &self.events {
            match kinds.iter_mut().find(|(name, _)| *name == event.name) {
                Some((_, count)) => *count += 1,
                None => kinds.push((&event.name, 1)),
            }
        }
        kinds
    }
}

/// Read a trace.
pub fn parse(text: &str) -> Trace {
    let mut trace = Trace::default();
    for object in objects(text) {
        let phase = field(&object, "ph").unwrap_or_default();
        let lane = field(&object, "tid")
            .and_then(|tid| tid.parse::<u64>().ok())
            .unwrap_or(0);
        match phase.as_str() {
            // `M` names a track; `thread_name` is the standard one every viewer reads.
            "M" => match field(&object, "name").as_deref() {
                Some("thread_name") => {
                    if let Some(name) = field(&object, "args").and_then(|args| arg(&args, "name")) {
                        trace.lanes.insert(lane, name);
                    }
                }
                // Ours, because the format has no unit: a host run writes nothing and keeps the
                // default, and the hardware says `cycles`.
                Some("clock") => {
                    if let Some(unit) = field(&object, "args").and_then(|args| arg(&args, "unit")) {
                        trace.unit = unit;
                    }
                }
                _ => {}
            },
            _ => trace.events.push(Event {
                name: field(&object, "name").unwrap_or_default(),
                detail: field(&object, "args")
                    .and_then(|args| arg(&args, "detail"))
                    .unwrap_or_default(),
                start: number(&object, "ts"),
                duration: number(&object, "dur"),
                lane,
            }),
        }
    }
    trace
}

/// The trace as the picture a page shows: one lane per track, one bar per span.
pub fn figure(trace: &Trace) -> Figure {
    let census = trace.census();
    let category = |name: &str| {
        census
            .iter()
            .position(|(kind, _)| *kind == name)
            .map(Category::nth)
            .unwrap_or(Category::One)
    };

    // One lane means the run had one actor and several kinds of step — a CPU fetch against a bus
    // is that shape — so the sections are the kinds. More than one lane and the lanes are the
    // story, the way a scheduler's tasks are.
    let grouped: Vec<(u64, String)> = {
        let lanes = trace.lanes();
        if lanes.len() <= 1 {
            trace
                .census()
                .into_iter()
                .enumerate()
                .map(|(index, (name, _))| (index as u64, name.to_string()))
                .collect()
        } else {
            lanes
        }
    };

    let lanes = grouped
        .into_iter()
        .map(|(id, name)| {
            let mut bars: Vec<Bar> = trace
                .events
                .iter()
                .filter(|event| if trace.lanes().len() <= 1 {
                    event.name == name
                } else {
                    event.lane == id
                })
                .map(|event| Bar {
                    start: event.start,
                    end: event.start + event.duration.max(1.0),
                    // The name is what a bar can hold; the detail is what it was about.
                    label: event.name.clone(),
                    detail: event.detail.clone(),
                    category: category(&event.name),
                })
                .collect();
            // A span is written when it closes, so a `wait` arrives before the `poll` above it.
            // Every renderer wants them the way they happened.
            bars.sort_by(|a, b| {
                a.start
                    .partial_cmp(&b.start)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(b.end.partial_cmp(&a.end).unwrap_or(std::cmp::Ordering::Equal))
            });
            Lane { name, bars }
        })
        .collect();

    Figure {
        title: "A run, on the host".to_string(),
        caption: format!(
            "{} spans over {} lanes, in {}, from a Chrome trace — the same file Perfetto opens. \
             A bar inside a bar is a span inside a span: the wait is the poll.",
            trace.events.len(),
            trace.lanes().len(),
            trace.unit
        ),
        plot: Plot::Timeline(Timeline {
            duration: trace.duration(),
            unit: trace.unit.clone(),
            lanes,
        }),
    }
}

/// The one-line summary a terminal wants, so the picture is not the only way to read a trace.
/// The trace as folded stacks: `instr;verb;bus.read32 27`.
///
/// A Chrome trace says when each span ran, not what contained what — nesting is a fact about the
/// timestamps, so it is recovered here: a span is inside the innermost one that started before it
/// and ends after it. A flamegraph is then the aggregate of those paths, which is the question a
/// timeline cannot answer: not "what happened next" but "where did the time go".
pub fn fold(trace: &Trace, weigh_by_time: bool) -> Vec<String> {
    let mut events: Vec<&Event> = trace.events.iter().filter(|e| e.duration > 0.0).collect();
    events.sort_by(|a, b| {
        a.start
            .total_cmp(&b.start)
            .then(b.duration.total_cmp(&a.duration))
    });

    let mut totals: BTreeMap<String, u64> = BTreeMap::new();
    let mut stack: Vec<&Event> = Vec::new();
    for event in events {
        while let Some(top) = stack.last() {
            let inside = top.start <= event.start
                && event.start + event.duration <= top.start + top.duration;
            if inside {
                break;
            }
            stack.pop();
        }
        stack.push(event);
        let path: Vec<&str> = stack.iter().map(|e| e.name.as_str()).collect();
        let weight = if weigh_by_time {
            event.duration.round().max(1.0) as u64
        } else {
            1
        };
        *totals.entry(path.join(";")).or_insert(0) += weight;
    }
    totals
        .into_iter()
        .map(|(path, weight)| format!("{path} {weight}"))
        .collect()
}

/// The flamegraph, as an SVG document.
///
/// A self-contained picture of the same trace: every frame is a call path, its width the share of
/// the weight that path holds. Counted rather than timed by default — a span's duration in a host
/// run is wall clock, which for a simulator is mostly noise — so the picture answers "how often"
/// until the bus records its cycle cost and there is something better to weigh by.
#[cfg(feature = "std")]
pub fn flame(trace: &Trace, title: &str) -> Result<String, String> {
    let folded = fold(trace, false);
    if folded.is_empty() {
        return Err("no spans to draw".to_string());
    }
    let mut options = inferno::flamegraph::Options::default();
    options.title = title.to_string();
    options.count_name = "spans".to_string();
    let mut svg: Vec<u8> = Vec::new();
    inferno::flamegraph::from_lines(
        &mut options,
        folded.iter().map(String::as_str),
        &mut svg,
    )
    .map_err(|e| format!("inferno: {e}"))?;
    let svg = String::from_utf8(svg).map_err(|e| format!("inferno wrote non-utf8: {e}"))?;
    Ok(scoped(&svg))
}

/// The flamegraph's stylesheet, confined to the flamegraph.
///
/// inferno writes `text { font-family: monospace; font-size: 12px }` and a `.hide` class with no
/// scope at all, which is correct for a standalone document and wrong for one this page embeds:
/// an inline `<svg>`'s `<style>` applies to the whole document, so that one rule would restyle
/// every label on the page. The root gets an id and the bare selectors are put under it.
pub fn scoped(svg: &str) -> String {
    const ID: &str = "flamegraph";
    let Some(open) = svg.find("<svg ") else {
        return svg.to_string();
    };
    let Some(after) = svg[open..].find('>').map(|at| open + at) else {
        return svg.to_string();
    };
    let mut out = String::with_capacity(svg.len() + 32);
    out.push_str(&svg[..after]);
    out.push_str(" id=\"");
    out.push_str(ID);
    out.push('"');
    out.push_str(&svg[after..]);
    for selector in ["text {", ".hide {", ".parent {"] {
        let scoped = format!("#{ID} {selector}");
        out = out.replace(selector, &scoped);
    }
    out
}

pub fn summary(trace: &Trace) -> String {
    let census: Vec<String> = trace
        .census()
        .into_iter()
        .map(|(name, count)| format!("{count}×{name}"))
        .collect();
    format!(
        "{} spans over {} lanes, {:.0} {}: {}",
        trace.events.len(),
        trace.lanes().len(),
        trace.duration(),
        trace.unit,
        census.join(", ")
    )
}

/// The trace's bus, as a wave: `valid` was high for every transaction, `we` for the writes.
///
/// The spans are already the monitor: a transaction's start and end are its bar, and a wait state
/// is what makes the bar long. This is that, with the nesting dropped so the levels can be read.
pub fn bus_wave(trace: &Trace) -> Figure {
    let bus: Vec<&Event> = trace
        .events
        .iter()
        .filter(|event| event.name.starts_with("bus."))
        .collect();
    let is_write = |name: &str| name.contains("write");
    let line = |name: &str, keep: &dyn Fn(&Event) -> bool| -> Level {
        let highs: Vec<(f64, f64)> = bus
            .iter()
            .filter(|event| keep(event))
            .map(|event| (event.start, event.start + event.duration))
            .collect();
        let note: Vec<String> = bus
            .iter()
            .filter(|event| keep(event))
            .map(|event| {
                if event.detail.is_empty() {
                    event.name.clone()
                } else {
                    event.detail.clone()
                }
            })
            .collect();
        Level {
            name: name.to_string(),
            highs,
            note: note.join(", "),
        }
    };

    let reads = line("read", &|event| !is_write(&event.name));
    let writes = line("write", &|event| is_write(&event.name));
    let valid = Level {
        name: "valid".to_string(),
        highs: bus
            .iter()
            .map(|event| (event.start, event.start + event.duration))
            .collect(),
        note: format!("{} transactions", bus.len()),
    };

    Figure {
        title: "the bus, as lines".to_string(),
        caption: "valid was high for every transaction, read or write; a longer bar is a wait \
                  state, which is what the bus costs."
            .to_string(),
        plot: Plot::Wave(Wave {
            until: trace.duration(),
            unit: trace.unit.clone(),
            rows: vec![valid, reads, writes],
        }),
    }
}

/// The trace as native chat components: the figure's third renderer, over the same model.
pub fn ui(trace: &Trace) -> String {
    soc::plot::native(&figure(trace))
}

/// `soc spans --wave` — the bus lines the trace recorded.
pub fn wave(trace: &Trace) -> String {
    soc::plot::native(&bus_wave(trace))
}

/// The same figure as Mermaid, when the noun has a notation: a schedule is a `gantt`.
pub fn mermaid(trace: &Trace) -> String {
    let figure = figure(trace);
    match soc::plot::mermaid(&figure) {
        Some(text) => format!("```mermaid\n{text}```"),
        None => soc::plot::native(&figure),
    }
}

/// A standalone fragment for the bus lines: the wave drawn, the numbers under it.
pub fn wave_page(trace: &Trace) -> String {
    format!(
        "<style>\n{}{}{DOC_CSS}</style>\n<div class=\"frag\">\n<div class=\"hd\">Follow the bus</div><p class=\"note\">Compare reads, writes and wait states across the recorded trace.</p>{}<p class=\"note\">{}</p></div>\n",
        soc::roles::variables(":root"),
        soc::plot::STYLE,
        soc::plot::svg(&bus_wave(trace)),
        summary(trace)
    )
}

/// A standalone fragment: the picture, then the summary under it.
pub fn page(trace: &Trace) -> String {
    format!(
        "<style>\n{}{}{DOC_CSS}</style>\n<div class=\"frag\">\n<div class=\"hd\">What ran, and when?</div><p class=\"note\">Follow each lane from left to right. Compare the work with the time spent waiting.</p>{}<p class=\"note\">{}</p></div>\n",
        soc::roles::variables(":root"),
        soc::plot::STYLE,
        soc::plot::svg(&figure(trace)),
        summary(trace)
    )
}

/// Every top-level object in the file, as key/value pairs with the value left as written.
fn objects(text: &str) -> Vec<Vec<(String, String)>> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] != '{' {
            index += 1;
            continue;
        }
        let start = index;
        let mut depth = 0i32;
        let mut in_string = false;
        let mut escaped = false;
        while index < chars.len() {
            let c = chars[index];
            if in_string {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    in_string = false;
                }
            } else if c == '"' {
                in_string = true;
            } else if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    index += 1;
                    break;
                }
            }
            index += 1;
        }
        let end = index.saturating_sub(1).max(start + 1);
        let body: String = chars[start + 1..end].iter().collect();
        out.push(pairs(&body));
    }
    out
}

/// `"key":value` pairs at the top level of one object body.
fn pairs(body: &str) -> Vec<(String, String)> {
    fn push(out: &mut Vec<(String, String)>, text: &mut String) {
        if let Some((key, value)) = text.split_once(':') {
            out.push((
                key.trim().trim_matches('"').to_string(),
                value.trim().to_string(),
            ));
        }
        text.clear();
    }

    let mut out = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for c in body.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            current.push(c);
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                current.push(c);
            }
            '{' | '[' => {
                depth += 1;
                current.push(c);
            }
            '}' | ']' => {
                depth -= 1;
                current.push(c);
            }
            ',' if depth == 0 => push(&mut out, &mut current),
            _ => current.push(c),
        }
    }
    push(&mut out, &mut current);
    out
}

fn field(object: &[(String, String)], key: &str) -> Option<String> {
    object
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.trim_matches('"').to_string())
}

fn number(object: &[(String, String)], key: &str) -> f64 {
    field(object, key)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.0)
}

fn arg(args: &str, key: &str) -> Option<String> {
    let body = args.trim().trim_start_matches('{').trim_end_matches('}');
    field(&pairs(body), key)
}

#[cfg(test)]
mod fold_tests {
    use super::*;

    fn span(name: &str, start: f64, duration: f64) -> Event {
        Event {
            name: name.to_string(),
            detail: String::new(),
            start,
            duration,
            lane: 0,
        }
    }

    /// Nesting is not in the trace: it is implied by the timestamps, and getting it wrong draws a
    /// frame under the wrong parent, which is a picture that lies.
    #[test]
    fn a_span_is_inside_the_innermost_one_that_contains_it() {
        let trace = Trace {
            events: vec![
                span("lw", 0.0, 10.0),
                span("read", 1.0, 5.0),
                span("bus.read32", 2.0, 1.0),
                span("addi", 20.0, 2.0),
            ],
            lanes: BTreeMap::new(),
            unit: "µs".to_string(),
        };
        let folded = fold(&trace, false);
        assert!(folded.contains(&"lw;read;bus.read32 1".to_string()), "{folded:?}");
        assert!(folded.contains(&"addi 1".to_string()), "{folded:?}");
        // The sibling after the load is not under it.
        assert!(!folded.iter().any(|line| line.starts_with("lw;addi")), "{folded:?}");
    }

    /// An inline `<svg>` shares the document's stylesheet, so a bare `text` rule in it restyles
    /// the whole page. The flamegraph is the one artefact here that is somebody else's document.
    #[test]
    fn the_stylesheet_is_confined_to_the_svg() {
        let svg = "<svg width=\"10\"><style>text { font: monospace }.hide { x: y }</style></svg>";
        let scoped = scoped(svg);
        assert!(scoped.contains("<svg width=\"10\" id=\"flamegraph\">"), "{scoped}");
        assert!(scoped.contains("#flamegraph text {"), "{scoped}");
        assert!(!scoped.contains(">text {"), "{scoped}");
    }

    #[test]
    fn the_same_path_adds_up() {
        let trace = Trace {
            events: vec![
                span("lw", 0.0, 10.0),
                span("lw", 20.0, 10.0),
                span("read", 1.0, 5.0),
                span("read", 21.0, 5.0),
            ],
            lanes: BTreeMap::new(),
            unit: "µs".to_string(),
        };
        let folded = fold(&trace, false);
        assert!(folded.contains(&"lw;read 2".to_string()), "{folded:?}");
        assert!(folded.contains(&"lw 2".to_string()), "{folded:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACE: &str = r#"[
  {"name":"thread_name","ph":"M","pid":1,"tid":1,"args":{"name":"task 0"}},
  {"name":"run","cat":"crawdad","ph":"X","ts":0,"dur":40,"pid":1,"tid":0,"args":{"detail":""}},
  {"name":"poll","cat":"crawdad","ph":"X","ts":1,"dur":9,"pid":1,"tid":1,"args":{"detail":"edge 1"}},
  {"name":"wait","cat":"crawdad","ph":"X","ts":2,"dur":3,"pid":1,"tid":1,"args":{"detail":""}}
]"#;

    /// A metadata event names a lane and is not a bar; a trace whose lanes are unnamed is a
    /// picture of rows nobody can read.
    #[test]
    fn a_thread_name_names_a_lane() {
        let trace = parse(TRACE);
        assert_eq!(trace.lanes.get(&1), Some(&"task 0".to_string()));
        assert_eq!(trace.events.len(), 3, "the metadata event is not a span");
        assert_eq!(
            trace.lanes(),
            [(0, "lane 0".to_string()), (1, "task 0".to_string())]
        );
    }

    /// The picture is the trace: every span is a bar, in its own lane, at its own time.
    #[test]
    fn every_span_is_a_bar() {
        let trace = parse(TRACE);
        let figure = figure(&trace);
        let Plot::Timeline(timeline) = &figure.plot else {
            panic!("a trace is a timeline");
        };
        assert_eq!(timeline.duration, 40.0);
        let total: usize = timeline.lanes.iter().map(|lane| lane.bars.len()).sum();
        assert_eq!(total, trace.events.len());
        let task = &timeline.lanes[1];
        assert_eq!(task.name, "task 0");
        assert_eq!((task.bars[0].start, task.bars[0].end), (1.0, 10.0));
        assert_eq!(task.bars[0].label, "poll");
    }

    /// A few spans are a card: one row each, with what the span was about. A chart of three
    /// numbers is a chart of nothing.
    #[test]
    fn a_short_trace_is_a_card() {
        let trace = parse(TRACE);
        let block = ui(&trace);
        assert!(block.starts_with("```vscode-ui\n"), "{block}");
        assert!(block.trim_end().ends_with("```"));
        assert!(block.contains("<Column>about</Column>"), "{block}");
        assert_eq!(block.matches("<Row>").count(), trace.events.len());
        assert!(block.contains("<Cell>task 0 · poll</Cell>"), "{block}");
        assert!(block.contains("<Cell>edge 1</Cell>"), "{block}");
        assert!(!block.contains("<BarChart"), "three spans is not a chart");
    }

    /// A run is a chart: a bar per lane, and a row per lane under it.
    #[test]
    fn a_long_trace_is_a_chart() {
        let mut trace = parse(TRACE);
        for index in 0..5 {
            trace.events.push(Event {
                name: "poll".to_string(),
                detail: format!("edge {index}"),
                start: 10.0 + index as f64,
                duration: 2.0,
                lane: 1,
            });
        }
        let block = ui(&trace);
        assert!(block.contains("<BarChart title=\"spans per lane\""), "{block}");
        assert!(block.contains("<Column>lane</Column>"), "{block}");
        assert_eq!(block.matches("<Row>").count(), trace.lanes().len());
    }

    /// The wave is the handshake the spans recorded: every transaction pulls `valid` high, and
    /// only a write pulls `write` high — the difference between a monitor and a chart.
    #[test]
    fn the_bus_wave_is_the_transactions() {
        let mut trace = parse(TRACE);
        trace.events.push(Event {
            name: "bus.read32".to_string(),
            detail: "0x80000000".to_string(),
            start: 1.0,
            duration: 4.0,
            lane: 1,
        });
        trace.events.push(Event {
            name: "bus.write32".to_string(),
            detail: "0x80000000 <- 0x3".to_string(),
            start: 6.0,
            duration: 2.0,
            lane: 1,
        });
        let figure = bus_wave(&trace);
        let Plot::Wave(wave) = &figure.plot else {
            panic!("a wave");
        };
        let row = |name: &str| wave.rows.iter().find(|row| row.name == name).unwrap();
        assert_eq!(row("valid").highs.len(), 2);
        assert_eq!(row("valid").highs[1], (6.0, 8.0));
        assert_eq!(row("read").highs.len(), 1);
        assert_eq!(row("write").highs.len(), 1);
        assert!(row("write").note.contains("0x3"), "{}", row("write").note);
    }

    #[test]
    fn the_summary_counts_each_kind() {
        let trace = parse(TRACE);
        assert_eq!(
            summary(&trace),
            "3 spans over 2 lanes, 40 µs: 1×run, 1×poll, 1×wait"
        );
    }
}
