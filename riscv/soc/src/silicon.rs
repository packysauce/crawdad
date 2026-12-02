//! The device, as the fitter left it: placement, routing, and the timing that decides pipelining.
//!
//! These are the models a hardware engineer actually reads a build through, and they are models
//! first — no geometry, no colour, no renderer. A view asks one of these for the facts it needs,
//! which is what keeps a floorplan, a congestion map and a critical-path schematic from being
//! three independent guesses about one fit.
//!
//! Every model here is built from a file the tools wrote, never typed:
//!
//! - [`Placement`] ← `placement.csv`, one row per placed cell (`FF_X37_Y5_N59`).
//! - [`Routing`] ← the bitstream's `.bt` text, one line per routed connection.
//! - [`Congestion`], [`Utilisation`], [`Depth`] are *derived* from those two, because a count is
//!   not a source and should not be able to disagree with one.
//! - [`Timing`] ← the fitter's timing report, whose shape is `report_timing`'s: worst paths first,
//!   each a slack and a list of elements with the delay each one costs.
//!
//! The one thing these deliberately do not carry is a decision. `slack` is a number; "add a
//! pipeline stage here" is a judgement, and it belongs to whoever reads the picture.

use std::collections::BTreeMap;

/// The device a build was fitted into, and the grid it offers.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Device {
    /// The part, as the tools name it: `5CEBA4F23C8`.
    pub name: String,
    pub columns: u32,
    pub rows: u32,
}

/// One cell the fitter placed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// What kind of resource: `lcell`, `ram`, `dsp`, `io`, `pll`.
    pub kind: String,
    pub name: String,
    pub column: u32,
    pub row: u32,
}

/// Everything the fitter placed, with the device it placed it into.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Placement {
    pub device: Device,
    pub cells: Vec<Placed>,
}

/// How many cells sit on one site, and what the busiest site holds — the number a shade is
/// measured against, so "full" means the same thing everywhere on the die.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub column: u32,
    pub row: u32,
    pub cells: u32,
    pub peak: u32,
    /// The kind most of them are, and one of their names: how a hotspot is looked up.
    pub kind: String,
    pub example: String,
}

impl Placement {
    /// Read `placement.csv`: `type,name,loc`, with the coordinate inside `loc`.
    pub fn parse_csv(text: &str) -> Placement {
        let mut cells = Vec::new();
        for line in text.lines().skip(1) {
            let mut parts = line.split(',');
            let (Some(kind), Some(name), Some(loc)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            // A location without an `X<n>_Y<n>` is a pin on the die's ring, not a site: it has no
            // place on the array, and drawing it would invent one.
            let Some((column, row)) = coordinate(loc) else {
                continue;
            };
            cells.push(Placed {
                kind: kind.trim().to_string(),
                name: name.trim().to_string(),
                column,
                row,
            });
        }
        let device = Device {
            name: String::new(),
            columns: cells.iter().map(|cell| cell.column).max().unwrap_or(0),
            rows: cells.iter().map(|cell| cell.row).max().unwrap_or(0),
        };
        Placement { device, cells }
    }

    /// The occupied sites, busiest first.
    pub fn sites(&self) -> Vec<Site> {
        let peak = self
            .cells
            .iter()
            .fold(BTreeMap::<(u32, u32), u32>::new(), |mut counts, cell| {
                *counts.entry((cell.column, cell.row)).or_default() += 1;
                counts
            })
            .values()
            .copied()
            .max()
            .unwrap_or(1);

        let mut sites: Vec<Site> = Vec::new();
        for cell in &self.cells {
            match sites
                .iter_mut()
                .find(|site| site.column == cell.column && site.row == cell.row)
            {
                Some(site) => site.cells += 1,
                None => sites.push(Site {
                    column: cell.column,
                    row: cell.row,
                    cells: 1,
                    peak,
                    kind: cell.kind.clone(),
                    example: cell.name.clone(),
                }),
            }
        }
        sites.sort_by(|a, b| b.cells.cmp(&a.cells));
        sites
    }

    /// The extent of the used array, as `(first column, last column, first row, last row)`.
    pub fn extent(&self) -> (u32, u32, u32, u32) {
        let column = |pick: fn(u32, u32) -> u32| {
            self.cells
                .iter()
                .map(|cell| cell.column)
                .reduce(pick)
                .unwrap_or(0)
        };
        let row = |pick: fn(u32, u32) -> u32| {
            self.cells
                .iter()
                .map(|cell| cell.row)
                .reduce(pick)
                .unwrap_or(0)
        };
        (column(u32::min), column(u32::max), row(u32::min), row(u32::max))
    }
}

/// How much of each resource the design used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Utilisation {
    pub kind: String,
    pub used: u32,
}

impl Utilisation {
    /// Resource by kind, largest first: the table at the top of every fit report.
    pub fn of(placement: &Placement) -> Vec<Utilisation> {
        let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
        for cell in &placement.cells {
            *counts.entry(cell.kind.as_str()).or_default() += 1;
        }
        let mut out: Vec<Utilisation> = counts
            .into_iter()
            .map(|(kind, used)| Utilisation {
                kind: kind.to_string(),
                used,
            })
            .collect();
        out.sort_by(|a, b| b.used.cmp(&a.used));
        out
    }
}

/// One routed connection: where it starts and where it lands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Net {
    pub name: String,
    pub from: Endpoint,
    pub to: Endpoint,
}

/// An end of a net. The tools name the *node*; the coordinate is how a picture places it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub label: String,
    pub column: Option<u32>,
    pub row: Option<u32>,
}

impl Endpoint {
    /// `LAB.048.023.0:FFT1` or `HCLK.040.017.0005`: a name, then the coordinate in the middle.
    pub fn parse(text: &str) -> Endpoint {
        Endpoint {
            label: text.to_string(),
            column: coordinate(text).map(|(column, _)| column),
            row: coordinate(text).map(|(_, row)| row),
        }
    }
}

/// What the router did, as the connections it made.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Routing {
    pub device: Device,
    pub nets: Vec<Net>,
}

impl Routing {
    /// Read the bitstream's text form: `m` names the device, `r a b` is one connection.
    ///
    /// Everything else — `s` settings, `o` options — is configuration rather than routing, and is
    /// skipped rather than interpreted: a model that guesses at a setting is a model nobody can
    /// use for a count.
    pub fn parse_bt(text: &str) -> Routing {
        let mut routing = Routing::default();
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            match parts.next() {
                Some("m") => routing.device.name = parts.next().unwrap_or_default().to_string(),
                Some("r") => {
                    let (Some(from), Some(to)) = (parts.next(), parts.next()) else {
                        continue;
                    };
                    routing.nets.push(Net {
                        name: format!("{from} -> {to}"),
                        from: Endpoint::parse(from),
                        to: Endpoint::parse(to),
                    });
                }
                _ => {}
            }
        }
        routing
    }
}

/// How many routes touch each site: the crude congestion map, and the honest one for a model
/// that has endpoints and not the wires between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Congestion {
    pub column: u32,
    pub row: u32,
    pub touching: u32,
}

impl Congestion {
    /// Every endpoint a route lands on, counted; busiest first.
    pub fn of(routing: &Routing) -> Vec<Congestion> {
        let mut sites: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for net in &routing.nets {
            for end in [&net.from, &net.to] {
                if let (Some(column), Some(row)) = (end.column, end.row) {
                    *sites.entry((column, row)).or_default() += 1;
                }
            }
        }
        let mut out: Vec<Congestion> = sites
            .into_iter()
            .map(|((column, row), touching)| Congestion {
                column,
                row,
                touching,
            })
            .collect();
        out.sort_by(|a, b| b.touching.cmp(&a.touching));
        out
    }
}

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

/// `X37_Y5` or `LAB.037.005.0`: the first two numbers after an `X`/`Y` pair, or the two after the
/// first dot-separated field. Both spellings carry the same coordinate and neither says so.
fn coordinate(text: &str) -> Option<(u32, u32)> {
    if let (Some(tail), true) = (text.split('X').nth(1), text.contains("_Y")) {
        let column = tail.split('_').next()?.parse().ok()?;
        let row = text.split("_Y").nth(1)?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
        return Some((column, row));
    }
    // `NAME.CCC.RRR.rest`: the tool writes coordinates zero-padded, three digits each.
    let parts: Vec<&str> = text.split('.').collect();
    if parts.len() >= 3 {
        let column: u32 = parts[1].parse().ok()?;
        let row: u32 = parts[2].parse().ok()?;
        return Some((column, row));
    }
    None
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

    const PLACEMENT: &str = "type,name,loc
lcell,accum[0],FF_X37_Y5_N59
lcell,accum[1],FF_X37_Y5_N10
lcell,accum[2],FF_X38_Y5_N10
io,clk,PIN_123
";

    const BITSTREAM: &str = "m 5CEBA4F23C8
o JTAG_ID 0066fed1
r HCLK.040.017.0005 HCLKB.040.017.0005
r LAB.048.023.0:FFT1 H6.042.023.0023
s LAB.036.004:ACLR0_SEL ACLR0
";

    const TIMING: &str = "Path #1: Slack : -0.512 ns
From Node : a_reg
To Node : b_reg
Clock : core
Requirement : 13.468 ns
; lcell ; alu~1 ; combout ; 0.412
; lcell ; alu~2 ; combout ; 0.301
; ic ( data ) ; alu~2 ; ; 0.117
";

    /// A placed cell is a coordinate; a pin is not a site, and inventing one would put a hole in
    /// the array where a pad is.
    #[test]
    fn a_pin_is_not_a_site() {
        let placement = Placement::parse_csv(PLACEMENT);
        assert_eq!(placement.cells.len(), 3, "the PIN row is not a site");
        assert_eq!(placement.extent(), (37, 38, 5, 5));
        let sites = placement.sites();
        assert_eq!(sites[0].cells, 2, "busiest first");
        assert_eq!(sites[0].peak, 2);
    }

    /// Two spellings, one coordinate: the fitter writes `X37_Y5` and the bitstream writes
    /// `LAB.037.005`.
    #[test]
    fn both_spellings_are_a_coordinate() {
        assert_eq!(coordinate("FF_X37_Y5_N59"), Some((37, 5)));
        assert_eq!(coordinate("LAB.048.023.0:FFT1"), Some((48, 23)));
        assert_eq!(coordinate("PIN_123"), None);
    }

    /// The route list is routing; settings are not.
    #[test]
    fn a_route_is_a_net_and_a_setting_is_not() {
        let routing = Routing::parse_bt(BITSTREAM);
        assert_eq!(routing.device.name, "5CEBA4F23C8");
        assert_eq!(routing.nets.len(), 2);
        assert_eq!(routing.nets[1].to.column, Some(42));
        assert_eq!(routing.nets[1].to.row, Some(23));
    }

    /// Congestion is a count of what lands where, and a site with two ends is a site two nets want.
    #[test]
    fn congestion_counts_the_ends_that_land() {
        let congestion = Congestion::of(&Routing::parse_bt(BITSTREAM));
        let busiest = &congestion[0];
        assert_eq!((busiest.column, busiest.row), (40, 17));
        assert_eq!(busiest.touching, 2, "(40,17) is both ends of the HCLK route");
    }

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

    /// The parsers against the files this repository actually carries. A fixture proves the
    /// shape; the real file proves the shape is the one the tool writes.
    #[test]
    fn the_real_fit_parses() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let placement = Placement::parse_csv(
            &std::fs::read_to_string(root.join("docs/placement.csv")).expect("the placement"),
        );
        assert!(placement.cells.len() > 1500, "{}", placement.cells.len());
        let (first, last, ..) = placement.extent();
        assert!(first >= 30 && last > first, "X{first}..{last}");
        assert!(placement.sites().iter().all(|site| site.cells <= site.peak));

        let routing = Routing::parse_bt(
            &std::fs::read_to_string(root.join("docs/ap_core.bt")).expect("the bitstream"),
        );
        assert!(!routing.device.name.is_empty(), "the device is named in the file");
        assert!(routing.nets.len() > 1000, "{}", routing.nets.len());
        let congestion = Congestion::of(&routing);
        assert!(!congestion.is_empty());
        assert!(
            congestion.windows(2).all(|pair| pair[0].touching >= pair[1].touching),
            "busiest first"
        );
    }

    /// The resource table is the fit report's first table, derived rather than typed.
    #[test]
    fn utilisation_is_counted_by_kind() {
        let utilisation = Utilisation::of(&Placement::parse_csv(PLACEMENT));
        assert_eq!(utilisation[0].kind, "lcell");
        assert_eq!(utilisation[0].used, 3);
    }
}
