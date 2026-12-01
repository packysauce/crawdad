//! The visual IR: one tree, every target.
//!
//! A view builds a [`Node`]; [`to_html`] writes the published page and [`to_json`] hands the
//! same tree to a webview (and, in time, to the gpui window). Text and attribute values are
//! stored *raw* here and escaped by the renderer that needs escaping — so one tree can be a
//! document, a DOM, or a line on a pipe, and a round trip through a browser cannot double-escape
//! what already escaped.
//!
//! Adding a target is a walk, not a rewrite: the shape is `Text | Element`, and only `Element`
//! has structure.

use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// Text as a reader sees it. `to_html` escapes it; the JSON carries it as it is.
    Text(String),
    Element(Element),
}

/// A typed tag: attributes replace, classes merge, void tags never close.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    tag: &'static str,
    attrs: Vec<(&'static str, String)>,
    classes: Vec<String>,
    children: Vec<Node>,
}

impl Element {
    pub fn new(tag: &'static str) -> Self {
        Element {
            tag,
            attrs: Vec::new(),
            classes: Vec::new(),
            children: Vec::new(),
        }
    }

    pub fn attr(mut self, name: &'static str, value: impl Into<String>) -> Self {
        let value = value.into();
        match self.attrs.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = value,
            None => self.attrs.push((name, value)),
        }
        self
    }

    pub fn class(mut self, class: impl Into<String>) -> Self {
        let class = class.into();
        if !self.classes.contains(&class) {
            self.classes.push(class);
        }
        self
    }

    /// A class only when the flag is set: `class_if(region.live, "dark")` reads at the call site.
    pub fn class_if(self, yes: bool, class: impl Into<String>) -> Self {
        if yes {
            self.class(class)
        } else {
            self
        }
    }

    pub fn child(mut self, child: impl Into<Node>) -> Self {
        self.children.push(child.into());
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = Node>) -> Self {
        self.children.extend(children);
        self
    }

}

/// A view type: anything that knows how to become a node. Widgets compose beside built-ins.
pub trait Widget {
    fn into_node(self) -> Node;
}

impl<T: Widget> From<T> for Node {
    fn from(widget: T) -> Self {
        widget.into_node()
    }
}

impl Widget for Element {
    fn into_node(self) -> Node {
        Node::Element(self)
    }
}

impl Widget for &str {
    fn into_node(self) -> Node {
        Node::Text(self.to_string())
    }
}

impl Widget for String {
    fn into_node(self) -> Node {
        Node::Text(self)
    }
}

const VOID_TAGS: &[&str] = &["br", "hr", "img", "input", "circle", "line", "rect", "path"];

/// Walk the tree once. The only place a tag or an escape is spelled for HTML.
pub fn to_html(node: Node) -> String {
    let mut out = String::new();
    write_html(&node, &mut out);
    out
}

fn write_html(node: &Node, out: &mut String) {
    match node {
        Node::Text(text) => escape(text, out),
        Node::Element(el) => {
            let _ = write!(out, "<{}", el.tag);
            for (name, value) in &el.attrs {
                out.push(' ');
                out.push_str(name);
                out.push_str("=\"");
                escape(value, out);
                out.push('"');
            }
            if !el.classes.is_empty() {
                out.push_str(" class=\"");
                escape(&el.classes.join(" "), out);
                out.push('"');
            }
            if el.children.is_empty() && VOID_TAGS.contains(&el.tag) {
                out.push_str("/>");
                return;
            }
            out.push('>');
            for child in &el.children {
                write_html(child, out);
            }
            let _ = write!(out, "</{}>", el.tag);
        }
    }
}

/// The same tree as a JSON value, for a renderer in another process.
///
/// `{"text": …}` or `{"tag": …, "class": [...], "attrs": {...}, "children": [...]}` — with the
/// empty parts left out, so a leaf is one key and not five.
pub fn to_json(node: &Node) -> String {
    let mut out = String::new();
    write_json(node, &mut out);
    out
}

fn write_json(node: &Node, out: &mut String) {
    match node {
        Node::Text(text) => {
            out.push_str("{\"text\":");
            out.push_str(&json_string(text));
            out.push('}');
        }
        Node::Element(el) => {
            out.push_str("{\"tag\":");
            out.push_str(&json_string(el.tag));
            if !el.classes.is_empty() {
                out.push_str(",\"class\":[");
                for (i, class) in el.classes.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&json_string(class));
                }
                out.push(']');
            }
            if !el.attrs.is_empty() {
                out.push_str(",\"attrs\":{");
                for (i, (name, value)) in el.attrs.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&json_string(name));
                    out.push(':');
                    out.push_str(&json_string(value));
                }
                out.push('}');
            }
            if !el.children.is_empty() {
                out.push_str(",\"children\":[");
                for (i, child) in el.children.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_json(child, out);
                }
                out.push(']');
            }
            out.push('}');
        }
    }
}

/// A JSON string. The characters that make one invalid are quotes, backslashes and controls.
pub fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    let mut after_lt = false;
    for ch in text.chars() {
        let escaped_slash = after_lt && ch == '/';
        after_lt = ch == '<';
        match ch {
            // A payload must not be able to close the `<script>` that carries it. `\/` is the
            // same string to a JSON parser and a different one to an HTML tokenizer.
            '/' if escaped_slash => out.push_str("\\/"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// HTML escaping happens here and nowhere else.
fn escape(text: &str, out: &mut String) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Node {
        Element::new("div")
            .class("a")
            .class("b")
            .attr("id", "x")
            .child(Element::new("p").child("1 < 2 & \"3\""))
            .child(Element::new("p").child(Node::Text("plain &text".to_string())))
            .into_node()
    }

    #[test]
    fn the_tree_holds_text_and_escapes_at_the_target() {
        let html = to_html(sample());
        assert!(html.contains("1 &lt; 2 &amp; &quot;3&quot;"), "{html}");
        assert!(html.contains("plain &amp;text"), "{html}");
        assert!(html.contains("class=\"a b\""), "{html}");
        assert!(html.contains("id=\"x\""), "{html}");
        // The tree is data: the text a reader sees, not its escaped form.
        let json = to_json(&sample());
        assert!(json.contains("\"text\":\"plain &text\""), "{json}");
    }

    #[test]
    fn the_json_is_the_same_tree() {
        let json = to_json(&sample());
        assert!(json.starts_with("{\"tag\":\"div\""), "{json}");
        assert!(json.contains("\"class\":[\"a\",\"b\"]"), "{json}");
        assert!(json.contains("\"attrs\":{\"id\":\"x\"}"), "{json}");
        // Text travels as the reader sees it, so a DOM gets the same characters as the page.
        assert!(json.contains("\"text\":\"1 < 2 & \\\"3\\\"\""), "{json}");
        // Empty parts are left out: a leaf is not a bag of nulls.
        assert!(!json.contains("\"children\":[]"), "{json}");
        assert!(!json.contains("null"), "{json}");
    }

    #[test]
    fn a_payload_cannot_end_its_script_block() {
        let json = to_json(&Node::Text("</script><script>".to_string()));
        assert!(!json.contains("</script>"), "{json}");
        // `\/` is the same character to a JSON parser; the text survives intact.
        assert_eq!(json, "{\"text\":\"<\\/script><script>\"}");
    }
}
