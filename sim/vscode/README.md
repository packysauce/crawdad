# sim/vscode

The machine, in the editor: a container where the memory map, the clocks and the roadmap are
**native trees**, and the two things that need a canvas — the machine window and the signal trace
— are webviews. The report lives in a tab, where a wide page belongs. Every view is redrawn from
the one `Report` the adapter publishes on each stop, so the trace, the registers and the map are
never looking at different steps.

```sh
npm install     # once: typescript, the vscode types, the debug adapter library
make vscode     # compile, check the manifest, drive the debugger, render the pages
```

Then `F5` in this folder (or `code --extensionDevelopmentPath=sim/vscode .`). In the editor:
`F5` with the "Crawdad: run the ROM" configuration to debug, `Crawdad: Show SoC Report` for the
page in a tab, and the container's refresh icon to regenerate the model.

## What is where

| piece | file |
| --- | --- |
| the container, the views, the commands, the debugger | [src/extension.ts](src/extension.ts) |
| the model, once per refresh | [src/model.ts](src/model.ts) |
| the live value and every window's payload | [src/workbench.ts](src/workbench.ts) |
| memory map tree (regions → registers, pc marked) | [src/layout-tree.ts](src/layout-tree.ts) |
| clocks and interrupts tree | [src/clocks-tree.ts](src/clocks-tree.ts) |
| roadmap tree (recent / upcoming) | [src/plan-tree.ts](src/plan-tree.ts) |
| the report, as a tab | [src/report.ts](src/report.ts) |
| the IR renderer every page shares | [src/ir-app.ts](src/ir-app.ts) |
| the IR as the host sees it (types, walks) | [src/ir.ts](src/ir.ts) |
| the machine window | [src/machine.ts](src/machine.ts) + [src/machine-app.ts](src/machine-app.ts) |
| the signal trace window | [src/trace.ts](src/trace.ts) + [src/trace-app.ts](src/trace-app.ts) |
| the report's navigation and live step | [src/app.ts](src/app.ts) |
| DAP ↔ the engine | [src/debug.ts](src/debug.ts) |
| the child process and its line protocol | [src/engine.ts](src/engine.ts) |
| the webview document (CSP, nonce, payload) | [src/webview.ts](src/webview.ts) |
| stylesheets — layout only, no colour | [media/](media) |
| the manifest ↔ registration harness | [scripts/check.mjs](scripts/check.mjs) |
| activation without the editor | [scripts/activate.mjs](scripts/activate.mjs) + [scripts/vscode-stub.cjs](scripts/vscode-stub.cjs) |
| a real DAP conversation | [scripts/dap-check.mjs](scripts/dap-check.mjs) |
| previews, outside the editor | [scripts/preview.mjs](scripts/preview.mjs), [scripts/machine.mjs](scripts/machine.mjs), [scripts/trace.mjs](scripts/trace.mjs) |

## One tree, for the document targets

The page is not written twice. `riscv/soc/src/html.rs` is a **visual IR** — `Node = Text | Element`,
with text and attribute values stored raw and escaped by whichever target needs escaping — and
`riscv/soc/src/views/page` builds the report once: a header and three sections, each carrying the
tab it belongs to. `to_html` writes `docs/11-progress.html`; `to_json` puts the same tree in the
model. The tree is the page in both places.

The stylesheet travels with it. `views/page/style.css` is inlined into the published document and
shipped in the model's `css` field, so the tab in the editor and the page on disk cannot drift
apart — and no renderer reads a second stylesheet.

What each target adds is only what a document cannot carry:

| target | what it adds |
| --- | --- |
| the published page | nothing: every section, every row, stacked |
| the webview | `src/app.ts` — tabs derived from `data-tab`, hover-and-pin on `data-name`, the live pc |

That is the whole club, and saying so is the point. The other two renderers **do not walk this
tree**, and should not: the gpui window reads `soc::Report` and draws its own elements, and the
Spade views render tables straight to text. What every renderer actually shares is `spec.rs` /
`Facts` and the `View` registry — a document tree is a shape only a document or a DOM can use.
"A `Node` for Spade" would have to become a code IR (identity, width, const-ness) and would let a
rendered number disagree with the table it came from.

`src/ir-app.ts` is the only place a webview creates an element; the apps above it never spell a
tag. The class-to-stylesheet join is checked on both halves: `views/page` tests that every
`class("…")` literal has a rule and that a class is one token (the kernel `debug_assert`s it
too), and `scripts/check.mjs` checks the rendered tree, which is the only place a `format!`-built
class like `kind-mmio` is visible.

Colour works the same way it always did: `riscv/soc/src/roles.rs` emits a block of custom
properties that prefers the editor's variables and falls back to the repo's palette, and the model
carries that block. No renderer names a colour.

## The debugger

`soc` has a ROM and no loader, so a frame is an instruction and a breakpoint is an address. The
engine is [sim/dap](../dap): the ROM under the ISA simulator from `riscv/isa`, with the console,
exit, timer and mailbox at the addresses the table declares, behind a line protocol (`step 3`,
`run 1000 0x10`, `trace`). [src/debug.ts](src/debug.ts) translates DAP to that.

What works: stop on entry, single step (the debug toolbar), continue, pause, restart,
instruction breakpoints (`setInstructionBreakpoints`), the variables pane (Core: pc, instruction,
cycles, retired, halted, trap, console; Registers: x0..x31 with their ABI names; Devices: the
registers the table declares, read from the bus on every stop), `evaluate` for `xN`, `pc` and
`mem[0x…]`, `readMemory` for the editor's hex viewer, and `disassemble` for its disassembly view.

What is not there: source mapping (there is no source in the ROM), memory writes from the
debugger, and a cycle-accurate view — the engine steps instructions, not clocks.

## The machine window

The editor's panes are one column deep: the variables tree is a list and the disassembly view is
a list. The machine window is the one place where they sit side by side — the register file with
the changed values lit, the code at the pc, the device registers, and the console. It is the same
document machinery as the report: a payload, a stylesheet that names no colour, an app that only
lays out.

## The signal trace

A waveform needs a scope; this window needs the shape of the last 256 instructions. One tick per
instruction: the height is where the pc was, the colour is what it did (green wrote, orange
jumped), and the last tick is outlined. Then the console and the last few instructions. The
debugger pushes state in on every stop, so the window and the variables pane are looking at the
same step.

## The report follows the pc

The report page and the tab both take the live value. The first paint folds it into the model the
same way `--json` prints it; after that the host posts `{ type: "live", live }` and the app touches
classes only — the region the pc is in is outlined on the map and on its row, and the badge in the
bar says `pc · instruction`. Replacing the document would reset the tab and the open region.

## The traps this directory has paid for

- **`pathFormat` is required.** `@vscode/debugadapter` rejects an `initialize` without
  `pathFormat: "path"` — with `success: false` and no explanation in the UI. VS Code always sends
  it; a harness that guesses does not.
- **DAP is framed in bytes, not characters.** A `Content-Length` counts bytes, and register
  aliases carry a `·`. Reading the stream as a string and slicing by the header's number silently
  eats the next frame — which looks exactly like an adapter that ignores requests.
- **A contributed view that is not registered is an empty box.** `contributes.views` and
  `registerWebviewViewProvider`/`registerTreeDataProvider` are two halves of one fact;
  `scripts/check.mjs` compares the text, and `scripts/activate.mjs` compares what `activate`
  actually registered against the manifest.
- **`<viewId>.focus` is registered by the editor.** Registering a command with that name to "show"
  the view calls itself.
- **A nonce in `style-src` disables `'unsafe-inline'`.** Styles get `'unsafe-inline'` and no
  nonce; scripts get the nonce. Anything else and every style applied from script is blocked while
  the page still looks nearly right.
- **`</script>` in a payload ends the block.** Both inline blocks escape `</` as `<\/`, which JSON
  and JavaScript strings both accept.
- **Two webview apps in one `tsc` project share a scope.** `app.ts`, `machine-app.ts` and
  `trace-app.ts` each get their own tsconfig; wrapping them in IIFEs breaks `declare global` and
  `Window` merging. `scripts/check.mjs` compares the three projects with the three excluded apps.
- **A live page is updated, not replaced.** Assigning `webview.html` on every stop resets the
  tab and the open region, so the first paint carries the live value and later stops are a
  message.
- **The stylesheet is data now.** It arrives with the model, so a preview rendered before a CSS
  change shows the old rules; `scripts/preview.mjs` regenerates the model first for that reason.
- **The document shows everything, the app opts in.** Tabs and collapsed rows are `body.app`
  scoped: the published page has no pointer, so hiding a row's details there would just lose
  them.
- **The preview needs the editor's variables *before* the app runs.** The app replaces
  `<body>`'s children, so a palette stub parked in the body is swept away on load; put it in the
  head.
- **A dev host inherits the folder's attach target.** `--extensionDevelopmentPath` on a folder
  that was opened in a dev container gives you an extension host in the container; open a plain
  folder (or a symlink to one) to test locally.
