//! The fitter's placement, read back: where the logic landed on the device.
//!
//! `placement.csv` is one row per placed cell — `type,name,loc` with `loc` written the way the
//! vendor writes it, `FF_X37_Y5_N59`. The coordinate in the middle is the only part this cares
//! about: a floorplan is a picture of the array, and what matters is which sites are full.
//!
//! This is the raw-est 2D view of an FPGA build — the one a chip planner shows — and it is the
//! backdrop for the question a pipelining decision starts from: *where* is the logic, and *where*
//! is it crowded.

use std::collections::BTreeMap;

use soc::plot::{Floor, Figure, Plot, Site};
use soc::roles::Category;

/// The fragment vocabulary, so a floorplan page is the same page as its neighbours.
const DOC_CSS: &str = include_str!("views/doc.css");

/// One row of the fitter's report.
pub struct Cell {
    pub kind: String,
    pub name: String,
    pub column: u32,
    pub row: u32,
}

impl Cell {
    /// `FF_X37_Y5_N59` → (37, 5). A location with no coordinate is not placeable, so it is not a
    /// cell — the fitter writes absolute locations for pins, and those are on the die's ring.
    pub fn parse(kind: &str, name: &str, loc: &str) -> Option<Cell> {
        let x = loc.split("X").nth(1)?.split('_').next()?.parse().ok()?;
        let y = loc.split("Y").nth(1)?.split('_').next()?.parse().ok()?;
        Some(Cell {
            kind: kind.to_string(),
            name: name.to_string(),
            column: x,
            row: y,
        })
    }
}

/// Read a `placement.csv`, skipping the header and anything without a coordinate.
pub fn parse(text: &str) -> Vec<Cell> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let mut parts = line.split(',');
            let kind = parts.next()?.trim();
            let name = parts.next()?.trim();
            let loc = parts.next()?.trim();
            Cell::parse(kind, name, loc)
        })
        .collect()
}

/// The floorplan: one site per coordinate, shaded by how many of its cells are used.
pub fn figure(cells: &[Cell]) -> Figure {
    let mut sites: BTreeMap<(u32, u32), (u32, BTreeMap<&str, u32>, &str)> = BTreeMap::new();
    for cell in cells {
        let entry = sites.entry((cell.column, cell.row)).or_default();
        entry.0 += 1;
        *entry.1.entry(cell.kind.as_str()).or_default() += 1;
        // Named for the first cell on the site: a floorplan tells you where to look, and a name
        // is how you look it up in the netlist.
        entry.2 = &cell.name;
    }
    let peak = sites.values().map(|(count, _, _)| *count).max().unwrap_or(1);
    let (first_column, last_column) = (
        cells.iter().map(|cell| cell.column).min().unwrap_or(0),
        cells.iter().map(|cell| cell.column).max().unwrap_or(0),
    );
    let (first_row, last_row) = (
        cells.iter().map(|cell| cell.row).min().unwrap_or(0),
        cells.iter().map(|cell| cell.row).max().unwrap_or(0),
    );

    let sites: Vec<Site> = sites
        .into_iter()
        .map(|((column, row), (count, kinds, first))| {
            let (kind, most) = kinds
                .into_iter()
                .max_by_key(|(_, count)| *count)
                .unwrap_or(("lcell", count));
            Site {
                column,
                row,
                count,
                peak,
                category: kind_category(kind),
                note: format!("{kind} ×{most}, {first}"),
            }
        })
        .collect();

    Figure {
        title: "where the logic landed".to_string(),
        caption: format!(
            "{} placed cells on {} sites, X{}–{} by Y{}–{}. Colour is the resource, shade is how \
             full the site is: this is the grid a critical path is drawn across.",
            cells.len(),
            sites.len(),
            first_column,
            last_column,
            first_row,
            last_row
        ),
        plot: Plot::Floor(Floor {
            first_column,
            last_column,
            first_row,
            last_row,
            sites,
        }),
    }
}

/// The resource a site is mostly made of: the four kinds a Cyclone V reports here.
fn kind_category(kind: &str) -> Category {
    match kind {
        "lcell" => Category::One,
        "io" => Category::Three,
        "ram" => Category::Four,
        "pll" => Category::Five,
        _ => Category::Two,
    }
}

/// A standalone fragment: the plan, then the caption under it.
pub fn page(cells: &[Cell]) -> String {
    format!(
        "<style>\n{}{}{DOC_CSS}</style>\n<div class=\"frag\">\n{}</div>\n",
        soc::roles::variables(":root"),
        soc::plot::STYLE,
        soc::plot::svg(&figure(cells))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = "type,name,loc
lcell,accum[0],FF_X37_Y5_N59
lcell,accum[1],FF_X37_Y5_N10
lcell,accum[2],FF_X38_Y5_N10
io,clk,FRACTIONALPLL_X54_Y1_N0
";

    /// A location the fitter wrote is a coordinate, and a row without one is not a placed cell.
    #[test]
    fn a_location_is_a_coordinate() {
        let cell = Cell::parse("lcell", "a", "FF_X37_Y5_N59").expect("a coordinate");
        assert_eq!((cell.column, cell.row), (37, 5));
        assert!(Cell::parse("io", "clk", "PIN_123").is_none(), "a pin is not a site");
    }

    /// The plan is per site, and a site's shade is measured against the busiest one — so the
    /// picture says "this one is full" without a legend.
    #[test]
    fn a_site_counts_its_cells() {
        let figure = figure(&parse(CSV));
        let Plot::Floor(floor) = &figure.plot else {
            panic!("a plan");
        };
        assert_eq!((floor.first_column, floor.last_column), (37, 54));
        assert_eq!((floor.first_row, floor.last_row), (1, 5));
        let busiest = floor
            .sites
            .iter()
            .find(|site| (site.column, site.row) == (37, 5))
            .expect("the busiest site");
        assert_eq!(busiest.count, 2);
        assert_eq!(busiest.peak, 2);
        assert!(busiest.note.contains("lcell"), "{}", busiest.note);
        assert_eq!(floor.sites.len(), 3, "two logic sites and one PLL");
    }
}
