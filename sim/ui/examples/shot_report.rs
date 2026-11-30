//! Capture the report tab to a PNG for review.
use std::sync::Arc;

use gpui::{px, size, AppContext, IntoElement, ParentElement, Render, Styled, Window};

fn main() {
    let facts = soc::facts::Facts::collect(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap());
    let report = soc::Report::of::<soc::Crawdad>(&facts);
    let mut cx = gpui::HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let handle = cx
        .open_window(size(px(1000.0), px(1100.0)), |_window, cx| {
            cx.new(|_cx| crawdad_ui::report::ReportView::new(report))
        })
        .expect("hidden window");
    cx.run_until_parked();
    cx.update_window(handle.into(), |_, window, cx| {
        let _ = window.draw(cx);
    })
    .expect("open");
    let image = cx.capture_screenshot(handle.into()).expect("renderer");
    image.save("target/report.png").expect("save");
    println!("wrote target/report.png");
}
