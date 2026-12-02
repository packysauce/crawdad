//! The fitter's placement, read back: where the logic landed on the device.
//!
//! `placement.csv` is one row per placed cell — `type,name,loc` with `loc` written the way the
//! vendor writes it, `FF_X37_Y5_N59`. The coordinate in the middle is the only part this cares
//! about: a floorplan is a picture of the array, and what matters is which sites are full.
//!
//! This is the raw-est 2D view of an FPGA build — the one a chip planner shows — and it is the
//! backdrop for the question a pipelining decision starts from: *where* is the logic, and *where*
//! is it crowded.

use soc::plot::{Floor, Figure, Plot, Site};
use soc::roles::Category;
use soc::silicon::Placement;

/// The fragment vocabulary, so a floorplan page is the same page as its neighbours.
const DOC_CSS: &str = include_str!("views/doc.css");

/// Read a `placement.csv` into the model: the file format belongs to `silicon`, and a view that
/// parsed it again would be a second opinion about the same fit.
pub fn parse(text: &str) -> Placement {
    Placement::parse_csv(text)
}

/// The floorplan: one site per coordinate, shaded by how many of its cells are used.
pub fn figure(placement: &Placement) -> Figure {
    let (first_column, last_column, first_row, last_row) = placement.extent();
    let sites: Vec<Site> = placement
        .sites()
        .into_iter()
        .map(|site| Site {
            column: site.column,
            row: site.row,
            count: site.cells,
            peak: site.peak,
            category: kind_category(&site.kind),
            note: format!("{} ×?, {}", site.kind, site.example),
        })
        .collect();

    Figure {
        title: "where the logic landed".to_string(),
        caption: format!(
            "{} placed cells on {} sites, X{}–{} by Y{}–{}. Colour is the resource, shade is how \
             full the site is: this is the grid a critical path is drawn across.",
            placement.cells.len(),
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
pub fn page(placement: &Placement) -> String {
    format!(
        "<style>\n{}{}{DOC_CSS}</style>\n<div class=\"frag\">\n<div class=\"hd\">Where did the logic land?</div><p class=\"note\">Each tile is a placement site. Compare resource kinds and how full each site is.</p>{}</div>\n",
        soc::roles::variables(":root"),
        soc::plot::STYLE,
        soc::plot::svg(&figure(placement))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use soc::plot::Plot;

    const CSV: &str = "type,name,loc
lcell,accum[0],FF_X37_Y5_N59
lcell,accum[1],FF_X37_Y5_N10
lcell,accum[2],FF_X38_Y5_N10
io,clk,FRACTIONALPLL_X54_Y1_N0
";

    /// The picture is the model's sites: same extent, same busiest cell, same shade reference.
    #[test]
    fn the_picture_is_the_placement() {
        let placement = parse(CSV);
        let figure = figure(&placement);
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
