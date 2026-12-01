//! A writer for Spade source: structure, not expressions.
//!
//! Every view used to build its output with `write!`, which means every brace in the language was
//! spelled at a call site — and one of them was wrong (an arm-closing `}` emitted twice, in
//! `decode.spade`). This writer owns the two things a string does not: indentation, and brace
//! pairing. A block is opened and closed through methods that count, so the count is a property of
//! the code rather than of the diff.
//!
//! What it deliberately does *not* model is expressions. A Spade expression is the compiler's job,
//! and re-deriving one here would be a second parser to disagree with the first. So an expression
//! arrives as text and lands inside a structure that is well-formed: `arm`, `if_chain`, `line`.
//! The failure it removes is "valid string, invalid program"; the one it leaves is "unbalanced
//! paren inside an expression", which at least fails on one line instead of moving the closing
//! brace of a function.
//!
//! Multi-line expressions are re-indented by [`Spade::arm`], so a view writes them flush-left and
//! the depth comes from where they land.

use std::fmt::{Display, Write as _};

/// A Spade file being built.
pub struct Spade {
    out: String,
    depth: usize,
}

impl Spade {
    /// Start a file with the `@generated` banner, then a blank line.
    ///
    /// `about` is the sentence the file's second comment block carries — what it is, and what
    /// checks it. It is per view, not per file shape.
    pub fn new(source: &str, about: &[&str]) -> Self {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "// Generated from {source} by the `machine` crate — do not edit."
        );
        let _ = writeln!(out, "//");
        for line in about {
            if line.is_empty() {
                // A paragraph break in the banner, not `// ` with a space on the end.
                let _ = writeln!(out, "//");
            } else {
                let _ = writeln!(out, "// {line}");
            }
        }
        out.push('\n');
        Spade { out, depth: 0 }
    }

    pub fn blank(&mut self) {
        self.out.push('\n');
    }

    fn indent(&mut self) {
        for _ in 0..self.depth {
            self.out.push_str("    ");
        }
    }

    /// One line at the current depth. Empty input writes a bare newline, so a view never emits
    /// trailing spaces by accident.
    pub fn line(&mut self, text: impl Display) {
        let text = text.to_string();
        let text = text.as_str();
        if text.is_empty() {
            self.out.push('\n');
            return;
        }
        self.indent();
        self.out.push_str(text);
        self.out.push('\n');
    }

    /// `header {` and one level deeper.
    pub fn open(&mut self, header: impl Display) {
        self.line(format!("{header} {{"));
        self.depth += 1;
    }

    /// One level up, then `}suffix`. The mirror of [`Spade::open`]; `suffix` is for the places
    /// where a closing brace is followed by `else`, a `;`, or nothing.
    pub fn close(&mut self, suffix: &str) {
        debug_assert!(self.depth > 0, "closing a block that was never opened");
        self.depth -= 1;
        self.line(format_args!("}}{suffix}"));
    }

    /// `lhs => expression,` — the one place a multi-line expression can land inside a match.
    ///
    /// The first line stays on the arm's own line; the rest are indented one level deeper than
    /// the arm, which is where a Spade block body belongs.
    pub fn arm(&mut self, lhs: impl Display, body: &str) {
        let mut lines: Vec<&str> = body.lines().collect();
        let first = if lines.is_empty() { "" } else { lines.remove(0) };
        self.line(format!("{lhs} => {first}"));
        let mut deeper = std::mem::take(&mut lines);
        if let Some(last) = deeper.last().copied() {
            // A block that ends the arm closes at the arm's own depth, not one further in.
            if last.trim() == "}" {
                deeper.pop();
                self.depth += 1;
                for line in &deeper {
                    self.line(line.trim_start());
                }
                self.depth -= 1;
                self.line("}");
            } else {
                self.depth += 1;
                for line in &deeper {
                    self.line(line.trim_start());
                }
                self.depth -= 1;
            }
        }
        // The comma belongs to the arm, not to the expression, so it is appended to whatever the
        // arm ended on — a one-line body or a closing brace.
        self.out.truncate(self.out.trim_end_matches('\n').len());
        self.out.push_str(",\n");
    }

    /// `} else if cond {`, staying inside the same chain: the block above closes and the next
    /// one opens, so an `if`/`else if` ladder never has a brace of its own to lose.
    ///
    /// Used *instead of* a [`Spade::close`], never after one — the caller is still inside the
    /// previous body when it calls this. `decode.spade`'s ladder is the consumer that will prove
    /// it, which is why it is converted separately.
    #[allow(dead_code)]
    pub fn alt(&mut self, header: impl Display) {
        debug_assert!(self.depth > 0, "else without an if");
        self.depth -= 1;
        self.line(format!("}} {header} {{"));
        self.depth += 1;
    }

    /// The finished file. Panics if a block was left open: a generator that forgot a `close` is a
    /// bug at the call site, and it should say so here rather than produce a file that fails to
    /// parse three steps later.
    pub fn finish(self) -> String {
        assert_eq!(self.depth, 0, "a block was left open");
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_count_themselves() {
        let mut s = Spade::new("a.rs", &["one thing."]);
        s.open("pub enum E");
        s.line("A, // a");
        s.close("");
        s.blank();
        s.open("pub fn f(x: uint<2>) -> uint<2>");
        s.line("x");
        s.close("");
        assert_eq!(
            s.finish(),
            "// Generated from a.rs by the `machine` crate — do not edit.\n\
             //\n\
             // one thing.\n\
             \n\
             pub enum E {\n    A, // a\n}\n\
             \n\
             pub fn f(x: uint<2>) -> uint<2> {\n    x\n}\n"
        );
    }

    /// A multi-line body lands under its arrow, and the arm's comma belongs to the arm — not to
    /// the expression, which is why it survives a body that ends in a brace.
    #[test]
    fn a_multi_line_arm_is_indented_under_its_arrow() {
        let mut s = Spade::new("a.rs", &["about."]);
        s.open("fn f()");
        s.open("match op");
        s.arm("Op::A", "a + b");
        s.arm("Op::B", "{\nlet y = 1;\ny\n}");
        s.close("");
        s.close("");
        assert_eq!(
            s.finish(),
            "// Generated from a.rs by the `machine` crate — do not edit.\n\
             //\n\
             // about.\n\
             \n\
             fn f() {\n    match op {\n        Op::A => a + b,\n        Op::B => {\n            let y = 1;\n            y\n        },\n    }\n}\n"
        );
    }

    /// A blank line in the banner is `//`, not `// ` — the writer's job is not to leave trailing
    /// spaces in a generated file, and `--check` compares bytes.
    #[test]
    fn a_blank_banner_line_has_no_trailing_space() {
        let s = Spade::new("a.rs", &["one.", "", "two."]);
        assert!(
            s.finish().contains("// one.\n//\n// two.\n"),
            "banner lost its paragraph break"
        );
    }

    #[test]
    #[should_panic(expected = "a block was left open")]
    fn an_unclosed_block_is_a_panic_not_a_file() {
        let mut s = Spade::new("a.rs", &["about."]);
        s.open("pub fn f()");
        let _ = s.finish();
    }
}
