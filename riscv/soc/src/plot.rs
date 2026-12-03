//! Pictures, as things rather than geometry.
//!
//! A page says *what it means*; so does a picture. `Plot::Bitfield` does not know what a
//! rectangle is, and a renderer does not know what a bit is — the same split as `Machine` and
//! its views, and the reason this is not a DOM: an IR that spells `<rect x="12.5" fill="#b4531f">`
//! has decided geometry and colour once, in a place nobody can restyle, and the second renderer
//! has to reproduce it pixel for pixel or the two drift.
//!
//! So the vocabulary is the domain's, closed on purpose:
//!
//! - [`Plot::Bitfield`] — the fields of a word at their bit positions: an instruction encoding, a
//!   register, the packed reply a device returns.
//! - [`Plot::Strip`] — spans of a range placed by where they start and how much they take: the
//!   address space, a memory map, the stages of a transaction.
//!
//! Colour is a [`Category`], which is a *meaning* slot (`cat-1`…`cat-5`) the stylesheet owns; a
//! plot never names a hex value, so the page, the webview and a print stylesheet can colour the
//! same picture differently without the picture changing. The chrome — lines, labels, ticks — is
//! [`Role`]-free on purpose too: SVG text is styled by class, not by an attribute, so the palette
//! stays in one file.
//!
//! Every renderer lives here as a plain function over the model, and none of them is allowed to
//! be the only one: [`svg`] is what the page uses; a gpui window draws the same model with its
//! own shapes, and a markdown target would print it as a list. That is the test of whether the
//! vocabulary is right — a picture that cannot be drawn twice is a drawing.

use std::fmt::Write as _;

use crate::roles::Category;

/// A picture, with what a reader needs to read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    /// Shown above the picture.
    pub title: String,
    /// Shown below it: what to look for, and what the picture cannot show.
    pub caption: String,
    pub plot: Plot,
}

/// The shapes this repository knows how to say.
#[derive(Clone, Debug, PartialEq)]
pub enum Plot {
    Bitfield(Bitfield),
    Strip(Strip),
    Bus(Bus),
    Timeline(Timeline),
    Wave(Wave),
    Floor(Floor),
    Schematic(Schematic),
}

/// One field of a word, at the bits it occupies.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    /// Most significant bit, inclusive.
    pub hi: u16,
    /// Least significant bit, inclusive.
    pub lo: u16,
    pub category: Category,
}

/// A word drawn as its fields: `width` bits, left to right from the most significant.
#[derive(Clone, Debug, PartialEq)]
pub struct Bitfield {
    pub width: u16,
    /// Every field, in any order; [`svg`] sorts by position and refuses an overlap.
    pub fields: Vec<Field>,
}

/// One occupied stretch of a range.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub name: String,
    /// Where it starts, in the range's units.
    pub at: u64,
    /// How much it takes. Zero is drawn as a floor, so an empty span is still visible.
    pub size: u64,
    pub category: Category,
}

/// A range with spans laid along it: an address space, a memory map, a partition.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub from: u64,
    pub to: u64,
    pub spans: Vec<Span>,
}

/// Lanes over time: what ran, in what order, and for how long.
///
/// This is the picture a span trace has: an actor per row, a bar per span, and time along the
/// bottom. Bars in one lane that overlap are stacked, so a `wait` inside a `poll` sits under it
/// rather than on top of it — the one piece of layout a timeline needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Timeline {
    /// The span of time the picture covers, in the trace's own units.
    pub duration: f64,
    /// What the time is measured in, for the axis: `µs`.
    pub unit: String,
    pub lanes: Vec<Lane>,
}

/// One actor, and what it did.
#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    pub name: String,
    pub bars: Vec<Bar>,
}

/// One span, from start to end.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub start: f64,
    pub end: f64,
    pub label: String,
    /// What this bar was about — the address a load touched, the edge a poll was on. Shown in a
    /// tooltip, and as a column when there are few enough bars to read.
    pub detail: String,
    pub category: Category,
}

/// Where the logic actually landed: the device's own grid, one tile per occupied site.
///
/// This is the floorplan an engineer reads first — the same picture a vendor's chip planner draws,
/// with the two axes the fitter reports and a shade for how much of each site is used. It says
/// nothing about *what* the logic is, which is the point: congestion is a property of the array,
/// and a critical path is a line drawn across this grid.
#[derive(Clone, Debug, PartialEq)]
pub struct Floor {
    /// The device's columns and rows, inclusive, as coordinates rather than counts.
    pub first_column: u32,
    pub last_column: u32,
    pub first_row: u32,
    pub last_row: u32,
    pub sites: Vec<Site>,
}

/// One occupied site: a coordinate, how much is in it, and which kind of resource it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    pub column: u32,
    pub row: u32,
    pub count: u32,
    /// The busiest count on the device, so a shade means the same thing on every tile.
    pub peak: u32,
    pub category: Category,
    pub note: String,
}

/// A wire, as it lights up: one row per signal, a high stretch wherever it was asserted.
///
/// This is the picture a bus monitor draws and a logic analyser sells: no nesting, no labels
/// inside bars, just *when* each line was high. It is the honest shape for a handshake — `valid`
/// is a level, not an event — and it is why a transaction with wait states is a bar that is long
/// rather than a bar that is fast.
#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    /// The end of the window, in the trace's units.
    pub until: f64,
    pub unit: String,
    pub rows: Vec<Level>,
}

/// One line, and the stretches it was high.
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub name: String,
    /// High from `start` to `end`, in the trace's units. Empty is a line that never moved.
    pub highs: Vec<(f64, f64)>,
    /// What the line was doing, for a caption: the addresses it carried, in order.
    pub note: String,
}

/// A master, a spine, and what hangs off it: the shape of an interconnect.
#[derive(Clone, Debug, PartialEq)]
pub struct Bus {
    /// What drives it, on the left of the spine.
    pub master: String,
    /// The line under the master's name.
    pub master_note: String,
    /// The spine's own label, read sideways.
    pub spine: String,
    /// One row per thing on the bus, in the order it should be read.
    pub cards: Vec<Card>,
}

/// One thing on the bus.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub name: String,
    /// The line under the name: a range, a size, an address.
    pub detail: String,
    /// The tag in the card's other corner: `ram`, `mmio`.
    pub tag: String,
    /// What kind of thing it is. A bus picture colours by kind — memory next to a register window
    /// is a different sort of box — and not by row order, which would say nothing.
    pub category: Category,
    /// What answers here, or `None` when nothing does — the card is then drawn waiting, because
    /// an unanswered region is the most useful thing a machine diagram can say.
    pub driver: Option<String>,
}

/// The block schematic of a machine: units in columns, wires between them.
///
/// This is the picture an engineer draws on a whiteboard and a datasheet prints next to the pin
/// list — boxes for what computes, wires for what flows, and the clock and the bus as the things
/// that make it a machine rather than a dataflow. The columns are the *order of work*, so a reader
/// goes left to right the way an instruction does.
#[derive(Clone, Debug, PartialEq)]
pub struct Schematic {
    /// What each column is, left to right.
    pub columns: Vec<String>,
    pub units: Vec<Unit>,
    pub wires: Vec<Wire>,
    /// The same machine, one level in: the pictures a viewer shows when it zooms.
    ///
    /// This is what makes a figure a *tree* rather than a leaf. A block diagram zooms to the ALU,
    /// the ALU to its operators, the operators to the cells the fitter placed — each is a Figure,
    /// and each renderer draws one level, so a viewer with no idea what a core is can still walk
    /// the hierarchy.
    pub zoom: Vec<Figure>,
}

/// One box on the schematic.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    /// Stable, for a wire to name. Never shown.
    pub id: String,
    /// The box's title: `regfile`, `exec`, `phase FSM`.
    pub name: String,
    /// The line under it: a size, a source file, a count.
    pub detail: String,
    pub column: u16,
    /// Which row inside the column it sits on.
    pub row: u16,
    pub kind: UnitKind,
    pub category: Category,
}

/// What sort of box a unit is drawn as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitKind {
    /// A pin, or a value that enters or leaves the core. A pill.
    Port,
    /// Combinational logic: the decoder, the ALU.
    Unit,
    /// Something the edge writes: the register file, the CSR file, the instruction register.
    Memory,
    /// The control state machine. Drawn with a doubled edge, because it is not data.
    State,
}

impl UnitKind {
    pub const fn name(self) -> &'static str {
        match self {
            UnitKind::Port => "port",
            UnitKind::Unit => "unit",
            UnitKind::Memory => "memory",
            UnitKind::State => "state",
        }
    }
}

/// One wire, from a unit's output to another's input.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    /// The unit ids at each end; a wire whose end does not exist is refused by the tests.
    pub from: String,
    pub to: String,
    pub label: String,
    pub category: Category,
    /// Drawn dashed when the wire is a control path or a feedback, not a value.
    pub dashed: bool,
}

/// The picture as a document fragment: a figure, one SVG, and its caption.
///
/// Geometry is decided here and nowhere else: a bit is [`BIT`] wide, the strip is [`HEIGHT`] tall,
/// and the only geometry a caller can influence is the *aspect* the model implies. Text carries a
/// class and no `fill`, so the stylesheet colours it with the same tokens as the page around it.
pub const STYLE: &str = include_str!("plot.css");

pub fn svg(figure: &Figure) -> String {
    let (body, inner, height) = match &figure.plot {
        Plot::Bitfield(bitfield) => (
            bitfield_svg(bitfield),
            bitfield.width.max(1) as f64 * BIT,
            HEIGHT,
        ),
        Plot::Strip(strip) => {
            let (body, height) = strip_svg(strip);
            (body, SPAN, height)
        }
        Plot::Bus(bus) => (
            bus_svg(bus),
            BUS_W,
            BUS_TOP + bus.cards.len().max(1) as f64 * BUS_ROW + 10.0,
        ),
        Plot::Timeline(timeline) => {
            let (body, height) = timeline_svg(timeline);
            (body, SPAN, height)
        }
        Plot::Wave(wave) => {
            let (body, height) = wave_svg(wave);
            (body, SPAN, height)
        }
        Plot::Floor(floor) => {
            let (body, height) = floor_svg(floor);
            (body, SPAN, height)
        }
        Plot::Schematic(schematic) => crate::schematic::svg(schematic),
    };
    // Labels at the first and last bit are centred on the edge, so the frame is padded rather than
    // clipped: a picture that cuts its own tick is a picture that cannot be trusted.
    let width = inner + PAD * 2.0;
    let mut out = String::new();
    let _ = writeln!(out, "<figure class=\"figure\">");
    if !figure.title.is_empty() {
        let _ = writeln!(
            out,
            "<figcaption class=\"figure-title\">{}</figcaption>",
            escape(&figure.title)
        );
    }
    let _ = writeln!(
        out,
        "<svg class=\"plot\" viewBox=\"{:.1} 0 {width:.1} {height:.1}\" width=\"100%\" \
         role=\"img\" aria-label=\"{}\" preserveAspectRatio=\"xMidYMid meet\">",
        -PAD,
        escape(&figure.title)
    );
    out.push_str(&body);
    let _ = writeln!(out, "</svg>");
    if !figure.caption.is_empty() {
        let _ = writeln!(out, "<p class=\"figure-caption\">{}</p>", escape(&figure.caption));
    }
    let _ = writeln!(out, "</figure>");
    out
}

/// How wide one bit is, in the plot's user units. `32` bits make a comfortable 512.
pub const BIT: f64 = 16.0;
/// Room either side of the drawing, for a label centred on the first or last bit.
const PAD: f64 = 10.0;
/// The bus picture is its own frame: a wide one, with a row per card.
const BUS_W: f64 = 720.0;
const BUS_ROW: f64 = 46.0;
const BUS_TOP: f64 = 20.0;
const SPINE_X: f64 = 150.0;
const MASTER_W: f64 = 104.0;
const CARD_X: f64 = 196.0;
const CARD_W: f64 = 500.0;
/// A floorplan's tiles are square and capped, so a wide device stays a grid and not a smear.
const FLOOR_TOP: f64 = 8.0;
const FLOOR_TILE_MAX: f64 = 30.0;
/// A wave is a gutter, a track, and a row per line.
const WAVE_TOP: f64 = 14.0;
const WAVE_ROW: f64 = 14.0;
const TICK_LEFT: f64 = 96.0;
/// A timeline is a gutter of names and a track of bars.
const TL_LEFT: f64 = 96.0;
const TL_TRACK: f64 = 600.0;
const TL_TOP: f64 = 30.0;
const TL_BAR: f64 = 15.0;
/// The strip's width, in the same units.
const SPAN: f64 = 720.0;
/// Total height: room for the tick row, the cells, and the labels under them.
const HEIGHT: f64 = 76.0;
/// Where the cells start and how tall they are.
const TOP: f64 = 20.0;
const CELL: f64 = 26.0;

fn bitfield_svg(bitfield: &Bitfield) -> String {
    let width = bitfield.width.max(1) as f64;
    let mut out = String::new();
    // Position each field from its most significant bit, so a narrower word reads the same way.
    for field in &bitfield.fields {
        let hi = field.hi.min(bitfield.width.saturating_sub(1));
        let lo = field.lo.min(hi);
        let x = (width - 1.0 - hi as f64) * BIT;
        let w = (hi - lo + 1) as f64 * BIT;
        let centre = x + w / 2.0;
        let _ = writeln!(
            out,
            "<rect class=\"plot-cell {}\" x=\"{:.1}\" y=\"{TOP:.1}\" width=\"{:.1}\" \
             height=\"{CELL:.1}\" rx=\"2\"><title>{} [{}:{}]</title></rect>",
            field.category.name(),
            x + 1.0,
            w - 2.0,
            escape(&field.name),
            hi,
            lo
        );
        // The value inside, when a cell can hold it; the bits above, always.
        if w >= 34.0 {
            let _ = writeln!(
                out,
                "<text class=\"plot-value\" x=\"{centre:.1}\" y=\"{:.1}\">{}</text>",
                TOP + CELL / 2.0 + 3.5,
                escape(&short(&field.name, w))
            );
        }
        let _ = writeln!(
            out,
            "<text class=\"plot-bits\" x=\"{centre:.1}\" y=\"{:.1}\">{}:{}</text>",
            TOP - 6.0,
            hi,
            lo
        );
    }
    // A tick every eight bits, on the line under the cells, so the picture is measurable.
    let mut bit = 0;
    while bit < bitfield.width {
        if bit % 8 == 0 {
            let x = (width - 1.0 - bit as f64) * BIT;
            let _ = writeln!(
                out,
                "<text class=\"plot-tick\" x=\"{x:.1}\" y=\"{:.1}\">{bit}</text>",
                TOP + CELL + 12.0
            );
        }
        bit += 1;
    }
    out
}

fn strip_svg(strip: &Strip) -> (String, f64) {
    let range = strip.to.saturating_sub(strip.from).max(1) as f64;
    let mut out = String::new();
    // The trough, so an empty range is still a range.
    let _ = writeln!(
        out,
        "<rect class=\"plot-well\" x=\"0\" y=\"{TOP:.1}\" width=\"{SPAN:.1}\" height=\"{CELL:.1}\" rx=\"2\"/>"
    );
    // Spans too narrow to hold a name get a tick instead. Neighbours closer together than a
    // label's width share one, which is what makes a sparse map — seven regions in 4 GiB —
    // readable at all.
    let mut ticks: Vec<(f64, Vec<&str>)> = Vec::new();
    for span in &strip.spans {
        let at = span.at.saturating_sub(strip.from) as f64 / range;
        let size = (span.size.max(1) as f64 / range).min(1.0 - at);
        let x = at * SPAN;
        let w = (size * SPAN).max(2.0);
        let _ = writeln!(
            out,
            "<rect class=\"plot-cell {}\" x=\"{x:.1}\" y=\"{TOP:.1}\" width=\"{w:.1}\" \
             height=\"{CELL:.1}\" rx=\"2\"><title>{} at 0x{:x}</title></rect>",
            span.category.name(),
            escape(&span.name),
            span.at
        );
        if w >= 42.0 {
            let _ = writeln!(
                out,
                "<text class=\"plot-value\" x=\"{:.1}\" y=\"{:.1}\">{}</text>",
                x + w / 2.0,
                TOP + CELL / 2.0 + 3.5,
                escape(&short(&span.name, w))
            );
        } else {
            let centre = x + w / 2.0;
            match ticks.last_mut() {
                Some((last, names)) if centre - *last < 96.0 => names.push(&span.name),
                _ => ticks.push((centre, vec![&span.name])),
            }
        }
    }
    let _ = writeln!(
        out,
        "<text class=\"plot-tick plot-tick-start\" x=\"0\" y=\"{:.1}\">0x{:x}</text>",
        TOP + CELL + 12.0,
        strip.from
    );
    let _ = writeln!(
        out,
        "<text class=\"plot-tick plot-tick-end\" x=\"{SPAN:.1}\" y=\"{:.1}\">0x{:x}</text>",
        TOP + CELL + 12.0,
        strip.to
    );
    let height = if ticks.is_empty() {
        HEIGHT
    } else {
        for (x, names) in &ticks {
            let _ = writeln!(
                out,
                "<line class=\"plot-wire\" x1=\"{x:.1}\" y1=\"{:.1}\" x2=\"{x:.1}\" y2=\"{:.1}\"/>",
                TOP + CELL,
                TOP + CELL + 4.0
            );
            // A label at the edge of the frame hangs inside it rather than off it, so the anchor
            // is a class too.
            let anchor = if *x < 60.0 {
                "plot-tick-start"
            } else if *x > SPAN - 60.0 {
                "plot-tick-end"
            } else {
                "plot-tick-middle"
            };
            let _ = writeln!(
                out,
                "<text class=\"plot-tick {anchor}\" x=\"{x:.1}\" y=\"{:.1}\">{}</text>",
                TOP + CELL + 26.0,
                escape(&names.join(" / "))
            );
        }
        HEIGHT + 16.0
    };
    (out, height)
}

fn timeline_svg(timeline: &Timeline) -> (String, f64) {
    let duration = if timeline.duration > 0.0 {
        timeline.duration
    } else {
        1.0
    };
    let mut out = String::new();
    let _ = writeln!(
        out,
        "<rect class=\"plot-frame\" x=\"0\" y=\"0\" width=\"{SPAN:.1}\" height=\"{:.1}\" rx=\"4\"/>",
        timeline_height(timeline)
    );
    // The ruler: five marks, because a to-scale axis a reader can count is worth more than a grid.
    for step in 0..=4 {
        let at = step as f64 / 4.0;
        let x = TL_LEFT + at * TL_TRACK;
        let _ = writeln!(
            out,
            "<line class=\"plot-wire\" x1=\"{x:.1}\" y1=\"{TL_TOP:.1}\" x2=\"{x:.1}\" y2=\"{:.1}\"/>",
            timeline_height(timeline) - 6.0
        );
        let _ = writeln!(
            out,
            "<text class=\"plot-tick\" x=\"{x:.1}\" y=\"{:.1}\">{:.0}</text>",
            TL_TOP - 6.0,
            at * duration
        );
    }
    let mut y = TL_TOP;
    for lane in &timeline.lanes {
        // Overlapping bars stack; a lane is as tall as its deepest stack. Ordered by start first,
        // because a trace lists spans in the order they *closed*: a wait inside a poll arrives
        // before the poll it belongs to.
        let mut ordered: Vec<&Bar> = lane.bars.iter().collect();
        ordered.sort_by(|a, b| {
            a.start
                .partial_cmp(&b.start)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(
                    b.end
                        .partial_cmp(&a.end)
                        .unwrap_or(std::cmp::Ordering::Equal),
                )
        });
        let mut depths: Vec<f64> = Vec::new();
        let placed: Vec<(&Bar, usize)> = ordered
            .into_iter()
            .map(|bar| {
                let depth = depths
                    .iter()
                    .position(|end| *end <= bar.start)
                    .unwrap_or_else(|| {
                        depths.push(bar.start);
                        depths.len() - 1
                    });
                depths[depth] = bar.end;
                (bar, depth)
            })
            .collect();
        let rows = depths.len().max(1) as f64;
        let _ = writeln!(
            out,
            "<text class=\"plot-card-name\" x=\"8\" y=\"{:.1}\">{}</text>",
            y + TL_BAR / 2.0 + 4.0,
            escape(&lane.name)
        );
        for (bar, depth) in placed {
            let x = TL_LEFT + bar.start / duration * TL_TRACK;
            let w = ((bar.end - bar.start) / duration * TL_TRACK).max(1.5);
            let top = y + depth as f64 * (TL_BAR + 3.0);
            let _ = writeln!(
                out,
                "<rect class=\"plot-cell {}\" x=\"{x:.1}\" y=\"{top:.1}\" width=\"{w:.1}\" \
                 height=\"{TL_BAR:.1}\" rx=\"2\"><title>{} {} {:.0}–{:.0}</title></rect>",
                bar.category.name(),
                escape(&bar.label),
                escape(&bar.detail),
                bar.start,
                bar.end
            );
            if w >= 34.0 {
                let _ = writeln!(
                    out,
                    "<text class=\"plot-bar-label\" x=\"{:.1}\" y=\"{:.1}\">{}</text>",
                    x + w / 2.0,
                    top + TL_BAR / 2.0 + 3.5,
                    escape(&short(&bar.label, w))
                );
            }
        }
        y += rows * (TL_BAR + 3.0) + 12.0;
    }
    (out, timeline_height(timeline))
}

fn timeline_height(timeline: &Timeline) -> f64 {
    let rows: f64 = timeline
        .lanes
        .iter()
        .map(|lane| lane_rows(lane) as f64)
        .sum();
    // The ruler's own numbers sit above the first bar, so the header is part of the height.
    TL_TOP + rows * (TL_BAR + 3.0) + timeline.lanes.len() as f64 * 12.0 + 10.0
}

/// How many sub-rows a lane needs: the deepest overlap of its bars.
fn lane_rows(lane: &Lane) -> usize {
    let mut depths: Vec<f64> = Vec::new();
    for bar in &lane.bars {
        match depths.iter().position(|end| *end <= bar.start) {
            Some(index) => depths[index] = bar.end,
            None => depths.push(bar.end),
        }
    }
    depths.len().max(1)
}

/// The device as a grid: one tile per occupied site, at the coordinate the fitter reported.
///
/// The tile's *colour* is what kind of resource it is and its *opacity* is how much of it is used,
/// so two facts fit in one square without a legend that has to be read twice.
fn floor_svg(floor: &Floor) -> (String, f64) {
    let columns = floor.last_column.saturating_sub(floor.first_column) + 1;
    let rows = floor.last_row.saturating_sub(floor.first_row) + 1;
    let tile = (SPAN / columns.max(1) as f64).min(FLOOR_TILE_MAX);
    let width = tile * columns as f64;
    let height = FLOOR_TOP + tile * rows as f64 + 16.0;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "<rect class=\"plot-frame\" x=\"0\" y=\"0\" width=\"{width:.1}\" height=\"{height:.1}\" rx=\"3\"/>"
    );
    // The grid lines first, so an empty site is a place and not a hole.
    for column in 0..=columns {
        let x = column as f64 * tile;
        let _ = writeln!(
            out,
            "<line class=\"plot-wire\" x1=\"{x:.1}\" y1=\"{FLOOR_TOP:.1}\" x2=\"{x:.1}\" y2=\"{:.1}\"/>",
            FLOOR_TOP + tile * rows as f64
        );
    }
    for row in 0..=rows {
        let y = FLOOR_TOP + row as f64 * tile;
        let _ = writeln!(
            out,
            "<line class=\"plot-wire\" x1=\"0\" y1=\"{y:.1}\" x2=\"{width:.1}\" y2=\"{y:.1}\"/>"
        );
    }
    for site in &floor.sites {
        let x = site.column.saturating_sub(floor.first_column) as f64 * tile;
        let y = FLOOR_TOP + site.row.saturating_sub(floor.first_row) as f64 * tile;
        // A full site is solid; a lone cell is a ghost of the same hue.
        let fill = 0.12 + 0.83 * (site.count as f64 / site.peak.max(1) as f64).sqrt();
        let _ = writeln!(
            out,
            "<rect class=\"plot-tile {}\" x=\"{x:.1}\" y=\"{y:.1}\" width=\"{:.1}\" \
             height=\"{:.1}\" rx=\"1\" fill-opacity=\"{fill:.2}\"><title>X{} Y{} · {} cells · {}</title></rect>",
            site.category.name(),
            tile - 1.0,
            tile - 1.0,
            site.column,
            site.row,
            site.count,
            escape(&site.note)
        );
    }
    (out, height)
}

/// A wave is a row per signal and a high bar where it was asserted — the one shape where the
/// *length* of a bar is the wait it took.
fn wave_svg(wave: &Wave) -> (String, f64) {
    let until = if wave.until > 0.0 { wave.until } else { 1.0 };
    let height = WAVE_TOP + wave.rows.len().max(1) as f64 * (WAVE_ROW + 8.0) + 10.0;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "<rect class=\"plot-frame\" x=\"0\" y=\"0\" width=\"{SPAN:.1}\" height=\"{height:.1}\" rx=\"4\"/>"
    );
    for (index, row) in wave.rows.iter().enumerate() {
        let y = WAVE_TOP + index as f64 * (WAVE_ROW + 8.0);
        let _ = writeln!(
            out,
            "<text class=\"plot-card-name\" x=\"8\" y=\"{:.1}\">{}</text>",
            y + WAVE_ROW / 2.0 + 4.0,
            escape(&row.name)
        );
        // The baseline: a line that never moved is still a line.
        let _ = writeln!(
            out,
            "<line class=\"plot-wire\" x1=\"{TICK_LEFT:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\"/>",
            y + WAVE_ROW,
            SPAN - 6.0,
            y + WAVE_ROW
        );
        for (start, end) in &row.highs {
            let x = TICK_LEFT + start / until * (SPAN - TICK_LEFT - 6.0);
            let w = ((end - start) / until * (SPAN - TICK_LEFT - 6.0)).max(1.5);
            let _ = writeln!(
                out,
                "<rect class=\"plot-level\" x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" \
                 height=\"{WAVE_ROW:.1}\" rx=\"1\"><title>{} {:.0}–{:.0}</title></rect>",
                escape(&row.name),
                start,
                end
            );
        }
    }
    (out, height)
}

/// A bus is drawn as rows, not as a timeline: the spine is a rule down the left, the master sits
/// beside it, and every card is a line of text at its own row. Nothing overlaps, so the height is
/// the card count and the picture needs no collision rules.
fn bus_svg(bus: &Bus) -> String {
    let rows = bus.cards.len().max(1) as f64;
    let height = BUS_TOP + rows * BUS_ROW + 10.0;
    let spine_top = BUS_TOP - 8.0;
    let spine_bottom = BUS_TOP + rows * BUS_ROW - 12.0;
    let master_y = BUS_TOP + (rows - 1.0) * BUS_ROW / 2.0;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "<rect class=\"plot-frame\" x=\"0\" y=\"0\" width=\"{BUS_W:.1}\" height=\"{height:.1}\" rx=\"4\"/>"
    );
    // The master, and the wire from it into the spine.
    let _ = writeln!(
        out,
        "<rect class=\"plot-master\" x=\"14\" y=\"{master_y:.1}\" width=\"{MASTER_W:.1}\" \
         height=\"46\" rx=\"3\"/>"
    );
    let _ = writeln!(
        out,
        "<text class=\"plot-master-name\" x=\"{:.1}\" y=\"{:.1}\">{}</text>",
        14.0 + MASTER_W / 2.0,
        master_y + 20.0,
        escape(&bus.master)
    );
    let _ = writeln!(
        out,
        "<text class=\"plot-master-note\" x=\"{:.1}\" y=\"{:.1}\">{}</text>",
        14.0 + MASTER_W / 2.0,
        master_y + 33.0,
        escape(&bus.master_note)
    );
    let _ = writeln!(
        out,
        "<line class=\"plot-wire\" x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{SPINE_X}\" y2=\"{:.1}\"/>",
        14.0 + MASTER_W,
        master_y + 23.0,
        master_y + 23.0
    );
    // The spine, and its name.
    let _ = writeln!(
        out,
        "<rect class=\"plot-spine\" x=\"{SPINE_X}\" y=\"{spine_top:.1}\" width=\"8\" \
         height=\"{:.1}\" rx=\"2\"/>",
        spine_bottom - spine_top
    );
    let _ = writeln!(
        out,
        "<text class=\"plot-spine-label\" x=\"{:.1}\" y=\"{:.1}\" \
         transform=\"rotate(-90 {:.1} {:.1})\">{}</text>",
        SPINE_X + 4.0,
        spine_top - 6.0,
        SPINE_X + 4.0,
        spine_top - 6.0,
        escape(&bus.spine)
    );

    for (index, card) in bus.cards.iter().enumerate() {
        let y = BUS_TOP + index as f64 * BUS_ROW;
        let mid = y + 17.0;
        let category = if card.driver.is_some() {
            format!("plot-cell {}", card.category.name())
        } else {
            "plot-cell plot-waiting".to_string()
        };
        let _ = writeln!(
            out,
            "<line class=\"plot-wire\" x1=\"{:.1}\" y1=\"{mid:.1}\" x2=\"{CARD_X}\" y2=\"{mid:.1}\"/>",
            SPINE_X + 8.0
        );
        let _ = writeln!(
            out,
            "<circle class=\"plot-dot\" cx=\"{:.1}\" cy=\"{mid:.1}\" r=\"3\"/>",
            SPINE_X + 4.0
        );
        let _ = writeln!(
            out,
            "<rect class=\"{category}\" x=\"{CARD_X}\" y=\"{y:.1}\" width=\"{CARD_W:.1}\" \
             height=\"34\" rx=\"3\"/>"
        );
        let _ = writeln!(
            out,
            "<text class=\"plot-card-name\" x=\"{:.1}\" y=\"{:.1}\">{}</text>",
            CARD_X + 12.0,
            y + 15.0,
            escape(&card.name)
        );
        let _ = writeln!(
            out,
            "<text class=\"plot-card-detail\" x=\"{:.1}\" y=\"{:.1}\">{}</text>",
            CARD_X + 12.0,
            y + 27.0,
            escape(&card.detail)
        );
        let _ = writeln!(
            out,
            "<text class=\"plot-card-tag\" x=\"{:.1}\" y=\"{:.1}\">{}</text>",
            CARD_X + CARD_W - 12.0,
            y + 15.0,
            escape(&card.tag)
        );
        let _ = writeln!(
            out,
            "<text class=\"plot-card-driver\" x=\"{:.1}\" y=\"{:.1}\">{}</text>",
            CARD_X + CARD_W - 12.0,
            y + 27.0,
            escape(card.driver.as_deref().unwrap_or("no device yet"))
        );
    }
    out
}

/// A fourth renderer, where the noun has a form Mermaid already draws.
///
/// Mermaid is a *notation*, not a canvas: it knows how to draw a schedule and a graph, and it does
/// not know what a word's fields are. So this returns `None` rather than inventing a shape — a
/// timeline becomes a `gantt` (sections are lanes, tasks are bars) and a bus becomes a flowchart,
/// and the rest stay in [`native`], which can say any figure.
pub fn mermaid(figure: &Figure) -> Option<String> {
    let mut out = String::new();
    match &figure.plot {
        // `x` is a plain number, so a trace in microseconds needs no date and no formatting.
        Plot::Timeline(timeline) => {
            let _ = writeln!(out, "gantt");
            let _ = writeln!(out, "  title {}", clean(&figure.title));
            let _ = writeln!(out, "  dateFormat x");
            for (lane_index, lane) in timeline.lanes.iter().enumerate() {
                let _ = writeln!(out, "  section {}", clean(&lane.name));
                for (bar_index, bar) in lane.bars.iter().enumerate() {
                    let _ = writeln!(
                        out,
                        "  {} :l{lane_index}t{bar_index}, {:.0}, {:.0}",
                        task(&bar.label),
                        bar.start,
                        bar.end
                    );
                }
            }
        }
        Plot::Bus(bus) => {
            let _ = writeln!(out, "flowchart LR");
            let _ = writeln!(out, "  {}[\"{}\"]", id("master"), clean(&bus.master));
            for (index, card) in bus.cards.iter().enumerate() {
                let node = id(&card.name);
                let _ = writeln!(
                    out,
                    "  {node}[\"{}\\n{} · {}\"]",
                    clean(&card.name),
                    clean(&card.tag),
                    clean(card.driver.as_deref().unwrap_or("nothing yet"))
                );
                let _ = writeln!(out, "  master --> {node}");
                let _ = index;
            }
        }
        // A schematic is already a graph, so Mermaid draws it as one: a subgraph per column, a
        // node per box, an arrow per wire. The one thing it cannot say is a wire that crosses a
        // column, which is why the model keeps the columns in signal order.
        Plot::Schematic(schematic) => {
            let _ = writeln!(out, "flowchart LR");
            for (index, column) in schematic.columns.iter().enumerate() {
                let _ = writeln!(out, "  subgraph c{index}[\"{}\"]", clean(column));
                for unit in schematic.units.iter().filter(|u| usize::from(u.column) == index) {
                    let _ = writeln!(
                        out,
                        "    {}[\"{}\n{}\"]",
                        id(&unit.id),
                        clean(&unit.name),
                        clean(&unit.detail)
                    );
                }
                let _ = writeln!(out, "  end");
            }
            for wire in &schematic.wires {
                let arrow = if wire.dashed { "-.->" } else { "-->" };
                if wire.label.is_empty() {
                    let _ = writeln!(out, "  {} {arrow} {}", id(&wire.from), id(&wire.to));
                } else {
                    let _ = writeln!(
                        out,
                        "  {} {arrow}|\"{}\"| {}",
                        id(&wire.from),
                        clean(&wire.label),
                        id(&wire.to)
                    );
                }
            }
        }
        // A floorplan is a grid, and Mermaid has no grid worth 494 cells. What it has is a bar
        // chart, so the plan becomes the question a floorplan is asked first: which columns are
        // full. The grid itself stays in `svg` and `native`.
        Plot::Floor(floor) => {
            let first = floor.first_column;
            let columns = (floor.last_column - first + 1) as usize;
            let mut per_column = vec![0u32; columns];
            for site in &floor.sites {
                let index = (site.column - first) as usize;
                if index < columns {
                    per_column[index] += site.count;
                }
            }
            let peak = per_column.iter().copied().max().unwrap_or(1);
            let labels: Vec<String> = (0..columns)
                .map(|index| format!("\"{}\"", first + index as u32))
                .collect();
            let values: Vec<String> = per_column.iter().map(u32::to_string).collect();
            let _ = writeln!(out, "xychart-beta");
            let _ = writeln!(out, "  title \"cells per column\"");
            let _ = writeln!(out, "  x-axis [{}]", labels.join(", "));
            let _ = writeln!(out, "  y-axis \"cells\" 0 --> {}", peak.max(1));
            let _ = writeln!(out, "  bar [{}]", values.join(", "));
        }
        // A wave is not a schedule Mermaid can draw: a gantt of a level would be a task per
        // stretch, which is a picture of the same thing with the meaning squeezed out.
        Plot::Bitfield(_) | Plot::Strip(_) | Plot::Wave(_) => return None,
    }
    Some(out)
}

/// A node id Mermaid accepts: letters, digits and underscores.
fn id(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'n');
    }
    out
}

/// Inside a quoted label, Mermaid only needs the quotes and the brackets to be safe. A Rust path
/// is written `module::item`, so a colon is a character here, not a delimiter.
fn clean(text: &str) -> String {
    text.replace('[', "(")
        .replace(']', ")")
        .replace('"', "'")
}

/// A gantt task line is `name :id, start, end`, so a colon in the name has to become something else
/// — the one place the notation's own punctuation is not free.
fn task(text: &str) -> String {
    clean(text).replace(':', "·")
}

/// The third renderer: the figure as native chat components.
///
/// `svg` draws it, `to_json` hands the model to another painter, and this degrades it to what a
/// chat can show — numbers, a bar chart, a table. That is the test of the vocabulary: a noun that
/// cannot be said in any of the three was a drawing wearing a noun's name.
///
/// The block is the Agents window's `vscode-ui` fence; its components are the surface's, not ours,
/// so nothing here styles anything.
pub fn native(figure: &Figure) -> String {
    let mut out = String::from("```vscode-ui\n");
    match &figure.plot {
        Plot::Timeline(timeline) => timeline_native(timeline, figure, &mut out),
        Plot::Floor(floor) => {
            let mut sites: Vec<&Site> = floor.sites.iter().collect();
            sites.sort_by_key(|site| std::cmp::Reverse(site.count));
            let total: u32 = floor.sites.iter().map(|site| site.count).sum();
            out.push_str("<Columns>\n");
            out.push_str(&format!(
                "  <Metric label=\"cells\" value=\"{total}\" />\n"
            ));
            out.push_str(&format!(
                "  <Metric label=\"occupied sites\" value=\"{}\" />\n",
                floor.sites.len()
            ));
            out.push_str(&format!(
                "  <Metric label=\"busiest\" value=\"{} cells\" />\n",
                sites.first().map_or(0, |site| site.count)
            ));
            out.push_str("</Columns>\n");
            out.push_str("<Table caption=\"where the logic landed\">\n");
            out.push_str("  <Column>site</Column>\n");
            out.push_str("  <Column align=\"end\">cells</Column>\n");
            out.push_str("  <Column>what</Column>\n");
            for site in sites.iter().take(8) {
                out.push_str("  <Row>\n");
                out.push_str(&format!(
                    "    <Cell>X{} Y{}</Cell>\n",
                    site.column, site.row
                ));
                out.push_str(&format!("    <Cell>{}</Cell>\n", site.count));
                out.push_str(&format!("    <Cell>{}</Cell>\n", escape(&site.note)));
                out.push_str("  </Row>\n");
            }
            out.push_str("</Table>\n");
        }
        Plot::Wave(wave) => {
            out.push_str("<Table caption=\"when each line was high\">\n");
            out.push_str("  <Column>line</Column>\n");
            out.push_str("  <Column align=\"end\">high for</Column>\n");
            out.push_str("  <Column>carried</Column>\n");
            for row in &wave.rows {
                let high: f64 = row.highs.iter().map(|(a, b)| b - a).sum();
                out.push_str("  <Row>\n");
                out.push_str(&format!("    <Cell>{}</Cell>\n", escape(&row.name)));
                out.push_str(&format!(
                    "    <Cell>{:.0} {}</Cell>\n",
                    high, wave.unit
                ));
                out.push_str(&format!(
                    "    <Cell>{}</Cell>\n",
                    escape(if row.note.is_empty() { "—" } else { &row.note })
                ));
                out.push_str("  </Row>\n");
            }
            out.push_str("</Table>\n");
        }
        Plot::Bitfield(bitfield) => {
            out.push_str("<Table caption=\"the fields of the word\">\n");
            out.push_str("  <Column>field</Column>\n");
            out.push_str("  <Column align=\"end\">high</Column>\n");
            out.push_str("  <Column align=\"end\">low</Column>\n");
            out.push_str("  <Column align=\"end\">bits</Column>\n");
            for field in &bitfield.fields {
                out.push_str("  <Row>\n");
                out.push_str(&format!("    <Cell>{}</Cell>\n", escape(&field.name)));
                out.push_str(&format!("    <Cell>{}</Cell>\n", field.hi));
                out.push_str(&format!("    <Cell>{}</Cell>\n", field.lo));
                out.push_str(&format!(
                    "    <Cell>{}</Cell>\n",
                    field.hi.saturating_sub(field.lo) + 1
                ));
                out.push_str("  </Row>\n");
            }
            out.push_str("</Table>\n");
        }
        Plot::Strip(strip) => {
            out.push_str("<Table caption=\"what is where\">\n");
            out.push_str("  <Column>span</Column>\n");
            out.push_str("  <Column align=\"end\">at</Column>\n");
            out.push_str("  <Column align=\"end\">size</Column>\n");
            for span in &strip.spans {
                out.push_str("  <Row>\n");
                out.push_str(&format!("    <Cell>{}</Cell>\n", escape(&span.name)));
                out.push_str(&format!("    <Cell>{:#x}</Cell>\n", span.at));
                out.push_str(&format!("    <Cell>{}</Cell>\n", span.size));
                out.push_str("  </Row>\n");
            }
            out.push_str("</Table>\n");
        }
        Plot::Schematic(schematic) => {
            out.push_str("<Columns>\n");
            out.push_str(&format!(
                "  <Metric label=\"units\" value=\"{}\" />\n",
                schematic.units.len()
            ));
            out.push_str(&format!(
                "  <Metric label=\"wires\" value=\"{}\" />\n",
                schematic.wires.len()
            ));
            out.push_str(&format!(
                "  <Metric label=\"stages\" value=\"{}\" />\n",
                schematic.columns.len()
            ));
            out.push_str("</Columns>\n");
            out.push_str("<Table caption=\"what is on the schematic\">\n");
            out.push_str("  <Column>unit</Column>\n");
            out.push_str("  <Column>stage</Column>\n");
            out.push_str("  <Column>what it is</Column>\n");
            for unit in &schematic.units {
                let stage = schematic
                    .columns
                    .get(usize::from(unit.column))
                    .map_or("", String::as_str);
                out.push_str("  <Row>\n");
                out.push_str(&format!("    <Cell>{}</Cell>\n", escape(&unit.name)));
                out.push_str(&format!("    <Cell>{}</Cell>\n", escape(stage)));
                out.push_str(&format!("    <Cell>{}</Cell>\n", escape(&unit.detail)));
                out.push_str("  </Row>\n");
            }
            out.push_str("</Table>\n");
        }
        Plot::Bus(bus) => {
            out.push_str("<Table caption=\"what answers on the bus\">\n");
            out.push_str("  <Column>card</Column>\n");
            out.push_str("  <Column>kind</Column>\n");
            out.push_str("  <Column>answered by</Column>\n");
            for card in &bus.cards {
                out.push_str("  <Row>\n");
                out.push_str(&format!("    <Cell>{}</Cell>\n", escape(&card.name)));
                out.push_str(&format!("    <Cell>{}</Cell>\n", escape(&card.tag)));
                out.push_str(&format!(
                    "    <Cell>{}</Cell>\n",
                    escape(card.driver.as_deref().unwrap_or("nothing yet"))
                ));
                out.push_str("  </Row>\n");
            }
            out.push_str("</Table>\n");
        }
    }
    if !figure.caption.is_empty() {
        out.push_str(&format!(
            "<Text variant=\"caption\">{}</Text>\n",
            escape(&figure.caption)
        ));
    }
    out.push_str("```");
    out
}

fn timeline_native(timeline: &Timeline, figure: &Figure, out: &mut String) {
    let spans: usize = timeline.lanes.iter().map(|lane| lane.bars.len()).sum();

    // A handful of spans is one thing that happened, and a chart of it is a chart of one row of
    // numbers. The widget for that is the list itself: what it was, when it started, how long.
    if spans <= 6 {
        timeline_card(timeline, out);
        return;
    }

    let mut kinds: Vec<&str> = Vec::new();
    for lane in &timeline.lanes {
        for bar in &lane.bars {
            if !kinds.contains(&bar.label.as_str()) {
                kinds.push(&bar.label);
            }
        }
    }

    out.push_str("<Columns>\n");
    out.push_str(&format!("  <Metric label=\"spans\" value=\"{spans}\" />\n"));
    out.push_str(&format!(
        "  <Metric label=\"lanes\" value=\"{}\" />\n",
        timeline.lanes.len()
    ));
    out.push_str(&format!(
        "  <Metric label=\"wall time\" value=\"{:.0} {}\" />\n",
        timeline.duration, timeline.unit
    ));
    out.push_str("</Columns>\n");

    out.push_str(&format!(
        "<BarChart title=\"spans per lane\" unit=\"spans\">\n"
    ));
    for lane in timeline.lanes.iter().take(24) {
        out.push_str(&format!(
            "  <Bar label=\"{}\" value=\"{}\" />\n",
            escape(&lane.name),
            lane.bars.len()
        ));
    }
    out.push_str("</BarChart>\n");

    out.push_str(&format!(
        "<Table caption=\"{}\"",
        escape(if figure.title.is_empty() {
            "what each lane did"
        } else {
            &figure.title
        })
    ));
    out.push_str(">\n");
    out.push_str("  <Column>lane</Column>\n");
    for kind in kinds.iter().take(10) {
        out.push_str(&format!("  <Column align=\"end\">{}</Column>\n", escape(kind)));
    }
    for lane in timeline.lanes.iter().take(12) {
        out.push_str("  <Row>\n");
        out.push_str(&format!("    <Cell>{}</Cell>\n", escape(&lane.name)));
        for kind in kinds.iter().take(10) {
            let count = lane.bars.iter().filter(|bar| bar.label == *kind).count();
            out.push_str(&format!("    <Cell>{count}</Cell>\n"));
        }
        out.push_str("  </Row>\n");
    }
    out.push_str("</Table>\n");
}

/// A run short enough to read as a list: the small widget.
///
/// One instruction's fetch and its transactions are three or four bars. Drawn full width they are
/// a chart of nothing; listed, they are the instruction. This is what keeps a trace in the corner
/// of a conversation instead of across it.
fn timeline_card(timeline: &Timeline, out: &mut String) {
    let mut bars: Vec<(&str, &Bar)> = Vec::new();
    for lane in &timeline.lanes {
        for bar in &lane.bars {
            bars.push((lane.name.as_str(), bar));
        }
    }
    bars.sort_by(|a, b| {
        a.1.start
            .partial_cmp(&b.1.start)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    out.push_str("<Columns>\n");
    out.push_str(&format!(
        "  <Metric label=\"spans\" value=\"{}\" />\n",
        bars.len()
    ));
    out.push_str(&format!(
        "  <Metric label=\"time\" value=\"{:.0} {}\" />\n",
        timeline.duration, timeline.unit
    ));
    if let Some((last, _)) = bars.last() {
        let _ = last;
    }
    out.push_str("</Columns>\n");

    out.push_str("<Table caption=\"what happened, in order\">\n");
    out.push_str("  <Column>step</Column>\n");
    out.push_str("  <Column>about</Column>\n");
    out.push_str("  <Column align=\"end\">took</Column>\n");
    for (lane, bar) in &bars {
        // A single-lane trace is grouped by kind, so the lane already says what the bar is.
        let step = if *lane == bar.label {
            bar.label.clone()
        } else {
            format!("{lane} · {}", bar.label)
        };
        out.push_str("  <Row>\n");
        out.push_str(&format!("    <Cell>{}</Cell>\n", escape(&step)));
        out.push_str(&format!(
            "    <Cell>{}</Cell>\n",
            escape(if bar.detail.is_empty() { "—" } else { &bar.detail })
        ));
        out.push_str(&format!(
            "    <Cell>{:.0} {}</Cell>\n",
            bar.end - bar.start,
            timeline.unit
        ));
        out.push_str("  </Row>\n");
    }
    out.push_str("</Table>\n");
}

/// The figure as JSON: the model, with no geometry in it.
///
/// A target that draws its own shapes (the gpui window, a future print view) needs the fields and
/// their categories, not one renderer's opinion about where a bit sits. The page's own renderer
/// carries both — see [`crate::html::tree_to_json`] — so neither has to guess at the other.
pub fn to_json(figure: &Figure) -> crate::html::Json {
    use crate::html::Json;

    let plot = match &figure.plot {
        Plot::Bitfield(bitfield) => Json::Object(vec![
            ("kind", Json::text("bitfield")),
            ("width", Json::Number(u64::from(bitfield.width))),
            (
                "fields",
                Json::Array(
                    bitfield
                        .fields
                        .iter()
                        .map(|field| {
                            Json::Object(vec![
                                ("name", Json::text(field.name.clone())),
                                ("hi", Json::Number(u64::from(field.hi))),
                                ("lo", Json::Number(u64::from(field.lo))),
                                ("category", Json::text(field.category.name())),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]),
        Plot::Strip(strip) => Json::Object(vec![
            ("kind", Json::text("strip")),
            ("from", Json::Number(strip.from)),
            ("to", Json::Number(strip.to)),
            (
                "spans",
                Json::Array(
                    strip
                        .spans
                        .iter()
                        .map(|span| {
                            Json::Object(vec![
                                ("name", Json::text(span.name.clone())),
                                ("at", Json::Number(span.at)),
                                ("size", Json::Number(span.size)),
                                ("category", Json::text(span.category.name())),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]),
        Plot::Floor(floor) => Json::Object(vec![
            ("kind", Json::text("floor")),
            ("columns", Json::Number(u64::from(floor.last_column - floor.first_column + 1))),
            ("rows", Json::Number(u64::from(floor.last_row - floor.first_row + 1))),
            (
                "sites",
                Json::Array(
                    floor
                        .sites
                        .iter()
                        .map(|site| {
                            Json::Object(vec![
                                ("x", Json::Number(u64::from(site.column))),
                                ("y", Json::Number(u64::from(site.row))),
                                ("count", Json::Number(u64::from(site.count))),
                                ("category", Json::text(site.category.name())),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]),
        Plot::Wave(wave) => Json::Object(vec![
            ("kind", Json::text("wave")),
            ("until", Json::Number(wave.until as u64)),
            ("unit", Json::text(wave.unit.clone())),
            (
                "rows",
                Json::Array(
                    wave.rows
                        .iter()
                        .map(|row| {
                            Json::Object(vec![
                                ("name", Json::text(row.name.clone())),
                                ("note", Json::text(row.note.clone())),
                                (
                                    "highs",
                                    Json::Array(
                                        row.highs
                                            .iter()
                                            .map(|(start, end)| {
                                                Json::Array(vec![
                                                    Json::Number(*start as u64),
                                                    Json::Number(*end as u64),
                                                ])
                                            })
                                            .collect(),
                                    ),
                                ),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]),
        Plot::Timeline(timeline) => Json::Object(vec![
            ("kind", Json::text("timeline")),
            ("duration", Json::Number(timeline.duration as u64)),
            ("unit", Json::text(timeline.unit.clone())),
            (
                "lanes",
                Json::Array(
                    timeline
                        .lanes
                        .iter()
                        .map(|lane| {
                            Json::Object(vec![
                                ("name", Json::text(lane.name.clone())),
                                (
                                    "bars",
                                    Json::Array(
                                        lane.bars
                                            .iter()
                                            .map(|bar| {
                                                Json::Object(vec![
                                                    ("label", Json::text(bar.label.clone())),
                                                    ("start", Json::Number(bar.start as u64)),
                                                    ("end", Json::Number(bar.end as u64)),
                                                ])
                                            })
                                            .collect(),
                                    ),
                                ),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]),
        Plot::Schematic(schematic) => Json::Object(vec![
            ("kind", Json::text("schematic")),
            (
                "zoom",
                Json::Array(schematic.zoom.iter().map(to_json).collect()),
            ),
            (
                "columns",
                Json::Array(schematic.columns.iter().map(|c| Json::text(c.clone())).collect()),
            ),
            (
                "units",
                Json::Array(
                    schematic
                        .units
                        .iter()
                        .map(|unit| {
                            Json::Object(vec![
                                ("id", Json::text(unit.id.clone())),
                                ("name", Json::text(unit.name.clone())),
                                ("detail", Json::text(unit.detail.clone())),
                                ("column", Json::Number(u64::from(unit.column))),
                                ("row", Json::Number(u64::from(unit.row))),
                                ("kind", Json::text(unit.kind.name())),
                                ("category", Json::text(unit.category.name())),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "wires",
                Json::Array(
                    schematic
                        .wires
                        .iter()
                        .map(|wire| {
                            Json::Object(vec![
                                ("from", Json::text(wire.from.clone())),
                                ("to", Json::text(wire.to.clone())),
                                ("label", Json::text(wire.label.clone())),
                                ("category", Json::text(wire.category.name())),
                                ("dashed", Json::Bool(wire.dashed)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]),
        Plot::Bus(bus) => Json::Object(vec![
            ("kind", Json::text("bus")),
            ("master", Json::text(bus.master.clone())),
            ("master_note", Json::text(bus.master_note.clone())),
            ("spine", Json::text(bus.spine.clone())),
            (
                "cards",
                Json::Array(
                    bus.cards
                        .iter()
                        .map(|card| {
                            Json::Object(vec![
                                ("name", Json::text(card.name.clone())),
                                ("detail", Json::text(card.detail.clone())),
                                ("tag", Json::text(card.tag.clone())),
                                ("category", Json::text(card.category.name())),
                                (
                                    "driver",
                                    match &card.driver {
                                        Some(driver) => Json::text(driver.clone()),
                                        None => Json::Null,
                                    },
                                ),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]),
    };

    Json::Object(vec![
        ("title", Json::text(figure.title.clone())),
        ("caption", Json::text(figure.caption.clone())),
        ("plot", plot),
    ])
}

/// A name short enough to sit inside a cell, with the whole name in the tooltip.
/// As much of a name as a cell `width` units wide can hold, `…` when it is cut. Widened with the
/// cell, so a register called `mtimecmp` fits inside the span it labels.
fn short(name: &str, width: f64) -> String {
    let room = (width / 6.6).floor().max(3.0) as usize;
    if name.chars().count() <= room {
        name.to_string()
    } else {
        let head: String = name.chars().take(room.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

/// Text is raw in the model and escaped by the target, like every other string in a page.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word() -> Bitfield {
        Bitfield {
            width: 32,
            fields: vec![
                Field { name: "funct7".into(), hi: 31, lo: 25, category: Category::One },
                Field { name: "rs2".into(), hi: 24, lo: 20, category: Category::Two },
                Field { name: "rs1".into(), hi: 19, lo: 15, category: Category::Three },
                Field { name: "funct3".into(), hi: 14, lo: 12, category: Category::One },
                Field { name: "rd".into(), hi: 11, lo: 7, category: Category::Four },
                Field { name: "opcode".into(), hi: 6, lo: 0, category: Category::Five },
            ],
        }
    }

    /// The first field is the most significant one, and the last is the opcode at bit zero: a
    /// word reads left to right in the order the manual prints it.
    #[test]
    fn a_word_runs_from_the_most_significant_bit_to_the_least() {
        let svg = svg(&Figure {
            title: "R format".into(),
            caption: String::new(),
            plot: Plot::Bitfield(word()),
        });
        let opcode = svg.find("opcode").expect("the opcode is drawn");
        let funct7 = svg.find("funct7").expect("funct7 is drawn");
        assert!(funct7 < opcode, "funct7 is left of the opcode");
        assert!(svg.contains("[31:25]"), "the bits are spelled");
        assert!(svg.contains("cat-5"), "the opcode carries its category, not a colour");
        assert!(!svg.contains("fill=\"#"), "no hex reaches the picture");
    }

    /// A strip places spans by where they start, and a span smaller than a pixel is still drawn.
    #[test]
    fn a_strip_places_spans_by_address_and_floors_the_tiny_ones() {
        let svg = svg(&Figure {
            title: "the address space".into(),
            caption: String::new(),
            plot: Plot::Strip(Strip {
                from: 0,
                to: 0x1_0000_0000,
                spans: vec![
                    Span { name: "memory0".into(), at: 0, size: 0x2000, category: Category::One },
                    Span { name: "console0".into(), at: 0x8000_0000, size: 0x1000, category: Category::Two },
                ],
            }),
        });
        assert!(svg.contains("memory0") && svg.contains("console0"));
        assert!(svg.contains("0x80000000"), "the base is in the tooltip");
        assert!(svg.contains("width=\"2.0\""), "a 4 KiB device is drawn at the floor");
    }

    /// Overlapping fields would draw two cells in one place; the model is not trusted to be sane.
    #[test]
    fn a_field_past_the_word_is_clipped_rather_than_drawn_outside_it() {
        let svg = svg(&Figure {
            title: "too wide".into(),
            caption: String::new(),
            plot: Plot::Bitfield(Bitfield {
                width: 8,
                fields: vec![Field { name: "big".into(), hi: 31, lo: 0, category: Category::One }],
            }),
        });
        assert!(svg.contains("[7:0]"), "the field is clipped to the word: {svg}");
    }
}
