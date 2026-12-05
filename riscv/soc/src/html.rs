//! The page DSL: tags, attributes and classes as vocabulary, not strings.
//!
//! A view builds a [`Node`]; [`to_html`] writes the published page and [`to_json`] hands the
//! same tree to a webview. Text and attribute values are stored *raw* here and escaped by the
//! renderer that needs escaping, so one tree can be a document, a DOM, or a line on a pipe, and
//! nothing can be escaped twice.
//!
//! # Why the vocabulary is typed
//!
//! `class("kind-mmio")` is a magic string: the compiler cannot see it, the stylesheet matches it
//! by text, and the only thing that catches a typo is a test that reads two files looking for
//! each other. [`Class`] is the same trick `machine.rs` plays on the machine — write the fact once,
//! let `const` prove it — so a class is a value the compiler checks, and [`Class::ALL`] is what
//! the stylesheet must cover.
//!
//! Each vocabulary is one table (`named!`), and the table generates the enum, the spelling and
//! `ALL` together, so no variant can exist without a name or go missing from the list. The
//! `const _: ()` blocks below then fail the *build*, not a test, if a name is not kebab-case or
//! two names collide.
//!
//! That still moves the escaping guarantee from construction to the target, which is a trade
//! worth naming: there are exactly two targets, each has one escape function, and neither can
//! hand raw markup back — the old `from_raw` door was where an unescaped string got in. A target
//! that renders *code* (Spade, Verilog) is a different type, not a walk of this one: code needs
//! identity, width and const-ness, and `Class::KindMmio` is not a `Kind`.

use std::fmt::Write as _;

/// One table, three views of it: the enum, the spelling, and the list.
macro_rules! named {
    ($kind:ident { $($variant:ident => $text:literal),* $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $kind {
            $($variant),*
        }

        impl $kind {
            /// The spelling this value has in HTML and in the model's JSON.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),*
                }
            }

            /// Every value, generated from the same table: there is no way to forget one.
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];
        }
    };
}

// The tags a page may use. A tag is not a string, so `<dv>` cannot be typed.
named!(Tag {
    Div => "div",
    Main => "main",
    Header => "header",
    Section => "section",
    Aside => "aside",
    Span => "span",
    Paragraph => "p",
    Heading => "h2",
    Table => "table",
    TableRow => "tr",
    TableHeader => "th",
    TableCell => "td",
});

// The attributes a page may set. The `data-*` ones are the contract with the webview, so they
// are named here once rather than spelled by each target.
named!(Attr {
    Id => "id",
    Title => "title",
    Style => "style",
    TabIndex => "tabindex",
    Name => "data-name",
    Tab => "data-tab",
    Label => "data-label",
});

// Every class the page may emit. `views/page` is the only writer, and `Class::ALL` is the list
// its stylesheet has to cover — the two halves of the seam, both generated from this table.
named!(Class {
    Bar => "bar",
    Brand => "brand",
    BrandName => "brand-name",
    BrandTag => "brand-tag",
    Stats => "stats",
    Stat => "stat",
    LiveFact => "live-fact",
    Hint => "hint",
    Panel => "panel",
    Split => "split",
    Side => "side",
    Map => "map",
    Block => "block",
    BlockName => "block-name",
    BlockRange => "block-range",
    Rows => "rows",
    RowItem => "row",
    Shut => "shut",
    RowHead => "row-head",
    RowName => "row-name",
    RowRange => "row-range",
    RowSize => "row-size",
    RowBody => "row-body",
    Pill => "pill",
    Doc => "doc",
    Facts => "facts",
    Fact => "fact",
    FactLabel => "fact-label",
    FactValue => "fact-value",
    Regions => "regions",
    Registers => "registers",
    Mono => "mono",
    KindRam => "kind-ram",
    KindMmio => "kind-mmio",
    Dark => "dark",
    Clocks => "clocks",
    Clock => "clock",
    ClockHead => "clock-head",
    ClockName => "clock-name",
    ClockMhz => "clock-mhz",
    Source => "source",
    Note => "note",
    Reference => "reference",
    Card => "card",
    Keys => "keys",
    Key => "key",
});

/// `a-z`, then `a-z`, `0-9` or `-`: what a class name and an attribute name may be.
const fn kebab(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_lowercase() {
        return false;
    }
    let mut i = 1;
    while i < bytes.len() {
        let c = bytes[i];
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-') {
            return false;
        }
        i += 1;
    }
    true
}

/// `str::eq` is not a const fn, and the point of the checks is that they run while compiling.
const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// The build fails, not a test, if the vocabulary contains a name the stylesheet cannot match.
const _: () = {
    let table = Class::ALL;
    let mut i = 0;
    while i < table.len() {
        assert!(kebab(table[i].as_str()), "a class name is kebab-case");
        let mut j = i + 1;
        while j < table.len() {
            assert!(
                !same(table[i].as_str(), table[j].as_str()),
                "two classes share one name, so one of them has no rule"
            );
            j += 1;
        }
        i += 1;
    }
};

const _: () = {
    let table = Attr::ALL;
    let mut i = 0;
    while i < table.len() {
        assert!(kebab(table[i].as_str()), "an attribute name is kebab-case");
        let mut j = i + 1;
        while j < table.len() {
            assert!(!same(table[i].as_str(), table[j].as_str()), "two attributes share one name");
            j += 1;
        }
        i += 1;
    }
};

const _: () = {
    let table = Tag::ALL;
    let mut i = 0;
    while i < table.len() {
        assert!(kebab(table[i].as_str()), "a tag is one kebab-case word");
        i += 1;
    }
};

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// Text as a reader sees it. `to_html` escapes it; the JSON carries it as it is.
    Text(String),
    Element(Element),
    /// A picture, as a model rather than as markup. The page renderer draws it; a target that
    /// draws its own shapes receives [`crate::plot::Figure`] and never sees an `<svg>`.
    Plot(Box<crate::plot::Figure>),
}

/// A typed tag: attributes replace, classes merge, one class per call.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    tag: Tag,
    attrs: Vec<(Attr, String)>,
    classes: Vec<Class>,
    children: Vec<Node>,
}

impl Element {
    pub fn new(tag: Tag) -> Self {
        Element {
            tag,
            attrs: Vec::new(),
            classes: Vec::new(),
            children: Vec::new(),
        }
    }

    pub fn attr(mut self, name: Attr, value: impl Into<String>) -> Self {
        let value = value.into();
        match self.attrs.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = value,
            None => self.attrs.push((name, value)),
        }
        self
    }

    pub fn class(mut self, class: Class) -> Self {
        if !self.classes.contains(&class) {
            self.classes.push(class);
        }
        self
    }

    /// A class only when the flag is set: `class_if(Class::Dark, !region.live)` reads at the
    /// call site, and the class comes first so the seam reads like `class(…)`.
    pub fn class_if(self, class: Class, yes: bool) -> Self {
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

/// A node, or the text a node holds. `child` takes anything that converts, so a view writes
/// `.child("text")` and `.child(element)` without learning a second vocabulary.
impl From<Element> for Node {
    fn from(element: Element) -> Self {
        Node::Element(element)
    }
}

impl From<crate::plot::Figure> for Node {
    fn from(figure: crate::plot::Figure) -> Self {
        Node::Plot(Box::new(figure))
    }
}

impl From<&str> for Node {
    fn from(text: &str) -> Self {
        Node::Text(text.to_string())
    }
}

impl From<String> for Node {
    fn from(text: String) -> Self {
        Node::Text(text)
    }
}

impl Element {
    pub fn into_node(self) -> Node {
        Node::Element(self)
    }
}

/// Walk the tree once. The only place a tag or an escape is spelled for HTML.
pub fn to_html(node: &Node) -> String {
    let mut out = String::new();
    write_html(node, &mut out);
    out
}

fn write_html(node: &Node, out: &mut String) {
    match node {
        Node::Text(text) => escape(text, out),
        // The picture's geometry is the plot module's, and its colour is the stylesheet's: this
        // walk hands over the model and nothing else.
        Node::Plot(figure) => out.push_str(&crate::plot::svg(figure)),
        Node::Element(el) => {
            let _ = write!(out, "<{}", el.tag.as_str());
            for (name, value) in &el.attrs {
                out.push(' ');
                out.push_str(name.as_str());
                out.push_str("=\"");
                escape(value, out);
                out.push('"');
            }
            if !el.classes.is_empty() {
                out.push_str(" class=\"");
                let names: Vec<&str> = el.classes.iter().map(|c| c.as_str()).collect();
                escape(&names.join(" "), out);
                out.push('"');
            }
            out.push('>');
            for child in &el.children {
                write_html(child, out);
            }
            let _ = write!(out, "</{}>", el.tag.as_str());
        }
    }
}

/// A JSON value, so the shape is a type and not a run of `push_str`.
///
/// The crate writes two documents — the model and the page tree — and before this they were two
/// hand-rolled writers sharing one escaper, which is exactly the kind of duplication that turns
/// into a trailing comma. There is one writer now, and it cannot emit a comma it did not mean.
pub enum Json {
    Text(String),
    Number(u64),
    Float(f64),
    Bool(bool),
    Null,
    Array(Vec<Json>),
    Object(Vec<(&'static str, Json)>),
}

impl Json {
    pub fn text(value: impl Into<String>) -> Json {
        Json::Text(value.into())
    }

    pub fn object(pairs: Vec<(&'static str, Json)>) -> Json {
        Json::Object(pairs)
    }

    /// One line, because this is a wire format: the editor parses it, and a human who wants to
    /// read it has \`jq\`. Indenting a 30 KB document for nobody tripled it once already.
    pub fn render(&self) -> String {
        let mut out = String::with_capacity(8 * 1024);
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) {
        match self {
            Json::Text(text) => json_string(text, out),
            Json::Number(value) => {
                let _ = write!(out, "{value}");
            }
            Json::Float(value) => {
                let _ = write!(out, "{value}");
            }
            Json::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Json::Null => out.push_str("null"),
            Json::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Json::Object(pairs) => {
                out.push('{');
                for (i, (name, value)) in pairs.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    json_string(name, out);
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }
}

/// The page tree as JSON: `{"text": …}` or `{"tag": …, "class": […], "attrs": {…}, "children": […]}`
/// — with the empty parts left out, so a leaf is one key and not five.
pub fn to_json(node: &Node) -> String {
    tree_to_json(node).render()
}

pub fn tree_to_json(node: &Node) -> Json {
    match node {
        Node::Text(text) => Json::Object(vec![("text", Json::text(text))]),
        // A target that draws its own shapes wants the model, not a drawing: `figure` is the
        // picture, `svg` is one renderer's opinion of it, and both travel so no target has to
        // reverse-engineer the other.
        Node::Plot(figure) => Json::Object(vec![
            ("kind", Json::text("plot")),
            ("figure", crate::plot::to_json(figure)),
            ("svg", Json::text(crate::plot::svg(figure))),
        ]),
        Node::Element(el) => {
            let mut pairs = vec![("tag", Json::text(el.tag.as_str()))];
            if !el.classes.is_empty() {
                pairs.push((
                    "class",
                    Json::Array(el.classes.iter().map(|c| Json::text(c.as_str())).collect()),
                ));
            }
            if !el.attrs.is_empty() {
                pairs.push((
                    "attrs",
                    Json::Object(
                        el.attrs
                            .iter()
                            .map(|(name, value)| (name.as_str(), Json::text(value)))
                            .collect(),
                    ),
                ));
            }
            if !el.children.is_empty() {
                pairs.push((
                    "children",
                    Json::Array(el.children.iter().map(tree_to_json).collect()),
                ));
            }
            Json::Object(pairs)
        }
    }
}

/// `0x8000_0FFF` in the shape every page prints: eight digits, upper case.
pub fn hex32(v: impl Into<u64>) -> String {
    format!("0x{:08X}", v.into())
}

/// A JSON string. The characters that make one invalid are quotes, backslashes and controls.
fn json_string(text: &str, out: &mut String) {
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
        Element::new(Tag::Div)
            .class(Class::Fact)
            .class(Class::Mono)
            .attr(Attr::Id, "x")
            .child(Element::new(Tag::Paragraph).child("1 < 2 & \"3\""))
            .child(Element::new(Tag::Paragraph).child(Node::Text("plain &text".to_string())))
            .into_node()
    }

    /// The JSON is pretty-printed for a human diff, so a test asks about tokens, not bytes.
    fn tokens(json: &str) -> String {
        json.chars().filter(|ch| !ch.is_whitespace()).collect()
    }

    #[test]
    fn the_tree_holds_text_and_escapes_at_the_target() {
        let html = to_html(&sample());
        assert!(html.contains("1 &lt; 2 &amp; &quot;3&quot;"), "{html}");
        assert!(html.contains("plain &amp;text"), "{html}");
        assert!(html.contains("class=\"fact mono\""), "{html}");
        assert!(html.contains("id=\"x\""), "{html}");
        // The tree is data: the text a reader sees, not its escaped form.
        let json = tokens(&to_json(&sample()));
        assert!(json.contains("\"text\":\"plain&text\""), "{json}");
    }

    #[test]
    fn the_json_is_the_same_tree() {
        let json = tokens(&to_json(&sample()));
        assert!(json.starts_with("{\"tag\":\"div\""), "{json}");
        assert!(json.contains("\"class\":[\"fact\",\"mono\"]"), "{json}");
        assert!(json.contains("\"attrs\":{\"id\":\"x\"}"), "{json}");
        // Empty parts are left out: a leaf is not a bag of nulls.
        assert!(!json.contains("\"children\":[]"), "{json}");
        assert!(!json.contains("null"), "{json}");
    }

    #[test]
    fn a_reader_cannot_inject_markup() {
        let hostile = Node::Text("<script>alert(1)</script>".to_string());
        // The HTML target is the one that must escape, and it is the only one that can.
        assert_eq!(to_html(&hostile), "&lt;script&gt;alert(1)&lt;/script&gt;");
        // The DOM target never needs the escape: it sets text, not markup. Only the closing
        // sequence is dangerous in a `<script>`, and only there.
        assert_eq!(
            tokens(&to_json(&hostile)),
            "{\"text\":\"<script>alert(1)<\\/script>\"}"
        );
    }

    #[test]
    fn a_payload_cannot_end_its_script_block() {
        let json = to_json(&Node::Text("</script><script>".to_string()));
        assert!(!json.contains("</script>"), "{json}");
        // `\/` is the same character to a JSON parser; the text survives intact.
        assert_eq!(tokens(&json), "{\"text\":\"<\\/script><script>\"}");
    }

    #[test]
    fn the_vocabulary_is_one_name_per_value() {
        // The const blocks above prove this at build time; this is the readable failure when
        // someone adds two variants with one spelling and the assert message is not enough.
        for (table, names) in [
            ("class", Class::ALL.iter().map(|c| c.as_str()).collect::<Vec<_>>()),
            ("attr", Attr::ALL.iter().map(|a| a.as_str()).collect::<Vec<_>>()),
        ] {
            for (i, name) in names.iter().enumerate() {
                assert!(kebab(name), "{table} {name:?} is not kebab-case");
                assert!(
                    !names[i + 1..].contains(name),
                    "{table} {name:?} is spelled twice"
                );
            }
        }
    }
}
