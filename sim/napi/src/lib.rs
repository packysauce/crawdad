//! The table, in the extension's process.
//!
//! `sim/vscode` used to shell out to `cargo run` for the model — a subprocess, a PATH assumption
//! (a Dock-launched editor has no `~/.cargo/bin`), and a process launch on every refresh. This is
//! the modern answer to the same problem: a Node-API binding, so the model is a function call.
//!
//! It is small on purpose. The crate that owns the table owns the renderer, and this is a door.

use napi_derive::napi;

/// The model the editor draws: `cargo run -- --json`, without the `cargo run`.
#[napi]
pub fn model_json(root: String) -> String {
    use soc::{facts::Facts, Crawdad};

    let facts = Facts::collect(std::path::Path::new(&root));
    soc::json::render::<Crawdad>(&facts)
}

/// The page's stylesheet, for a target that draws the tree itself.
#[napi]
pub fn page_stylesheet() -> String {
    soc::page::STYLE.to_string()
}
