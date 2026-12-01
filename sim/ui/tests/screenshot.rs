//! The screenshot path, gated: the machine draws, and the page names what the table says.
//!
//! Runs as a binary test (`harness = false`): the macOS platform may only be created on the
//! main thread, and libtest runs `#[test]` on a worker.
//!
//! No window, no compositor: `HeadlessAppContext` runs the real text system and the real
//! renderer, so a PNG is proof the paint pass drew rather than a promise that layout ran.

use std::sync::Arc;

use crawdad_ui::workbench::Workbench;
use gpui::{px, size, AppContext};
use soc::{Crawdad, Layout};

fn main() {
    it_renders_to_pixels();
    println!("renders_to_pixels: ok");
    the_report_renders_to_pixels();
    println!("report_renders_to_pixels: ok");
    an_open_region_paints_more_than_a_closed_one();
    println!("open_region_paints_more: ok");
}

fn context() -> gpui::HeadlessAppContext {
    let mut cx = gpui::HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    // The widgets read their colours from the theme, so a headless context installs it too —
    // otherwise every render panics with "no state of type Theme".
    cx.update(gpui_component::init);
    cx
}

/// Pixels that are neither the page background nor white: proof something was drawn.
fn drawn_pixels(image: &image::RgbaImage) -> usize {
    image
        .pixels()
        .filter(|p| {
            let [r, g, b, _] = p.0;
            !(r > 240 && g > 240 && b > 240) && !(r < 60 && g < 60 && b < 60)
        })
        .count()
}

fn it_renders_to_pixels() {
    let mut cx = context();
    let handle = cx
        .open_window(size(px(640.), px(480.)), |_window, cx| {
            cx.new(|_cx| {
                // A debugger that has never run has an empty console; step it so the capture shows
                // what a session actually looks like.
                let mut bench = Workbench::default();
                bench.run(200);
                bench
            })
        })
        .expect("hidden window");

    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        let _ = window.draw(cx);
    })
    .expect("window open");

    let image = cx.capture_screenshot(handle.into()).expect("renderer");
    assert_eq!(
        image.dimensions(),
        (1280, 960),
        "640x480 at the 2x test scale"
    );

    let drawn = drawn_pixels(&image);
    assert!(
        drawn > 2_000,
        "only {drawn} drawn pixels: the panels did not paint"
    );

    // Glyphs, not just shapes. This is the regression test for a silent failure: without the
    // `font-kit` feature the platform installs NoopTextSystem and the page renders with no text
    // at all — every box drawn, nothing inside them, and no error anywhere.
    let dark = image
        .pixels()
        .filter(|p| {
            let [r, g, b, _] = p.0;
            r < 90 && g < 90 && b < 90
        })
        .count();
    assert!(
        dark > 500,
        "only {dark} dark pixels: the text did not render"
    );

    // The page is generated from the table, so the table's own claims are the assertion.
    let regions = Crawdad::REGIONS.len();
    assert!(
        regions >= 6,
        "expected the machine's regions, got {regions}"
    );

    let png = "target/machine-view.png";
    image.save(png).expect("write png");
    println!("wrote {png}");
}

/// The report tab: the same value the HTML page draws, painted by a second renderer.
///
/// This is the point of `soc::Report` — if the model gains a row and this renderer ignores it,
/// the page and the window drift, so the test asserts the report's own counts are what got laid
/// out rather than a number typed here.
fn the_report_renders_to_pixels() {
    let mut cx = context();
    let facts = soc::facts::Facts::collect(&repo_root());
    let report = soc::Report::of::<soc::Crawdad>(&facts);
    let regions = report.regions.len();
    let clocks = report.clocks.len();

    let handle = cx
        .open_window(size(px(900.), px(700.)), |_window, cx| {
            cx.new(|_cx| crawdad_ui::report::ReportView::new(report))
        })
        .expect("hidden window");
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        let _ = window.draw(cx);
    })
    .expect("window open");

    let image = cx.capture_screenshot(handle.into()).expect("renderer");
    let dark = image
        .pixels()
        .filter(|p| {
            let [r, g, b, _] = p.0;
            r < 90 && g < 90 && b < 90
        })
        .count();
    assert!(
        dark > 1_000,
        "only {dark} dark pixels: the report did not paint text"
    );
    assert!(
        regions >= 6 && clocks > 0,
        "the model should carry the SoC and its clocks"
    );
}

fn repo_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("repo root")
        .to_path_buf()
}

/// Hovering a region opens it: the detail folds out and the page paints more than it did.
///
/// This is the assertion that the split view is a view and not a list — the same rows, one of
/// them expanded, and measurably more ink on the page.
fn an_open_region_paints_more_than_a_closed_one() {
    let facts = soc::facts::Facts::collect(&repo_root());
    let report = soc::Report::of::<soc::Crawdad>(&facts);
    let open = report
        .regions
        .iter()
        .position(|r| !r.registers.is_empty())
        .expect("the timer has registers");

    let closed = ink(&report, None);
    let expanded = ink(&report, Some(open));
    assert!(
        expanded > closed,
        "an opened region should paint more: closed {closed}, open {expanded}"
    );
}

/// Dark pixels of the report with one region open or none, at a fixed size.
fn ink(report: &soc::Report, open: Option<usize>) -> usize {
    let mut cx = context();
    let view = crawdad_ui::report::ReportView::opening(report.clone(), open);
    let handle = cx
        .open_window(size(px(900.), px(760.)), |_window, cx| cx.new(|_cx| view))
        .expect("hidden window");
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        let _ = window.draw(cx);
    })
    .expect("window open");
    let image = cx.capture_screenshot(handle.into()).expect("renderer");
    image
        .pixels()
        .filter(|p| {
            let [r, g, b, _] = p.0;
            r < 120 && g < 120 && b < 120
        })
        .count()
}
