//! The fitter's timing report, read: where the design is deep and what a stage would buy.
//!
//! [`Timing`] is built from the file the tool wrote, never typed: `report_timing`'s shape, worst
//! paths first, each a slack and a list of elements with the delay each one costs. [`Depth`] is
//! *derived* from it, because a count is not a source and should not be able to disagree with one.
//!
//! The one thing this deliberately does not carry is a decision. `slack` is a number; "add a
//! pipeline stage here" is a judgement, and it belongs to whoever reads the picture.

use std::collections::BTreeMap;

/// What one element on a path costs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ElementKind {
    /// A lookup table: a combinational level.
    Lut,
    /// A register: the boundary a pipeline stage is added at.
    Register,
    Memory,
    Dsp,
    Io,
    Other,
}

/// One thing in a path, with the delay it contributes.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub kind: ElementKind,
    pub name: String,
    /// Nanoseconds — the units every fitter's timing report uses, and the units a pipelining
    /// decision is made in.
    pub delay_ns: f64,
    /// How many logic levels this element adds between registers: 0 for a register itself.
    pub levels: u32,
}

/// One timing path, as the fitter reported it.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub from: String,
    pub to: String,
    /// The clock the requirement belongs to.
    pub clock: String,
    /// Positive is met, negative is not: the number that decides whether a stage must move.
    pub slack_ns: f64,
    pub requirement_ns: f64,
    pub elements: Vec<Element>,
}

impl Path {
    /// The delay between the path's registers: what a new stage would split.
    pub fn delay_ns(&self) -> f64 {
        self.elements.iter().map(|element| element.delay_ns).sum()
    }

    /// Logic levels between the registers on this path.
    pub fn levels(&self) -> u32 {
        self.elements.iter().map(|element| element.levels).sum()
    }
}

/// Every path the report carried, worst first.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Timing {
    pub paths: Vec<Path>,
}

impl Timing {
    /// Read a Quartus-style timing report.
    ///
    /// The shape the tools write, and nothing more: `Slack : -0.512`, `From Node : a`, `To Node :
    /// b`, `Clock : clk`, then a table of `; name ; ... ; delay` rows whose last number is that
    /// element's contribution. The parser is deliberately blind to columns and headers: a report
    /// from next year's tool is the same three fields and different prose.
    pub fn parse_report(text: &str) -> Timing {
        let mut timing = Timing::default();
        let mut current: Option<Path> = None;
        for line in text.lines() {
            // `Path #1: Slack : -0.512 ns` — the label is the last thing before the value, so the
            // separator is the final colon and not the first: a heading may carry one of its own.
            let field = |name: &str| -> Option<&str> {
                let rest = line.split_once(name)?.1;
                let rest = rest.trim_start().strip_prefix(':')?;
                Some(rest.trim())
            };
            if let Some(slack) = field("Slack") {
                if let Some(path) = current.take() {
                    timing.paths.push(path);
                }
                current = Some(Path {
                    from: String::new(),
                    to: String::new(),
                    clock: String::new(),
                    slack_ns: slack.trim_end_matches(" ns").parse().unwrap_or(0.0),
                    requirement_ns: 0.0,
                    elements: Vec::new(),
                });
                continue;
            }
            let Some(path) = current.as_mut() else {
                continue;
            };
            if let Some(from) = field("From Node") {
                path.from = from.to_string();
            }
            if let Some(to) = field("To Node") {
                path.to = to.to_string();
            }
            if let Some(clock) = field("Clock") {
                path.clock = clock.to_string();
            }
            if let Some(requirement) = field("Requirement") {
                path.requirement_ns = requirement.trim_end_matches(" ns").parse().unwrap_or(0.0);
            }
            // An element row: `; lcell ; name ; ... ; 0.412`. The cell type decides the kind, and
            // the last number is the delay, which is the only column that does not move.
            let cells: Vec<&str> = line.split(';').map(str::trim).collect();
            if cells.len() >= 4 {
                let Some(delay) = cells
                    .last()
                    .and_then(|last| last.trim_end_matches(" ns").parse::<f64>().ok())
                else {
                    continue;
                };
                if let Some(kind) = element_kind(cells[1]) {
                    path.elements.push(Element {
                        kind,
                        name: cells[2].to_string(),
                        delay_ns: delay,
                        levels: element_levels(cells[1]),
                    });
                }
            }
        }
        if let Some(path) = current {
            timing.paths.push(path);
        }
        timing.paths.sort_by(|a, b| {
            a.slack_ns
                .partial_cmp(&b.slack_ns)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        timing
    }
}

/// How many paths sit at each logic depth: the histogram that says where the design is deep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Depth {
    /// `(levels, paths)`.
    pub buckets: Vec<(u32, u32)>,
}

impl Depth {
    pub fn of(timing: &Timing) -> Depth {
        let mut buckets: BTreeMap<u32, u32> = BTreeMap::new();
        for path in &timing.paths {
            *buckets.entry(path.levels()).or_default() += 1;
        }
        Depth {
            buckets: buckets.into_iter().collect(),
        }
    }
}

/// The cell type a report names, in this repository's vocabulary of resources.
fn element_kind(cell: &str) -> Option<ElementKind> {
    let cell = cell.to_ascii_lowercase();
    if cell.is_empty() || cell.contains("ic (") {
        // An interconnect row: wire, not logic. It has a delay and no level, which is the whole
        // reason a path's delay is not its depth.
        return Some(ElementKind::Other);
    }
    if cell.contains("lcell") || cell.contains("lut") || cell.contains("combout") {
        return Some(ElementKind::Lut);
    }
    if cell.contains("ff") || cell.contains("register") {
        return Some(ElementKind::Register);
    }
    if cell.contains("ram") || cell.contains("m9k") || cell.contains("mlab") {
        return Some(ElementKind::Memory);
    }
    if cell.contains("dsp") || cell.contains("mult") {
        return Some(ElementKind::Dsp);
    }
    if cell.contains("pin") || cell.contains("io") {
        return Some(ElementKind::Io);
    }
    Some(ElementKind::Other)
}

/// A lookup table is one level; everything else is a boundary or a wire.
fn element_levels(cell: &str) -> u32 {
    match element_kind(cell) {
        Some(ElementKind::Lut) => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMING: &str = "Path #1: Slack : -0.512 ns
From Node : a_reg
To Node : b_reg
Clock : core
Requirement : 13.468 ns
; lcell ; alu~1 ; combout ; 0.412
; lcell ; alu~2 ; combout ; 0.301
; ic ( data ) ; alu~2 ; ; 0.117
";

    /// A path's delay is its elements and its depth is its LUTs — two different numbers, which is
    /// exactly why adding a stage is not the same decision as adding delay.
    #[test]
    fn a_path_knows_its_delay_and_its_depth() {
        let timing = Timing::parse_report(TIMING);
        assert_eq!(timing.paths.len(), 1);
        let path = &timing.paths[0];
        assert_eq!((path.from.as_str(), path.to.as_str()), ("a_reg", "b_reg"));
        assert!(path.slack_ns < 0.0, "worst first, and this one is violated");
        assert!((path.delay_ns() - 0.83).abs() < 1e-9, "{}", path.delay_ns());
        assert_eq!(path.levels(), 2, "the interconnect row is a wire, not a level");
        assert_eq!(Depth::of(&timing).buckets, [(2, 1)]);
    }
}
