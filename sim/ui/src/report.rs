//! The report page, drawn with gpui.
//!
//! Same value as the HTML page: `soc::Report` is read once from the layout and the repository,
//! and each renderer draws it. This one is the window's — the published page is
//! `views/progress.rs`. Neither invents a number.

use gpui::{div, prelude::*, px, rgb, Div, Render, SharedString};

use soc::report::{mhz, size};
use soc::{Kind, Report};

pub struct ReportView {
    pub report: Report,
}

impl ReportView {
    pub fn new(report: Report) -> ReportView {
        ReportView { report }
    }
}

impl Render for ReportView {
    fn render(&mut self, _window: &mut gpui::Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let r = &self.report;

        let facts = div()
            .flex()
            .flex_row()
            .gap_2()
            .items_center()
            .child(chip("regions", r.regions.len().to_string(), true))
            .child(chip(
                "devices",
                r.regions.iter().filter(|x| x.device.is_some()).count().to_string(),
                true,
            ))
            .child(chip("clocks", r.clocks.len().to_string(), true))
            .child(chip("bus", format!("{}b", r.bus_bits), true))
            .child(chip(
                "spade",
                format!("{} files · {} lines", r.spade_files, r.spade_lines),
                false,
            ));

        let mut regions = div().flex().flex_col().gap_1();
        for region in &r.regions {
            let kind = match region.kind {
                Kind::Ram => "ram",
                Kind::Mmio => "mmio",
            };
            // The path is `console::console`; the last segment is the entity a reader cares about.
            let who = match region.device {
                Some(device) => device.rsplit("::").next().unwrap_or(device).to_string(),
                None => "no device yet".to_string(),
            };
            // The kind is carried by the border (lit = answered); the row says name, range, device.
            let _ = kind;
            regions = regions.child(row(
                region.name.to_string(),
                format!("{:#x} … {:#x}", region.base, region.end()),
                who,
                region.device.is_some(),
            ));
        }

        let mut clocks = div().flex().flex_col().gap_1();
        for clock in &r.clocks {
            clocks = clocks.child(row(
                clock.name.to_string(),
                mhz(clock.hz),
                clock.source.clone(),
                true,
            ));
        }

        let mut fields = div().flex().flex_row().flex_wrap().gap_1().items_end();
        for field in &r.fields {
            // One-bit fields still need room for a name, so widths get a floor and share the rest.
            let width = px(46.0 + field.bits as f32 * 8.5);
            fields = fields.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .w(width)
                            .h(px(24.0))
                            .rounded_sm()
                            .border_1()
                            .border_color(rgb(0xb4531f))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .child(field.name),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x5b616e))
                            .child(format!("{}b", field.bits)),
                    ),
            );
        }

        let heaviest = r.plan.iter().map(|p| p.added + p.removed).max().unwrap_or(1).max(1);
        let mut plan = div().flex().flex_col().gap_1();
        for stop in &r.plan {
            let churn = (stop.added + stop.removed) as f32 / heaviest as f32;
            plan = plan.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(if stop.built { 0xb4531f } else { 0x9aa2b1 }))
                            .child(if stop.built { "●" } else { "○" }),
                    )
                    .child(div().flex_1().text_xs().truncate().child(SharedString::from(stop.title.clone())))
                    .child(bar(churn)),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .size_full()
            .bg(rgb(0xf4f5f7))
            .text_color(rgb(0x16181d))
            .child(div().text_2xl().child(SharedString::from(r.name.to_string())))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(0x5b616e))
                    .child(SharedString::from(r.tagline.clone())),
            )
            .child(panel("at a glance", facts))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .child(div().flex().flex_col().w(px(320.0)).child(panel("regions", regions)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .gap_3()
                            .child(panel("clocks", clocks))
                            .child(panel(
                                format!("device interface · {} bits", r.bus_bits),
                                fields,
                            )),
                    ),
            )
            .child(panel("plan", plan))
    }
}

fn bar(fraction: f32) -> Div {
    let width = px(4.0 + 70.0 * fraction.clamp(0.0, 1.0));
    div()
        .w(px(74.0))
        .h(px(8.0))
        .rounded_sm()
        .bg(rgb(0xe6e8ec))
        .child(div().w(width).h(px(8.0)).rounded_sm().bg(rgb(0xb4531f)))
}

/// A row with two lines: what it is on the left and who answers on the right, then the
/// detail underneath at full width — an address range needs more room than half a panel.
fn row(label: String, value: String, who: String, lit: bool) -> Div {
    let accent = if lit { 0xb4531f } else { 0x9aa2b1 };
    div()
        .flex()
        .flex_col()
        .gap_1()
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(accent))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .text_xs()
                        .truncate()
                        .child(SharedString::from(label)),
                )
                .child(
                    div()
                        .text_xs()
                        .truncate()
                        .child(SharedString::from(who)),
                ),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(0x5b616e))
                .child(SharedString::from(value)),
        )
}

fn chip(label: &str, value: String, lit: bool) -> Div {
    let accent = if lit { 0xb4531f } else { 0x9aa2b1 };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(accent))
        .child(div().text_xs().text_color(rgb(0x5b616e)).child(SharedString::from(label)))
        .child(div().text_xs().child(SharedString::from(value)))
}

fn panel(title: impl Into<SharedString>, body: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(rgb(0xd3d6dd))
        .child(div().text_xs().text_color(rgb(0x5b616e)).child(title.into()))
        .child(body)
}
