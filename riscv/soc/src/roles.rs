//! The colour roles, named once.
//!
//! A renderer may not invent a shade. It receives a role — `Surface`, `Accent`, `TextMuted` —
//! and maps it to whatever its substrate speaks: an `Hsla` in gpui, a custom property in CSS,
//! a `--vscode-*` variable inside an editor webview.
//!
//! The roles live here, next to [`crate::Report`], because they belong to the report's meaning
//! rather than to any one renderer. The palettes do not: this module owns the *names* and the
//! browser defaults, and each renderer owns the mapping onto its own surface.

/// One colour role. The set is closed on purpose: a widget that needs a role that is not here
/// is telling you the model is missing something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// The page itself.
    Surface,
    /// A card, panel or chip sitting on the page.
    Raised,
    /// Hairlines: card edges, chip outlines, dividers.
    Border,
    /// What is live, selected, or answered for.
    Accent,
    /// Text on the page.
    Text,
    /// Secondary text: labels, ranges, counts.
    TextMuted,
    /// A recessed surface: the console, a minimap trough.
    Well,
    /// Text inside the well.
    WellText,
}

impl Role {
    /// Every role, in the order a stylesheet wants them.
    pub const ALL: [Role; 8] = [
        Role::Surface,
        Role::Raised,
        Role::Border,
        Role::Accent,
        Role::Text,
        Role::TextMuted,
        Role::Well,
        Role::WellText,
    ];

    /// The CSS custom property name: `surface`, `text-muted`, …
    /// The category at `index`, cycling: a list of fields or spans needs a colour per row and
    /// no opinion about which. Here rather than in a view, so the page and the plot agree.
    pub const fn nth(index: usize) -> Category {
        Category::ALL[index % Category::ALL.len()]
    }

    pub const fn name(self) -> &'static str {
        match self {
            Role::Surface => "surface",
            Role::Raised => "raised",
            Role::Border => "border",
            Role::Accent => "accent",
            Role::Text => "text",
            Role::TextMuted => "text-muted",
            Role::Well => "well",
            Role::WellText => "well-text",
        }
    }

    /// The variable a VS Code webview already provides for this role, if there is one.
    ///
    /// These are the editor's own theme variables; using them is what makes a page belong in
    /// the editor instead of looking pasted in. `Raised` and `Well` have no exact equivalent,
    /// so they borrow the closest surface the editor does publish.
    pub const fn vscode(self) -> Option<&'static str> {
        match self {
            Role::Surface => Some("--vscode-editor-background"),
            Role::Raised => Some("--vscode-editorWidget-background"),
            Role::Border => Some("--vscode-panel-border"),
            Role::Accent => Some("--vscode-focusBorder"),
            Role::Text => Some("--vscode-editor-foreground"),
            Role::TextMuted => Some("--vscode-descriptionForeground"),
            Role::Well => Some("--vscode-textCodeBlock-background"),
            Role::WellText => Some("--vscode-editor-foreground"),
        }
    }

    /// The browser default, used when no host supplies one. Only the thing that has to render
    /// without a host needs these, which is why they are here and not in a widget.
    pub const fn fallback(self) -> &'static str {
        match self {
            Role::Surface => "#f4f5f7",
            Role::Raised => "#ffffff",
            Role::Border => "#d3d6dd",
            Role::Accent => "#b4531f",
            Role::Text => "#16181d",
            Role::TextMuted => "#5b616e",
            Role::Well => "#1d1f23",
            Role::WellText => "#d8dbe2",
        }
    }
}

/// A label hue: category colours, not structure.
///
/// A section heading, a nav tab and a chip use one to say *what kind of thing* this is —
/// architecture, platform, roadmap — while the roles say where it sits. Editors publish a
/// palette for exactly this (`--vscode-charts-*`), so a page that uses it looks like it
/// belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    One,
    Two,
    Three,
    Four,
    Five,
}

impl Category {
    pub const ALL: [Category; 5] = [
        Category::One,
        Category::Two,
        Category::Three,
        Category::Four,
        Category::Five,
    ];

    /// The category at `index`, cycling: a list of fields or spans needs a colour per row and
    /// no opinion about which. Here rather than in a view, so the page and the plot agree.
    pub const fn nth(index: usize) -> Category {
        Category::ALL[index % Category::ALL.len()]
    }

    pub const fn name(self) -> &'static str {
        match self {
            Category::One => "cat-1",
            Category::Two => "cat-2",
            Category::Three => "cat-3",
            Category::Four => "cat-4",
            Category::Five => "cat-5",
        }
    }

    pub const fn vscode(self) -> &'static str {
        match self {
            Category::One => "--vscode-charts-orange",
            Category::Two => "--vscode-charts-blue",
            Category::Three => "--vscode-charts-green",
            Category::Four => "--vscode-charts-purple",
            Category::Five => "--vscode-charts-yellow",
        }
    }

    pub const fn fallback(self) -> &'static str {
        match self {
            Category::One => "#b4531f",
            Category::Two => "#3f6aa8",
            Category::Three => "#2f7d57",
            Category::Four => "#7a5ea8",
            Category::Five => "#a06a1f",
        }
    }
}

/// The declaration block that binds every role and category: the host's variable when it
/// exists, the browser default otherwise.
///
/// Emitted once per document, before the stylesheet. In an editor webview the page then
/// inherits the user's theme; in a browser it is the palette this repo has always used.
pub fn variables(selector: &str) -> String {
    let mut out = String::with_capacity(512);
    out.push_str(selector);
    out.push_str(" {\n");
    for role in Role::ALL {
        match role.vscode() {
            Some(host) => out.push_str(&format!(
                "  --{}: var({host}, {});\n",
                role.name(),
                role.fallback()
            )),
            None => out.push_str(&format!("  --{}: {};\n", role.name(), role.fallback())),
        }
    }
    for cat in Category::ALL {
        out.push_str(&format!(
            "  --{}: var({}, {});\n",
            cat.name(),
            cat.vscode(),
            cat.fallback()
        ));
    }
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_role_has_a_name_a_fallback_and_a_host_var() {
        for role in Role::ALL {
            assert!(!role.name().is_empty(), "{role:?} has no name");
            assert!(
                role.fallback().starts_with('#'),
                "{role:?} has no browser default"
            );
            assert!(
                role.vscode().is_some(),
                "{role:?} cannot join the editor's theme"
            );
        }
        // Names are CSS identifiers and unique, so a stylesheet cannot see one role as another.
        let mut names: Vec<&str> = Role::ALL.iter().map(|r| r.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Role::ALL.len(), "two roles share a name");
        for name in names {
            assert!(
                name.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                "{name} is not a kebab-case custom property"
            );
        }
    }

    /// Every source of the page except this module: a hex in any of them is a second palette.
    const PAGE_SOURCES: [(&str, &str); 9] = [
        ("style.css", include_str!("views/page/style.css")),
        ("plot.css", include_str!("plot.css")),
        ("doc.css", include_str!("views/doc.css")),
        ("page/mod.rs", include_str!("views/page/mod.rs")),
        ("views/docs.rs", include_str!("views/docs.rs")),
        ("views/gates.rs", include_str!("views/gates.rs")),
        ("views/traps.rs", include_str!("views/traps.rs")),
        ("views/zoom.rs", include_str!("views/zoom.rs")),
        ("views/isa.rs", include_str!("views/isa.rs")),
    ];

    #[test]
    fn the_page_names_no_palette_literal() {
        for (name, source) in PAGE_SOURCES {
            let offenders = palette_literals(source);
            assert!(
                offenders.is_empty(),
                "palette literals in {name}:\n{}",
                offenders.join("\n")
            );
        }
    }

    fn palette_literals(source: &str) -> Vec<&str> {
        let offenders: Vec<&str> = source
            .lines()
            .filter(|line| !line.trim_start().starts_with("/*"))
            .filter(|line| {
                let mut rest = *line;
                while let Some(at) = rest.find('#') {
                    let after = &rest[at + 1..];
                    if after.chars().take(3).all(|c| c.is_ascii_hexdigit()) {
                        return true;
                    }
                    rest = &after[1..];
                }
                false
            })
            .collect();
        offenders
    }

    #[test]
    fn the_block_declares_every_role() {
        let css = variables("#pg");
        assert!(css.starts_with("#pg {"));
        for role in Role::ALL {
            assert!(
                css.contains(&format!("--{}:", role.name())),
                "{} missing",
                role.name()
            );
        }
        for cat in Category::ALL {
            assert!(
                css.contains(&format!("--{}:", cat.name())),
                "{} missing",
                cat.name()
            );
        }
        // A host variable is preferred over the fallback: that is the whole point.
        assert!(css.contains("var(--vscode-editor-background, #f4f5f7)"));
        assert!(css.contains("var(--vscode-charts-blue, #3f6aa8)"));
    }
}
