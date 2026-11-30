//! The engine's front door: one command per line, one JSON line back.
//!
//! ```text
//! echo "run 1000" | cargo run --quiet --manifest-path sim/dap/Cargo.toml
//! ```

use std::io::{self, BufRead, Write};

fn main() -> std::io::Result<()> {
    let stdin = io::stdin();
    let mut out = io::stdout();
    let mut machine = crawdad_dap::Machine::new();

    // The first line says what to do; every line after it is a command. Reading until EOF keeps
    // it usable both by an adapter holding the pipe open and by `echo ... |`.
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = crawdad_dap::command(&mut machine, &line);
        out.write_all(answer.as_bytes())?;
        out.flush()?;
    }
    Ok(())
}
