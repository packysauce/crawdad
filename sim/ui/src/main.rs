//! Open crawdad's window: a debugger for the SoC, and the report beside it.
//!
//! The report is `soc::Report` — the same value the published page draws — read once at startup
//! from the layout and from this checkout's history.

use gpui::{point, px, size, AppContext, Application, Bounds, WindowBounds, WindowOptions};
use std::path::{Path, PathBuf};

use crawdad_ui::app::App;
use crawdad_ui::model::Stub;
use crawdad_ui::report::ReportView;
use crawdad_ui::workbench::Workbench;

fn main() {
    let report = ReportView::new(soc::Report::of::<soc::Crawdad>(&soc::facts::Facts::collect(&root())));

    let platform = gpui_platform::current_platform(false);
    Application::with_platform(platform).run(move |cx: &mut gpui::App| {
        let bounds = Bounds::new(point(px(80.), px(80.)), size(px(1120.), px(760.)));
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            move |_window, cx| {
                let bench = cx.new(|_cx| Workbench::default());
                let report = cx.new(|_cx| report);
                cx.new(|cx| App::new(bench, report, cx))
            },
        )
        .expect("open the crawdad window");
        cx.activate(true);
    });
}

/// The repository root: two levels above this crate's manifest.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("repo root").to_path_buf()
}
