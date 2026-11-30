//! The window: a debugger and a report, one tab each.

use gpui::{div, prelude::*, Context, Render, SharedString, Window};

use crate::theme::Tokens;

use crate::report::ReportView;
use crate::workbench::Workbench;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Debug,
    Report,
}

pub struct App {
    pub tab: Tab,
    pub bench: gpui::Entity<Workbench<crate::model::Stub>>,
    pub report: gpui::Entity<ReportView>,
}

impl App {
    pub fn starting(
        bench: gpui::Entity<Workbench<crate::model::Stub>>,
        report: gpui::Entity<ReportView>,
        tab: Tab,
        cx: &mut Context<Self>,
    ) -> App {
        // The debugger owns the clock; tell it to paint when a frame has moved it.
        cx.observe(&bench, |_this, _, cx| cx.notify()).detach();
        App { tab, bench, report }
    }
}

impl Render for App {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Tokens::of(cx);
        let tab = |label: &'static str, which: Tab, current: Tab, cx: &mut Context<App>| {
            let lit = which == current;
            div()
                .id(SharedString::from(label))
                .px_3()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(if lit { t.accent } else { t.border })
                .text_xs()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.tab = which;
                    cx.notify();
                }))
                .child(label)
        };

        let body = match self.tab {
            Tab::Debug => div().flex_1().child(self.bench.clone()).into_any(),
            Tab::Report => div().flex_1().child(self.report.clone()).into_any(),
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            // The platform default is light text; the app owns its own surface.
            .bg(t.surface)
            .text_color(t.text)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .items_center()
                    .px_4()
                    .pt_3()
                    .child(div().text_xs().text_color(t.text_muted).child("crawdad"))
                    .child(tab("debugger", Tab::Debug, self.tab, cx))
                    .child(tab("report", Tab::Report, self.tab, cx)),
            )
            .child(body)
    }
}
