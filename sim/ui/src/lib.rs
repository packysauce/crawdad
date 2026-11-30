//! crawdad's window.
//!
//! Two surfaces over one machine: a debugger that steps the SoC ([`workbench`]) and the report
//! the published page also draws ([`report`]), behind a tab strip ([`app`]).
//!
//! Three rules hold the kit together:
//!
//! - **one theme.** Every widget takes [`theme::Tokens`] and names no colour of its own, so the
//!   window restyles from one place and a new widget cannot invent a shade.
//! - **one model.** The report's content is `soc::Report`, read from the layout and the
//!   repository; the HTML page and this window are peers over it rather than two opinions.
//! - **one machine.** The debugger talks to [`model::Target`], which the replay stub and the
//!   Verilator model both implement, so the interface is proven before the hardware is attached.

#![deny(clippy::wildcard_enum_match_arm)]

pub mod app;
pub mod model;
pub mod report;
pub mod theme;
pub mod workbench;
