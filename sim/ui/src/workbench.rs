//! The debugging workbench: the SoC running, and everything worth watching beside it.
//!
//! Three panes, one truth. The console shows what the kernel printed; the status bar shows
//! cycles, halt and trap; the map shows the table's regions with the one being addressed lit.
//! Controls step and reset the machine — a debugger's first verbs, not a toy's.

use gpui::{div, prelude::*, px, Context, Div, Render, SharedString, Window};
use soc::{Crawdad, Kind, Layout};

use crate::model::{Snapshot, Stub, Target};
use crate::theme::Tokens;

pub struct Workbench<M: Target + 'static> {
    machine: M,
    snapshot: Snapshot,
    console: String,
    /// Whether the machine advances on its own. A debugger starts paused: the first thing you
    /// want is to look, not to miss it.
    running: bool,
    /// How many cycles one frame is allowed to run, so "run" is a rate rather than a flood.
    budget: u32,
}

impl<M: Target + 'static> Workbench<M> {
    pub fn new(machine: M) -> Self {
        Workbench {
            machine,
            snapshot: Snapshot::default(),
            console: String::new(),
            running: false,
            budget: 1,
        }
    }

    /// Run `n` cycles and fold what came back into the view's state.
    pub fn run(&mut self, n: u32) {
        for _ in 0..n {
            if self.snapshot.halted {
                break;
            }
            self.snapshot = self.machine.step();
            if let Some(byte) = self.snapshot.tx {
                self.console.push(byte as char);
            }
        }
    }

    pub fn reset(&mut self) {
        self.running = false;
        self.machine.reset();
        self.snapshot = Snapshot::default();
        self.console.clear();
    }

    pub fn budget(&self) -> u32 {
        self.budget
    }

    pub fn running(&self) -> bool {
        self.running
    }

    /// Start advancing on its own; the frame loop in `render` does the work.
    pub fn play(&mut self) {
        self.running = !self.snapshot.halted;
    }

    pub fn pause(&mut self) {
        self.running = false;
    }

    /// One cycle.
    pub fn step(&mut self) {
        self.running = false;
        self.run(1);
    }

    pub fn console(&self) -> &str {
        &self.console
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot
    }
}

impl Default for Workbench<Stub> {
    fn default() -> Self {
        Self::new(Stub::new())
    }
}

impl<M: Target + 'static> Render for Workbench<M> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Step on every frame, and ask for another while the machine can still move. A window is
        // a clock: the timer belongs to the platform, not to a loop of our own.
        if self.running && !self.snapshot.halted && self.budget > 0 {
            self.run(self.budget);
            window.request_animation_frame();
        }
        let t = Tokens::of(cx);
        let snapshot = self.snapshot;

        let controls = div()
            .flex()
            .gap_2()
            .items_center()
            .child(button(
                &t,
                "step",
                cx.listener(|this, _event, _window, cx| {
                    this.step();
                    cx.notify();
                }),
            ))
            .child(button(
                &t,
                if self.running { "pause" } else { "run" },
                cx.listener(|this, _event, _window, cx| {
                    if this.running {
                        this.pause()
                    } else {
                        this.play()
                    }
                    cx.notify();
                }),
            ))
            .child(button(
                &t,
                "reset",
                cx.listener(|this, _event, _window, cx| {
                    this.reset();
                    cx.notify();
                }),
            ));

        let status = div()
            .flex()
            .gap_2()
            .items_center()
            .child(chip(&t, "cycle", snapshot.cycles.to_string(), true))
            .child(chip(
                &t,
                "state",
                if snapshot.halted {
                    format!("halted, code {}", snapshot.exit_code)
                } else if self.running {
                    "running".to_string()
                } else {
                    "paused".to_string()
                },
                snapshot.halted,
            ))
            .child(chip(
                &t,
                "trap",
                if snapshot.trap { "yes" } else { "no" },
                snapshot.trap,
            ))
            .child(div().flex_1())
            .child(controls);

        let mut map = div().flex().flex_col().gap_1();
        for region in Crawdad::REGIONS {
            let kind = match region.kind {
                Kind::Ram => "ram",
                Kind::Mmio => "mmio",
            };
            let name = match region.device {
                Some(device) => device.to_string(),
                None => "no device yet".to_string(),
            };
            map = map.child(chip(
                &t,
                format!("{kind} · {}", region.name),
                name,
                region.device.is_some(),
            ));
        }

        let screen = div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .gap_1()
            .p_2()
            .rounded_md()
            .bg(t.well)
            .text_color(t.well_text)
            .text_sm()
            .children(
                self.console
                    .lines()
                    .map(|line| div().child(SharedString::from(line.to_owned())))
                    .collect::<Vec<_>>(),
            );

        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .size_full()
            .bg(t.surface)
            .text_color(t.text)
            .child(
                div()
                    .text_2xl()
                    .child(format!("{} · SoC workbench", Crawdad::NAME)),
            )
            .child(panel(&t, "status", status))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .flex_1()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w(px(260.0))
                            .child(panel(&t, "SoC", map)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .h_full()
                            .child(panel_filling(&t, "console", screen)),
                    ),
            )
    }
}

fn chip(
    t: &Tokens,
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    lit: bool,
) -> Div {
    let accent = if lit { t.accent } else { t.border };
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(accent)
        .child(div().text_xs().text_color(t.text_muted).child(label.into()))
        .child(div().text_xs().child(value.into()))
}

/// A panel that takes the height it is given: for a pane that should fill its column.
fn panel_filling(t: &Tokens, title: impl Into<SharedString>, body: impl IntoElement) -> Div {
    panel(
        t,
        title,
        div().flex().flex_col().flex_1().h_full().child(body),
    )
    .flex_1()
    .h_full()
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

/// A control button: a label, a border, a click.
fn button<H>(t: &Tokens, label: impl Into<SharedString>, on_click: H) -> impl IntoElement
where
    H: Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
{
    let label: SharedString = label.into();
    let id = SharedString::from(format!("btn-{label}"));
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(t.border)
        .text_xs()
        .cursor_pointer()
        .on_click(on_click)
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_runs_the_program_and_collects_the_console() {
        let mut bench = Workbench::default();
        bench.run(200);
        assert_eq!(bench.console(), "Hi\n");
        assert!(bench.snapshot().halted);
        assert_eq!(bench.snapshot().exit_code, 0);
        assert_eq!(bench.snapshot().cycles, 73);
    }

    #[test]
    fn reset_puts_it_back_to_the_start() {
        let mut bench = Workbench::default();
        bench.run(10);
        bench.reset();
        assert_eq!(bench.console(), "");
        assert_eq!(bench.snapshot().cycles, 0);
        assert!(!bench.snapshot().halted);
        bench.run(200);
        assert_eq!(bench.console(), "Hi\n");
    }

    #[test]
    fn stepping_after_the_halt_does_nothing() {
        let mut bench = Workbench::default();
        bench.run(200);
        let halted = bench.snapshot();
        bench.run(10);
        assert_eq!(bench.snapshot(), halted);
    }
}
