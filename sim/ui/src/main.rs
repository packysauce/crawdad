//! Open the workbench in a window.
//!
//! The view steps the machine once per frame and asks for the next frame while it can still
//! move, so the platform's own timer drives the machine rather than a loop of ours.

use gpui::{point, px, size, Application, AppContext, Bounds, WindowBounds, WindowOptions};

use crawdad_ui::workbench::Workbench;

fn main() {
    let platform = gpui_platform::current_platform(false);
    Application::with_platform(platform).run(|cx: &mut gpui::App| {
        let bounds = Bounds::new(point(px(80.), px(80.)), size(px(980.), px(680.)));
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_window, cx| cx.new(|_cx| Workbench::default()),
        )
        .expect("open the workbench window");
        cx.activate(true);
    });
}
