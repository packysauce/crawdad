//! crawdad's window: the machine's own data, drawn.
//!
//! Every panel here is built from `machine` — the regions, the device interface, the clocks —
//! rather than from literals, so a device added to the table appears without touching this file.
//! That is the same rule the HTML views follow; this is the renderer that draws instead of
//! printing.
//!
//! The components are deliberately small and named: a [`chip`], a [`panel`], a [`bit_ladder`],
//! and the [`Target`] view that arranges them. A second screen (registers, a trace, a
//! framebuffer) reuses them.

#![deny(clippy::wildcard_enum_match_arm)]

pub mod app;
pub mod model;
pub mod report;
pub mod workbench;

use gpui::{div, prelude::*, px, rgb, Div, SharedString};
use soc::{bus_bits, Crawdad, Kind, Layout, DEVICE_OUT};

/// A small labelled box — the atom every panel is made of.
pub fn chip(label: impl Into<SharedString>, value: impl Into<SharedString>, lit: bool) -> Div {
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
                .text_xs()
                .text_color(rgb(0x5b616e))
                .child(label.into()),
        )
        .child(div().text_sm().child(value.into()))
}

/// A titled panel: the shape a section takes in a window.
pub fn panel(title: impl Into<SharedString>, body: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(rgb(0xd3d6dd))
        .child(
            div()
                .text_xs()
                .text_color(rgb(0x5b616e))
                .child(title.into()),
        )
        .child(body)
}

/// The device interface, laid out by width: the picture of the wire, from the same field list
/// the Spade view and the testbench header are generated from.
pub fn bit_ladder() -> Div {
    let mut row = div().flex().gap_1().items_end();
    for field in DEVICE_OUT {
        let bits = field.repr.bits();
        let width = px(24.0 + bits as f32 * 16.0);
        row = row.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .w(width)
                        .h(px(26.0))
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
                        .child(format!("{bits}b")),
                ),
        );
    }
    row
}

/// The machine: what the table says exists, and nothing that does not.
pub struct MachineView;

impl Render for MachineView {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl IntoElement {
        let mut regions = div().flex().flex_col().gap_1();
        for region in Crawdad::REGIONS {
            let lit = region.device.is_some();
            let kind = match region.kind {
                Kind::Ram => "ram",
                Kind::Mmio => "mmio",
            };
            let detail = match region.device {
                Some(device) => format!("{} · {device}", region.name),
                None => format!("{} · no device yet", region.name),
            };
            regions = regions.child(chip(kind, detail, lit));
        }

        let mut clocks = div().flex().flex_col().gap_1();
        for clock in Crawdad::CLOCKS {
            clocks = clocks.child(chip(format!("{} Hz", clock.hz), clock.name, true));
        }

        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .size_full()
            .bg(rgb(0xf4f5f7))
            .text_color(rgb(0x16181d))
            .child(div().text_2xl().child(Crawdad::NAME))
            .child(panel("regions", regions))
            .child(panel("clocks", clocks))
            .child(panel(
                format!("device interface · {} bits", bus_bits()),
                bit_ladder(),
            ))
    }
}
