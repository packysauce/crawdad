# sim/vscode

The report, rendered in the editor.

This is a renderer, not a wrapper around the HTML page. The soc crate prints its model as JSON
(`cargo run -- --json`), `src/app.ts` draws that model in the webview, and the page's stylesheet
is layout only. Three renderers now read one value — the HTML page, the gpui workbench in
[sim/ui](../ui), and this — so none of them can invent a region, an address or a colour.

```sh
npm install     # once: typescript and the vscode types
make vscode     # compile both halves, check the renderer, render both palettes
```

Press `r` in the panel to regenerate; `1`/`2`/`3` switch tabs.

## The pieces

| file | role |
| --- | --- |
| `src/app.ts` | the renderer: builds the DOM from the model. Runs *inside* the webview, so it is a plain script with no imports. |
| `media/report.css` | layout, spacing, motion. No colour of any kind. |
| `src/webview.ts` | the document: CSP, nonce, the model as a `<script type="application/json">`, the app, the bootstrap. Pure. |
| `src/assets.ts` | reads the stylesheet and the compiled app, and puts the role block in front of them. |
| `src/extension.ts` | `crawdad.report`: run the generator, hand the model to a panel. No renderer of its own. |
| `scripts/preview.mjs` | the same document outside VS Code, light and dark. |
| `scripts/check.mjs` | the assertions a screenshot cannot make. |

## What it draws

- **Layout** — a not-to-scale map on the left (log₂ height, so 4 KiB and 64 MiB both have a
  target; every block carries its exact base address), the regions on the right as rows that
  open where the pointer is and slide their neighbours. The open row shows the doc, the device,
  the kind and any registers.
- **Roadmap** — recent slices against the empty ones waiting on `plans`.
- **Reference** — the packed device word as one segment per field, then the address space.

## Colour

The page names no colour. `riscv/soc/src/roles.rs` holds eight roles and five category hues, each
with a VS Code variable and a browser fallback, and the model carries that block. So the page
inherits whatever theme the editor has, light or dark, with no palette of its own — and
`scripts/check.mjs` fails if `app.ts` or `report.css` names a literal colour or a role the model
does not declare.

## Two traps worth keeping

- **The CSP.** `style-src 'nonce-…' 'unsafe-inline'` does not mean "either". Per the spec a nonce
  makes `'unsafe-inline'` be *ignored*, so every style the app applies from script is blocked and
  the page looks *nearly* right. Styles get `'unsafe-inline'` with no nonce; scripts get the
  nonce.
- **`</script>` in a payload.** The model and the app are text inside `<script>` blocks, so a
  `</script` in either ends the block early. Both are escaped as `<\/`, which JSON and JavaScript
  strings both accept, and the check reads the blocks back to prove they arrived whole.

## Not here yet

The debugger. The gpui workbench talks to a `Target`; a webview would need that behind a process
boundary — a sidecar speaking line-delimited JSON over stdio. That protocol gets designed before
it gets written.
