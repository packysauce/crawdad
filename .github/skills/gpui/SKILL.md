---
name: gpui
description: Building and debugging native windows with gpui-pre and gpui-component in this repo — the feature that makes text render, theming through one token set, layout traps, hover/click wiring, and the headless screenshot recipe.
---

# gpui-pre and gpui-component

Pre-1.0, so the crate source in `~/.cargo/registry/src/*/gpui-pre-0.3.14/` is the reference —
the docs on the web are thinner and often describe `gpui` Community Edition, which is a
different crate. Check the source before trusting a blog post.

## Setup that actually works

- **Pin the exact versions.** `gpui-component 0.11` requires `gpui-pre =0.3.14` exactly, and two
  `gpui` crates cannot share a binary. Use a standalone workspace (`[workspace]` in the leaf
  Cargo.toml) so the heavy, pre-1.0 dependency stays out of `make verify`:

  ```toml
  [package] name = "crawdad-ui" ...
  [workspace]                       # its own workspace root
  [dependencies]
  gpui = { package = "gpui-pre", version = "=0.3.14" }
  gpui-component = { version = "0.11.0" }
  gpui_platform = { package = "gpui-pre-platform", version = "=0.3.14",
                    features = ["font-kit", "runtime_shaders"] }
  ```

- **`font-kit` is not optional.** Without `gpui-pre-platform/font-kit`, the macOS platform
  installs `gpui::NoopTextSystem`: every box and border draws, no glyph ever does, and nothing
  errors. Symptom to recognise: a page full of correctly sized empty rectangles, and
  `cx.text_system().all_font_names()` returning `0`.

- **`current_platform(true)` means *headless*.** `gpui_platform::current_platform(headless)`;
  pass `false` for a real window and `true` only with the headless renderer.

## Theme: one place for colour

- Call `gpui_component::init(cx)` as the first line inside `Application::run`. Skip it and every
  render panics with `no state of type gpui_component::theme::Theme`.
- In a headless context there is no `run`, so do it through `update`:
  `cx.update(gpui_component::init)` after `HeadlessAppContext::with_platform(...)`.
- Read colours through `ActiveTheme`: `cx.theme().colors`, or `cx.theme().primary` because
  `Theme` derefs to `ThemeColor` (`background`, `foreground`, `muted_foreground`, `border`,
  `primary`, `group_box`, …).
- Project rule: widgets take semantic tokens, never a literal. In this repo that is
  `crawdad_ui::theme::Tokens`; `tests/theme.rs` fails the build if any file but `theme.rs` names
  a colour (`rgb(` / `hsla(`). A rule this easy to break quietly needs a gate.
- Wrap the top-level view in `gpui_component::Root::new(view, window, cx)` if the app will ever
  show a dialog, sheet or toast — and so `size_full` actually fills the window.

## Layout traps

- A root `div()` inherits the platform's default text colour, which on macOS is light. Set
  `.bg(...)` and `.text_color(...)` on the app root or labels render white on white — the tab
  strip looked empty for exactly this reason.
- `Styled` gives `overflow_x_hidden` / `overflow_y_hidden`; **scrolling** is `Div::overflow_y_scroll()`
  (on `Div`, from `prelude`), and the element needs an `.id(...)`.
- Fixed panel widths beat `flex_1` when a child has long unbreakable text: a `flex_1` column
  will happily push past the window edge. `.truncate()` on the text child is the companion fix.
- Positioned minimaps/overlays: `.relative()` on the container, `.absolute().top().left().w().h()`
  on the children — `absolute`/`relative` come from the style macro, `top`/`left` take `px()`.

## Interaction

- `cx.listener(|this, event, window, cx| { …; cx.notify() })` produces the `Fn(&E, &mut Window,
  &mut App)` that `.on_click` and `.on_hover` want. Mutate only inside the listener, and notify,
  or the frame will not repaint.
- `.on_hover` receives `&bool` and **can only be attached once per element** — a second call
  trips a `debug_assert`. One listener that branches on the bool.
- Elements with listeners need an id: `.id(SharedString::from(format!("row-{i}")))`.
- A view that owns state implements `Render`; the trait requires `Self: 'static`, so a generic
  view needs `struct V<T: Trait + 'static>`.
- Driving animation from the view: step state in `render` and call `window.request_animation_frame()`
  while there is more to do. The platform's timer is the clock; no loop of your own.

## Headless screenshots (how to prove a view draws)

```rust
let mut cx = gpui::HeadlessAppContext::with_platform(
    gpui_platform::current_platform(true).text_system(),
    std::sync::Arc::new(()),
    gpui_platform::current_headless_renderer,
);
cx.update(gpui_component::init);                       // or every render panics
let handle = cx.open_window(size(px(900.), px(700.)), |_w, cx| cx.new(|_| view))?;
cx.run_until_parked();
cx.update_window(handle.into(), |_, window, cx| { let _ = window.draw(cx); })?;
let image = cx.capture_screenshot(handle.into())?;     // 2x the logical size
```

- Assert two things: shapes painted (non-background pixels) **and** glyphs painted (dark or
  high-contrast pixels). Shapes-only passes silently when fonts are missing — that is the bug
  this recipe exists to catch.
- `harness = false` in `[[test]]`: the macOS platform must be created on the main thread, and
  libtest runs `#[test]` on a worker.
- An element that never drew has no bounds; sampling pixels is the only proof the paint pass ran.

## Cheap widgets without a component library

`div()` + `border_1()` + `rounded_md()` + `text_xs()` covers chips, rows and panels. Reach for
`gpui-component` (`Button`, `Input`, `Tag`, `Table`, `Dock`) when behaviour is needed, not for
static chrome.
