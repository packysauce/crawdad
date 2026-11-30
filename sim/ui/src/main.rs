//! Open crawdad's window: a debugger for the SoC, and the report beside it.
//!
//! The report is `soc::Report` — the same value the published page draws — read once at startup
//! from the layout and from this checkout's history.

use gpui::{point, px, size, AppContext, Application, Bounds, WindowBounds, WindowOptions};
use std::path::{Path, PathBuf};

use crawdad_ui::app::App;
use crawdad_ui::report::ReportView;
use crawdad_ui::workbench::Workbench;

fn main() {
    let report = ReportView::new(soc::Report::of::<soc::Crawdad>(
        &soc::facts::Facts::collect(&root()),
    ));

    let platform = gpui_platform::current_platform(false);
    Application::with_platform(platform).run(move |cx: &mut gpui::App| {
        // The theme is the single source of colour: widgets read tokens from it, never rgb().
        gpui_component::init(cx);

        let bounds = Bounds::new(point(px(80.), px(80.)), size(px(1120.), px(760.)));
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |_window, cx| {
                let bench = cx.new(|_cx| Workbench::default());
                let report = cx.new(|_cx| report);
                let tab = if std::env::args().any(|a| a == "report") {
                    crawdad_ui::app::Tab::Report
                } else {
                    crawdad_ui::app::Tab::Debug
                };
                cx.new(|cx| App::starting(bench, report, tab, cx))
            },
        )
        .expect("open the crawdad window");
        cx.activate(true);
    });
}

/// The repository root: two levels above this crate's manifest.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("repo root")
        .to_path_buf()
}
