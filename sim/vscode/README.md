# sim/vscode

The report page, in a VS Code webview.

Not a second renderer. The SoC crate already writes one self-contained fragment — a `<style>`,
a `<div id="pg">`, one `<script>` — and this directory is the ~30 lines that turn a fragment
into a webview document: a doctype, a content-security-policy, a nonce on the inline script,
and the editor's palette. Everything visible comes from `riscv/soc`, so the page and the RTL
cannot drift.

```sh
npm install     # once: typescript and the vscode types
make vscode     # compile, check the wrapper, render both palettes
```

## The port

| file | role |
| --- | --- |
| `src/webview.ts` | the whole port: `webviewDocument(fragment, nonce)`. Pure, so Node can run it. |
| `src/extension.ts` | one command, `crawdad.report`: run the generator, show what it wrote. |
| `scripts/preview.mjs` | the same document outside VS Code, with a dark palette stubbed in. |
| `scripts/check.mjs` | assertions a browser cannot make — mostly about the CSP. |

Press `r` in the panel to regenerate.

## Colour

The page names no colour. `riscv/soc/src/roles.rs` holds eight roles and five category hues,
each with a VS Code variable and a browser fallback, and emits them as custom properties. So
the page inherits whatever theme the editor has, light or dark, with no palette of its own.
`cargo test roles` fails if a hex appears in the stylesheet, the script, or the page source.

## The CSP trap

`style-src 'nonce-…' 'unsafe-inline'` does not mean "either". Per the CSP spec a nonce makes
`'unsafe-inline'` be **ignored**, so every style the report applies from script is blocked and
the page looks *nearly* right — a screenshot will not catch it. Styles get `'unsafe-inline'`
with no nonce; scripts get the nonce. `scripts/check.mjs` asserts exactly that.

## Not here yet

The debugger. The gpui workbench in [sim/ui](../ui) talks to a `Target`, and a webview would
need that behind a process boundary — a sidecar speaking line-delimited JSON over stdio. That
protocol gets designed before it gets written.
