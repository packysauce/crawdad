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

use soc::plot::{Bar, Figure, Lane, Plot, Timeline};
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

/// A trace: what happened, and what the lanes are called.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trace {
    pub events: Vec<Event>,
    /// Lane names, from the trace's own `thread_name` metadata.
    pub lanes: BTreeMap<u64, String>,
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
            "M" => {
                if field(&object, "name").as_deref() == Some("thread_name") {
                    if let Some(name) = field(&object, "args").and_then(|args| arg(&args, "name")) {
                        trace.lanes.insert(lane, name);
                    }
                }
            }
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

    let lanes = trace
        .lanes()
        .into_iter()
        .map(|(id, name)| Lane {
            name,
            bars: trace
                .events
                .iter()
                .filter(|event| event.lane == id)
                .map(|event| Bar {
                    start: event.start,
                    end: event.start + event.duration.max(1.0),
                    // The name is what a bar can hold; the detail goes in the picture's tooltip.
                    label: event.name.clone(),
                    category: category(&event.name),
                })
                .collect(),
        })
        .collect();

    Figure {
        title: "A run, on the host".to_string(),
        caption: format!(
            "{} spans over {} lanes, in µs, from a Chrome trace — the same file Perfetto opens. \
             A bar inside a bar is a span inside a span: the wait is the poll.",
            trace.events.len(),
            trace.lanes().len()
        ),
        plot: Plot::Timeline(Timeline {
            duration: trace.duration(),
            unit: "µs".to_string(),
            lanes,
        }),
    }
}

/// The one-line summary a terminal wants, so the picture is not the only way to read a trace.
pub fn summary(trace: &Trace) -> String {
    let census: Vec<String> = trace
        .census()
        .into_iter()
        .map(|(name, count)| format!("{count}×{name}"))
        .collect();
    format!(
        "{} spans over {} lanes, {:.0} µs: {}",
        trace.events.len(),
        trace.lanes().len(),
        trace.duration(),
        census.join(", ")
    )
}

/// The trace as a native chat visual: the `vscode-ui` block the Agents window renders in place.
///
/// The same census the picture uses, in the components chat can draw — numbers, a bar per lane,
/// and a table of what each lane did. A trace is worth looking at before it is worth drawing, and
/// this is the cheapest surface that shows it.
pub fn ui(trace: &Trace) -> String {
    let lanes = trace.lanes();
    let kinds = trace.census();

    // The poll spans carry the scheduler's own edge number; the last one is how far the run got.
    let edges = trace
        .events
        .iter()
        .filter_map(|event| event.detail.strip_prefix("edge "))
        .filter_map(|edge| edge.parse::<u64>().ok())
        .max();

    let mut out = String::from("```vscode-ui\n");
    out.push_str("<Columns>\n");
    out.push_str(&format!(
        "  <Metric label=\"spans\" value=\"{}\" />\n",
        trace.events.len()
    ));
    out.push_str(&format!("  <Metric label=\"lanes\" value=\"{}\" />\n", lanes.len()));
    if let Some(edges) = edges {
        out.push_str(&format!(
            "  <Metric label=\"last edge\" value=\"{edges}\" />\n"
        ));
    }
    out.push_str(&format!(
        "  <Metric label=\"wall time\" value=\"{:.0} µs\" />\n",
        trace.duration()
    ));
    out.push_str("</Columns>\n");

    out.push_str("<BarChart title=\"spans per lane\" unit=\"spans\">\n");
    for (id, name) in lanes.iter().take(24) {
        let count = trace
            .events
            .iter()
            .filter(|event| event.lane == *id)
            .count();
        out.push_str(&format!(
            "  <Bar label=\"{}\" value=\"{count}\" />\n",
            escape(&name)
        ));
    }
    out.push_str("</BarChart>\n");

    out.push_str("<Table caption=\"what each lane did\">\n");
    out.push_str("  <Column>lane</Column>\n");
    for (kind, _) in kinds.iter().take(10) {
        out.push_str(&format!("  <Column align=\"end\">{kind}</Column>\n"));
    }
    for (id, name) in lanes.iter().take(12) {
        out.push_str("  <Row>\n");
        out.push_str(&format!("    <Cell>{}</Cell>\n", escape(&name)));
        for (kind, _) in kinds.iter().take(10) {
            let count = trace
                .events
                .iter()
                .filter(|event| event.lane == *id && event.name == *kind)
                .count();
            out.push_str(&format!("    <Cell>{count}</Cell>\n"));
        }
        out.push_str("  </Row>\n");
    }
    out.push_str("</Table>\n");
    out.push_str("```");
    out
}

/// A standalone fragment: the picture, then the summary under it.
pub fn page(trace: &Trace) -> String {
    format!(
        "<style>\n{}{}{DOC_CSS}</style>\n<div class=\"frag\">\n{}</div>\n<p class=\"note\">{}</p>\n",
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

/// A value going into an attribute or a cell: the components read plain text, so the five
/// characters the block's own syntax uses have to travel as entities.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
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

    /// The chat block is the same census, and it is a *whole* block: a fenced visual with a row
    /// per lane — an empty table is the failure mode a reader notices first.
    #[test]
    fn the_chat_block_has_a_row_per_lane() {
        let trace = parse(TRACE);
        let block = ui(&trace);
        assert!(block.starts_with("```vscode-ui\n"), "{block}");
        assert!(block.trim_end().ends_with("```"));
        assert_eq!(block.matches("<Row>").count(), trace.lanes().len());
        assert!(block.contains("<Cell>task 0</Cell>"));
        // `<Columns>` starts with `<Column` too; one aligned column per kind, plus the lane.
        assert_eq!(block.matches("<Column ").count(), trace.census().len());
        assert!(block.contains("<Column>lane</Column>"));
        assert!(block.contains("<Metric label=\"spans\" value=\"3\" />"));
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
