//! The table, in the extension's process.
//!
//! `sim/vscode` used to shell out to `cargo run` for the model — a subprocess, a PATH assumption
//! (a Dock-launched editor has no `~/.cargo/bin`), and a process launch on every refresh. This is
//! the modern answer to the same problem: a Node-API binding, so the model is a function call.
//!
//! It is small on purpose. The crate that owns the table owns the renderer, and this is a door.

use napi_derive::napi;

/// The model the editor draws: `cargo run -- --json`, without the `cargo run`.
///
/// The *machine* is not named here: `soc::built_json` is the same call the CLI makes with no
/// machine argument, so the editor cannot show a different board than `soc json` prints, and a
/// rename of the built machine is one edit in `soc`.
#[napi]
pub fn model_json(root: String) -> String {
    use soc::facts::Facts;

    soc::built_json(&Facts::collect(std::path::Path::new(&root)))
}

/// The page's stylesheet, for a target that draws the tree itself.
#[napi]
pub fn page_stylesheet() -> String {
    soc::page::STYLE.to_string()
}
