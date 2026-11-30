//! Markup kernel: text is escaped when built, elements are typed, and nothing renders until
//! [`render`]. Every page in `views/` builds a tree; none of them interpolate strings.
//!
//! The shape is borrowed from pharse's `pharse-ui` layer, cut down to what a static report
//! needs: no behaviours, no hydration, one target.

use std::fmt::Write as _;

/// Text that is safe to embed. Escaped once, here, and never again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SafeHtml(String);

impl SafeHtml {
    pub fn from_text(text: impl AsRef<str>) -> Self {
        let mut buf = String::with_capacity(text.as_ref().len());
        for ch in text.as_ref().chars() {
            match ch {
                '&' => buf.push_str("&amp;"),
                '<' => buf.push_str("&lt;"),
                '>' => buf.push_str("&gt;"),
                '"' => buf.push_str("&quot;"),
                '\'' => buf.push_str("&#39;"),
                c => buf.push(c),
            }
        }
        Self(buf)
    }

    /// Markup this crate rendered itself: an SVG fragment from `views/`, never app data.
    pub fn from_raw(html: impl Into<String>) -> Self {
        Self(html.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for SafeHtml {
    fn from(text: &str) -> Self {
        SafeHtml::from_text(text)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Text(SafeHtml),
    Element(Element),
}

impl Widget for SafeHtml {
    fn into_node(self) -> Node {
        Node::Text(self)
    }
}

/// A typed tag: attributes replace, classes merge, void tags never close.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    tag: &'static str,
    attrs: Vec<(&'static str, SafeHtml)>,
    classes: Vec<&'static str>,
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

    pub fn attr(mut self, name: &'static str, value: impl Into<SafeHtml>) -> Self {
        let value = value.into();
        match self.attrs.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = value,
            None => self.attrs.push((name, value)),
        }
        self
    }

    pub fn class(mut self, class: &'static str) -> Self {
        if !self.classes.contains(&class) {
            self.classes.push(class);
        }
        self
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

/// A run of nodes with no wrapper — what a section returns.
pub struct Fragment(pub Vec<Node>);

impl Widget for Fragment {
    fn into_node(self) -> Node {
        Node::Element(Element::new("div").children(self.0))
    }
}

impl Widget for Element {
    fn into_node(self) -> Node {
        Node::Element(self)
    }
}

impl Widget for &str {
    fn into_node(self) -> Node {
        Node::Text(SafeHtml::from_text(self))
    }
}

impl Widget for String {
    fn into_node(self) -> Node {
        Node::Text(SafeHtml::from_text(self))
    }
}

const VOID_TAGS: &[&str] = &["br", "hr", "img", "input", "circle", "line", "rect", "path"];

/// Walk the tree once. The only place a tag is spelled.
pub fn render(node: &Node, out: &mut String) {
    match node {
        Node::Text(html) => out.push_str(html.as_str()),
        Node::Element(el) => {
            let _ = write!(out, "<{}", el.tag);
            for (name, value) in &el.attrs {
                let _ = write!(out, " {}=\"{}\"", name, value.as_str());
            }
            if !el.classes.is_empty() {
                let _ = write!(out, " class=\"{}\"", el.classes.join(" "));
            }
            if el.children.is_empty() && VOID_TAGS.contains(&el.tag) {
                out.push_str("/>");
                return;
            }
            out.push('>');
            for child in &el.children {
                render(child, out);
            }
            let _ = write!(out, "</{}>", el.tag);
        }
    }
}

pub fn to_html(node: Node) -> String {
    let mut out = String::new();
    render(&node, &mut out);
    out
}
