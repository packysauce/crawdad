# sim/vscode

The machine, in the editor: a container where the memory map and the clocks are
**native trees** — three in the activity bar, and the trace in the panel beside the Debug Console,
where a wide run wants the width. The report lives in a tab. Every view is redrawn from the one
`Report` the adapter publishes on each stop, so the trace, the registers and the map are never
looking at different steps. The model itself is built **in this process**: `sim/napi` compiles the
crate that owns the table into a Node-API binding, so a refresh is a function call rather than a
`cargo run`.

```sh
npm install     # once: typescript, the vscode types, the debug adapter library
make vscode     # compile, check the manifest, drive the debugger, render the pages
```

Then `F5` in this folder (or `code --extensionDevelopmentPath=sim/vscode .`). In the editor:
`F5` with the "Crawdad: run the image (os/kernel)" configuration to debug — it builds `os/kernel`
first, so the image is the one you just edited — which opens **Run and Debug**, because that is
where the variables, the disassembly and the console live. `Crawdad: Show
SoC Report` opens the page in a tab, and the container's refresh icon regenerates the model.

## What is where

| piece | file |
| --- | --- |
| the container, the views, the commands, the debugger | [src/extension.ts](src/extension.ts) |
| the model, once per refresh | [src/model.ts](src/model.ts) |
| the binding, when it is built | [src/native.ts](src/native.ts) + [../napi](../napi) |
| the live value the views and the bar share | [src/workbench.ts](src/workbench.ts) |
| memory map tree (regions → registers, pc marked) | [src/layout-tree.ts](src/layout-tree.ts) |
| clocks and interrupts tree | [src/clocks-tree.ts](src/clocks-tree.ts) |
| the report, as a tab | [src/report.ts](src/report.ts) |
| the IR renderer every page shares | [src/ir-app.ts](src/ir-app.ts) |
| the IR as the host sees it (types, walks) | [src/ir.ts](src/ir.ts) |
| the signal trace tree | [src/trace-tree.ts](src/trace-tree.ts) |
| the report's navigation and live step | [src/app.ts](src/app.ts) |
| the build F5 runs first, as data | [src/build.ts](src/build.ts) |
| the task the launch configurations name | [src/tasks.ts](src/tasks.ts) |
| the matcher, against real rustc output | [scripts/matcher.mjs](scripts/matcher.mjs) |
| DAP ↔ the engine | [src/debug.ts](src/debug.ts) |
| the child process and its line protocol | [src/engine.ts](src/engine.ts) |
| the webview document (CSP, nonce, payload) | [src/webview.ts](src/webview.ts) |
| the activity-bar icon | [media/crawdad.svg](media/crawdad.svg) |
| where `cargo` is, when the editor was opened from the Dock | [src/cargo.ts](src/cargo.ts) |
| the manifest ↔ registration harness | [scripts/check.mjs](scripts/check.mjs) |
| activation without the editor | [scripts/activate.mjs](scripts/activate.mjs) + [scripts/vscode-stub.cjs](scripts/vscode-stub.cjs) |
| a real DAP conversation | [scripts/dap-check.mjs](scripts/dap-check.mjs) |
| the report page, outside the editor | [scripts/preview.mjs](scripts/preview.mjs) |

## The model is in this process

`cargo run -- --json` was the obvious way to get the table into the editor, and it cost three
things: a process launch per refresh, a PATH assumption (a Dock-launched editor has no
`~/.cargo/bin`, so every tree came up empty), and a second place where "the model" could be
built differently.

`sim/napi` is a Node-API binding over `soc` — the renderer moved into the library precisely so
another process could call it. `node scripts/native.mjs` builds it and drops `out/model.node`;
`src/native.ts` loads it; `src/model.ts` reports which path it took. The subprocess is still there
as the fallback, because a fresh clone should open without a native build.

The old template this came from (`packysauce/vscode-ext`, 2023) compiled Rust to WebAssembly and
bundled it with webpack. Node-API does the same job without the bundler, the wasm boundary, or the
plugin: `cargo build`, rename the artifact, `require` it.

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

There is no loader, so a frame is an instruction and a breakpoint is an address. The engine is
[sim/dap](../dap): *the image the block RAM starts with* — `riscv/build/kernel.bin`, built from
`os/kernel`, or the crate's built-in program when it has not been built — under the ISA simulator
from `riscv/isa`. The console, exit, timer and mailbox windows are looked up in the machine's table
by capability, so a device that moves or is renamed needs no edit here; the line protocol is
`step 3`, `run 1000 0x10`, `set 5 0x2a`, `trace`. [src/debug.ts](src/debug.ts) translates DAP to
that.

Trace entries use completed CPU fetches; a failed fetch is `<unknown>`. The automatic next-instruction
preview only reads in-bounds RAM when PMP permits the full fetch; it never probes devices.

The Protection scope shows the machine table's **requested** rights, the selected injected
backend's results and the simulator's raw PMP CSRs separately. The optional `protectionBackend`
launch setting selects a recording or unsupported test backend, or `pocket-pmp-sim`, the Pocket
installer wired to the simulator's CSRs. Recording is not hardware installation; the PMP option
changes only the simulator. Results are installation-time snapshots, not proof of the current
state after subsequent execution. Partial installs and their failure effects remain visible.
The Pocket backend cannot represent write-only regions, so installing the machine table may stop
after earlier regions were installed; locked entries remain until reset.
The most recent access fault includes
its access, address, cause and instruction PC, including a fault delivered to a handler. Reset
clears the fault and simulated CSRs.
The instruction-level timer advances once per simulator step and delivers its compare interrupt;
its timing is not cycle-accurate hardware timing.

The Debug Console accepts `protection none|recording|unsupported|pocket-pmp-sim` and
`pmp address|config INDEX HEXVALUE`. PMP writes affect only the simulator and follow its CSR lock
and coercion rules. The web lab exposes the same controls. Neither surface claims the machine's
requested rights were installed by the kernel or on an FPGA.

The point of writing an adapter rather than a panel is that the editor's debug UI is the
inspection UI: the toolbar, the variables pane, the watch pane, the disassembly view, the hex
viewer and the Debug Console all work because the adapter answers for them, not because we drew
them.

**What the editor gets from the adapter**

| capability | what it gives you |
| --- | --- |
| `variables` (Core, Registers, Devices, Protection) | core state, x0..x31, device registers, requested and observed protection, and the last access fault |
| `setVariable` | edit any register in the variables pane; `x0` is the number zero and stays zero |
| `evaluate` | `xN`, `pc`, `mem[0x…]`, and device registers by name (`mtime`, `timer.mtime`) — so they work in **Watch** and in the Debug Console |
| `readMemory` | the editor's hex viewer, any byte range |
| `disassemble` | the editor's disassembly view, from the table's own decoder |
| `setInstructionBreakpoints` | a breakpoint is an address, because there is nothing else to be |
| `output` | console writes arrive as output events, live, instead of an array re-read on each stop |
| `exited` | the toolbar and the console say `exit code 0`, not "paused" |
| `exceptionInfo` | a trap describes itself in the exception pane |
| `restart`, `terminate`, `pause` | the toolbar, with a budgeted continue so pause can interrupt it |

What is not there: source mapping (the image is a flat binary with no DWARF in it yet), memory
writes from the hex editor, a cycle-accurate view (the engine steps instructions, not clocks), and
any awareness of what the *kernel* is doing — tasks, the run queue and the ticker are visible only
through whatever the kernel prints.

## The build comes first

F5 used to load whatever `kernel.bin` was on disk, so editing `os/kernel` and pressing F5 debugged
the **previous** image and nothing said so. Every launch configuration now names
`preLaunchTask: "crawdad: build the kernel"`, so a session is build-then-debug, and a compile error
fails the *task* instead of starting a stale one.

The task is not a second build path: it runs `cargo run --quiet --manifest-path
riscv/soc/Cargo.toml -- kernel`, which is exactly what `make kernel` is a one-line shim onto, in the
same workspace root, with `cargo` resolved the way [src/cargo.ts](src/cargo.ts) resolves it for the
model. `crawdad-rustc` is a contributed matcher rather than a built-in one — the editor ships no
`$rustc`, so it is declared here — and rustc's `error[E0308]: … --> src/main.rs:10:5` reaches the
Problems pane.

Three copies of that task's name exist — `initialConfigurations` and `configurationSnippets` in the
manifest, and the `LAUNCH` the extension hands the debug view — and the editor matches
`preLaunchTask` by name and nothing else. So `scripts/check.mjs` compares the manifest's copies with
[src/build.ts](src/build.ts), `scripts/activate.mjs` compares the one the provider actually offers,
and a rename is a red harness instead of an F5 that quietly stops building.

## The signal trace

A waveform needs a scope and a clock; this is the shape of the last instructions instead. A tree:
a **Console** group whose children are its lines, then the most recent instructions, newest
first — the address and cycle in the description, an icon for wrote/jumped, and the newest one
tinted. It is the debug view's companion: the variables and the disassembly are where you inspect,
and this is where you see the run.

## The report follows the pc

The report tab takes the live value. The first paint folds it into the model the same way `--json`
prints it; after that the host posts `{ type: "live", live }` and the app touches classes only —
the region the pc is in is outlined on the map and on its row, and the badge in the bar says
`pc · instruction`. Replacing the document would reset the tab and the open region. The memory
map tree marks the same region with a breakpoint icon, so the sidebar and the page agree.

## The traps this directory has paid for

- **`pathFormat` is required.** `@vscode/debugadapter` rejects an `initialize` without
  `pathFormat: "path"` — with `success: false` and no explanation in the UI. VS Code always sends
  it; a harness that guesses does not.
- **A problem matcher's base is the crate, not the workspace.** rustc prints paths relative to
  the directory cargo runs it in, which is the *package* (`os/kernel`), so `src/main.rs` is not
  `os/kernel/src/main.rs` — the matcher resolves from `${workspaceFolder}/os/kernel`, and
  `scripts/check.mjs` joins that to the linker path `riscv/soc/src/tasks.rs` names. A matcher that
  resolves from the workspace root silently puts every diagnostic in a file that does not exist.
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
