//! One theme, one place for colour.
//!
//! Every widget takes [`Tokens`]; nothing else in this crate names a colour. The tokens come
//! from `gpui-component`'s active theme, so switching that theme restyles the whole window, and
//! a new widget cannot invent a shade that does not exist.
//!
//! Semantic names, not palette names: `surface` is the page, `raised` is a card on it, `accent`
//! marks what is live. If a widget needs a colour that is not here, the token is missing — add
//! it to [`Tokens`] rather than reaching for `rgb()`.

use gpui::{App, Hsla};
use gpui_component::ActiveTheme;

#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    /// The page itself.
    pub surface: Hsla,
    /// A card or panel sitting on the page.
    pub raised: Hsla,
    /// Hairline around a card, and around a chip that is not live.
    pub border: Hsla,
    /// What is live, selected, or answered.
    pub accent: Hsla,
    /// Text on the page.
    pub text: Hsla,
    /// Secondary text: labels, ranges, counts.
    pub text_muted: Hsla,
    /// The console's own surface, which is deliberately not the page.
    pub well: Hsla,
    /// Text inside the well.
    pub well_text: Hsla,
}

impl Tokens {
    /// Read the active theme. Call once per frame; it is eight field copies.
    pub fn of(cx: &App) -> Tokens {
        let colors = cx.theme().colors;
        Tokens {
            surface: colors.background,
            raised: colors.group_box,
            border: colors.border,
            accent: colors.primary,
            text: colors.foreground,
            text_muted: colors.muted_foreground,
            // The theme has no terminal token; a card is the closest quiet surface.
            well: colors.group_box,
            well_text: colors.foreground,
        }
    }
}
