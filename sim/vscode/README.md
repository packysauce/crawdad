# sim/vscode

The machine, in the editor: a container with the layout, the signal trace, the memory map and the
roadmap; a debugger that runs the ROM one instruction at a time; and a page renderer that draws
the model the soc crate publishes.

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
| memory map tree (regions → registers) | [src/layout-tree.ts](src/layout-tree.ts) |
| roadmap tree (recent / upcoming) | [src/plan-tree.ts](src/plan-tree.ts) |
| the report, as a view and as a tab | [src/report.ts](src/report.ts) |
| the signal trace window | [src/trace.ts](src/trace.ts) + [src/trace-app.ts](src/trace-app.ts) |
| the report renderer | [src/app.ts](src/app.ts) |
| DAP ↔ the engine | [src/debug.ts](src/debug.ts) |
| the child process and its line protocol | [src/engine.ts](src/engine.ts) |
| the webview document (CSP, nonce, payload) | [src/webview.ts](src/webview.ts) |
| stylesheets — layout only, no colour | [media/](media) |

## Three renderers, one value

The report is `soc::Report`; the published page, the gpui workbench in [sim/ui](../ui) and the
webview app here all read it. `cargo run -- --json` prints it, `app.ts` draws it, and every fact —
an address, a size, a frequency, a formatted offset — is formatted in Rust, where the table is.

Colour works the same way: `riscv/soc/src/roles.rs` emits a block of custom properties that
prefers the editor's variables and falls back to the repo's palette, and the model carries that
block in its own JSON. So no renderer names a colour, and the pages follow the theme.

## The debugger

`soc` has a ROM and no loader, so a frame is an instruction and a breakpoint is an address. The
engine is [sim/dap](../dap): the ROM under the ISA simulator from `riscv/isa`, with the console,
exit, timer and mailbox at the addresses the table declares, behind a line protocol (`step 3`,
`run 1000 0x10`, `trace`). [src/debug.ts](src/debug.ts) translates DAP to that.

What works: stop on entry, single step (the debug toolbar), continue, pause, instruction
breakpoints (`setInstructionBreakpoints`), the variables pane (Core: pc, instruction, cycles,
retired, halted, trap, console; Registers: x0..x31), and `evaluate` for `xN`, `pc`, `mem[0x…]`.

What is not there: source mapping (there is no source in the ROM), memory writes from the
debugger, and a cycle-accurate view — the engine steps instructions, not clocks.

## The signal trace

A waveform needs a scope; this window needs the shape of the last 256 instructions. One tick per
instruction: the height is where the pc was, the colour is what it did (green wrote, orange
jumped), then the console and the last few instructions. The debugger pushes state in on every
stop, so the window and the variables pane are looking at the same step.

## The traps this directory has paid for

- **`pathFormat` is required.** `@vscode/debugadapter` rejects an `initialize` without
  `pathFormat: "path"` — with `success: false` and no explanation in the UI. VS Code always sends
  it; a harness that guesses does not.
- **DAP is framed in bytes, not characters.** A `Content-Length` counts bytes, and register
  aliases carry a `·`. Reading the stream as a string and slicing by the header's number silently
  eats the next frame — which looks exactly like an adapter that ignores requests.
- **A contributed view that is not registered is an empty box.** `contributes.views` and
  `registerWebviewViewProvider`/`registerTreeDataProvider` are two halves of one fact;
  `scripts/check.mjs` compares them.
- **`<viewId>.focus` is registered by the editor.** Registering a command with that name to "show"
  the view calls itself.
- **A nonce in `style-src` disables `'unsafe-inline'`.** Styles get `'unsafe-inline'` and no
  nonce; scripts get the nonce. Anything else and every style applied from script is blocked while
  the page still looks nearly right.
- **`</script>` in a payload ends the block.** Both inline blocks escape `</` as `<\/`, which JSON
  and JavaScript strings both accept.
- **Two webview apps in one `tsc` project share a scope.** `app.ts` and `trace-app.ts` each get
  their own tsconfig; wrapping them in IIFEs breaks `declare global` and `Window` merging.
- **The preview needs the editor's variables *before* the app runs.** The app replaces
  `<body>`'s children, so a palette stub parked in the body is swept away on load; put it in the
  head.
- **A dev host inherits the folder's attach target.** `--extensionDevelopmentPath` on a folder
  that was opened in a dev container gives you an extension host in the container; open a plain
  folder (or a symlink to one) to test locally.
