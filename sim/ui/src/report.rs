//! The report page, drawn with gpui.
//!
//! Same value as the HTML page: `soc::Report` is read once from the layout and the repository,
//! and each renderer draws it. This one is the window's; the published page is
//! `views/progress.rs`. Neither invents a number, and this file names no colour — every shade
//! comes from [`Tokens`].
//!
//! The region view is a split: a minimap of the address space on the left, and one collapsed
//! line per region on the right. Hovering a line opens it — the detail folds out and everything
//! below moves down — and lights the matching block in the minimap, which is the fastest way to
//! answer "where does this thing live".

use gpui::{div, prelude::*, px, Context, Div, Render, SharedString, Window};

use soc::report::{mhz, size};
use soc::{Kind, Report};

use crate::theme::Tokens;

/// The minimap is this tall, so a tick per region stays legible at 4 GiB of address space.
const MINIMAP_H: f32 = 268.0;
/// Smallest block a region gets: an unmapped byte and a device page look the same otherwise.
const MIN_TICK: f32 = 7.0;
/// The address space, for turning an address into a fraction of the minimap.
const SPACE: f32 = 4_294_967_296.0;

pub struct ReportView {
    pub report: Report,
    /// Which region's line is open, if any.
    hover: Option<usize>,
}

impl ReportView {
    pub fn new(report: Report) -> ReportView {
        ReportView {
            report,
            hover: None,
        }
    }

    /// Open a region before the first frame: what a hover looks like, for a test that cannot
    /// move a pointer.
    pub fn opening(report: Report, region: Option<usize>) -> ReportView {
        ReportView {
            report,
            hover: region,
        }
    }

    pub fn open(&self) -> Option<usize> {
        self.hover
    }

    /// Point at a region (or at nothing). Only notifies when the answer changed, so a pointer
    /// moving inside one row does not repaint the window.
    fn point_at(&mut self, region: Option<usize>, cx: &mut Context<Self>) {
        if self.hover != region {
            self.hover = region;
            cx.notify();
        }
    }
}

impl Render for ReportView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Tokens::of(cx);
        let report = &self.report;
        let open = self.hover;

        let facts = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .child(chip(&t, "regions", report.regions.len().to_string(), true))
            .child(chip(
                &t,
                "devices",
                report
                    .regions
                    .iter()
                    .filter(|x| x.device.is_some())
                    .count()
                    .to_string(),
                true,
            ))
            .child(chip(&t, "clocks", report.clocks.len().to_string(), true))
            .child(chip(&t, "bus", format!("{}b", report.bus_bits), true))
            .child(chip(
                &t,
                "spade",
                format!(
                    "{} files · {} lines",
                    report.spade_files, report.spade_lines
                ),
                false,
            ));

        let regions = self.regions(&t, open, cx);

        let mut clocks = div().flex().flex_col().gap_1();
        for clock in &report.clocks {
            clocks = clocks.child(line(&t, clock.name, mhz(clock.hz), &clock.source, true));
        }

        let mut fields = div().flex().flex_row().flex_wrap().gap_1().items_end();
        for field in &report.fields {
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
                            .border_color(t.accent)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .child(field.name),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(t.text_muted)
                            .child(format!("{}b", field.bits)),
                    ),
            );
        }

        let heaviest = report
            .plan
            .iter()
            .map(|p| p.added + p.removed)
            .max()
            .unwrap_or(1)
            .max(1);
        let mut plan = div().flex().flex_col().gap_1();
        for stop in &report.plan {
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
                            .text_color(if stop.built { t.accent } else { t.text_muted })
                            .child(if stop.built { "●" } else { "○" }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .truncate()
                            .child(SharedString::from(stop.title.clone())),
                    )
                    .child(bar(&t, churn)),
            );
        }

        div()
            .id("report")
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .size_full()
            // The page is longer than the window; it scrolls rather than clipping the plan.
            .overflow_y_scroll()
            .bg(t.surface)
            .text_color(t.text)
            .child(
                div()
                    .text_2xl()
                    .child(SharedString::from(report.name.to_string())),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(t.text_muted)
                    .child(SharedString::from(report.tagline.clone())),
            )
            .child(panel(&t, "at a glance", facts))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w(px(420.0))
                            .child(panel(&t, "regions", regions)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w(px(560.0))
                            .gap_3()
                            .child(panel(&t, "clocks", clocks))
                            .child(panel(
                                &t,
                                format!("device interface · {} bits", report.bus_bits),
                                fields,
                            )),
                    ),
            )
            .child(panel(&t, "plan", plan))
    }
}

impl ReportView {
    /// The split view: minimap, then one line per region that opens on hover.
    fn regions(&self, t: &Tokens, open: Option<usize>, cx: &mut Context<Self>) -> Div {
        let mut ticks = div()
            .relative()
            .w(px(44.0))
            .h(px(MINIMAP_H))
            .rounded_sm()
            .bg(t.raised);
        let mut lines = div().flex().flex_col().gap_1().flex_1();

        for (i, region) in self.report.regions.iter().enumerate() {
            let lit = open == Some(i);
            let answered = region.device.is_some();
            let accent = if answered { t.accent } else { t.text_muted };

            // Position by address, size by proportion, floored so a page is still visible in 4 GiB.
            let top = (region.base as f32 / SPACE * MINIMAP_H).min(MINIMAP_H - MIN_TICK);
            let height = ((region.size as f32 / SPACE) * MINIMAP_H).max(MIN_TICK);
            let mut tick = div()
                .absolute()
                .left(px(if lit { 0.0 } else { 6.0 }))
                .top(px(top))
                .w(px(if lit { 44.0 } else { 32.0 }))
                .h(px(height))
                .rounded_sm()
                .bg(accent);
            if !answered {
                tick = tick.opacity(0.35);
            }
            ticks = ticks.child(tick);

            let mut head = div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .truncate()
                        .child(SharedString::from(region.name.to_string())),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(t.text_muted)
                        .child(SharedString::from(format!("{:#x}", region.base))),
                );

            if lit {
                head = head.child(div().text_xs().text_color(accent).child(if answered {
                    SharedString::from(region.device.unwrap_or("").to_string())
                } else {
                    SharedString::from("no device")
                }));
            }

            let mut lin = div()
                .id(SharedString::from(format!("region-{}", region.name)))
                .flex()
                .flex_col()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(if lit { t.accent } else { t.border })
                .bg(if lit { t.raised } else { t.surface })
                .cursor_pointer()
                .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                    this.point_at(if *hovered { Some(i) } else { None }, cx);
                }))
                .child(head);

            if lit {
                lin = lin.child(detail(t, region));
            }

            lines = lines.child(lin);
        }

        div()
            .flex()
            .flex_row()
            .items_start()
            .gap_3()
            .child(ticks)
            .child(lines)
    }
}

/// What a region says when it opens: where it ends, how big it is, who answers, and its registers.
fn detail(t: &Tokens, region: &soc::RegionRow) -> Div {
    let kind = match region.kind {
        Kind::Ram => "ram",
        Kind::Mmio => "mmio",
    };
    let device = match region.device {
        Some(device) => device.to_string(),
        None => "no device yet".to_string(),
    };
    let mut facts = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap_3()
        .child(muted(t, format!("{kind} · {}", size(region.size))))
        .child(muted(t, format!("ends {:#x}", region.end())))
        .child(muted(t, device));

    if !region.registers.is_empty() {
        let mut regs = div().flex().flex_col().gap_1();
        for (name, offset, width) in &region.registers {
            regs = regs.child(muted(t, format!("{name}  +{offset:#x}  {width} bits")));
        }
        facts = facts.child(regs);
    }

    div().flex().flex_col().gap_2().child(facts).child(
        div()
            .text_xs()
            .text_color(t.text_muted)
            .child(SharedString::from(region.doc.to_string())),
    )
}

fn muted(t: &Tokens, text: String) -> Div {
    div()
        .text_xs()
        .text_color(t.text_muted)
        .child(SharedString::from(text))
}

fn bar(t: &Tokens, fraction: f32) -> Div {
    let width = px(4.0 + 70.0 * fraction.clamp(0.0, 1.0));
    div()
        .w(px(74.0))
        .h(px(8.0))
        .rounded_sm()
        .bg(t.border)
        .child(div().w(width).h(px(8.0)).rounded_sm().bg(t.accent))
}

/// One collapsed line: what it is on the left, the detail on the right.
fn line(t: &Tokens, label: &str, value: String, who: &str, lit: bool) -> Div {
    let accent = if lit { t.accent } else { t.border };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(accent)
        .child(
            div()
                .w(px(88.0))
                .text_xs()
                .truncate()
                .child(SharedString::from(label.to_string())),
        )
        .child(
            div()
                .flex_1()
                .text_xs()
                .text_color(t.text_muted)
                .child(SharedString::from(value)),
        )
        .child(
            div()
                .text_xs()
                .text_color(t.text_muted)
                .truncate()
                .child(SharedString::from(who.to_string())),
        )
}

fn chip(t: &Tokens, label: &str, value: String, lit: bool) -> Div {
    let accent = if lit { t.accent } else { t.border };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(accent)
        .child(
            div()
                .text_xs()
                .text_color(t.text_muted)
                .child(SharedString::from(label.to_string())),
        )
        .child(div().text_xs().child(SharedString::from(value)))
}

fn panel(t: &Tokens, title: impl Into<SharedString>, body: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(t.border)
        .child(div().text_xs().text_color(t.text_muted).child(title.into()))
        .child(body)
}
