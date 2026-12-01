---
name: vscode-extension
description: Building a real VS Code extension — activity-bar container, tree and webview views, editor panels, an inline debug adapter, and rendering a model with the editor's theme. Use when an extension needs containers, a debugger, or webview panels, and when an extension "loads but shows nothing".
---

# Building a VS Code extension

A working extension is five declarations that must agree with five registrations. Most "it loads
but shows nothing" bugs are that disagreement, not the logic.

## The shape

```
package.json            contributes: viewsContainers, views, commands, menus, debuggers
src/extension.ts        activate(): every registration the manifest promises
src/*-tree.ts           TreeDataProvider per tree
src/report.ts           WebviewViewProvider (sidebar) + createWebviewPanel (tab) — same document
src/debug.ts            LoggingDebugSession: DAP in, your engine out
src/engine.ts           the child process and its protocol
src/webview.ts          the document: CSP, nonce, payload, app
media/*.css             layout only; colours come from the theme
scripts/check.mjs       manifest ↔ code agreement, CSP shape, palette discipline
scripts/dap-check.mjs   a real DAP conversation with no editor
```

## The manifest, verbatim

```jsonc
"viewsContainers": { "activitybar": [{ "id": "acme", "title": "Acme", "icon": "media/acme.svg" }] },
"views": { "acme": [
  { "id": "acme.page", "name": "Page", "type": "webview" },
  { "id": "acme.tree", "name": "Items" }                  // type defaults to "tree"
]},
"commands": [{ "command": "acme.refresh", "title": "Acme: Refresh", "icon": "$(refresh)" }],
"menus": { "view/title": [{ "command": "acme.refresh", "when": "view == acme.tree", "group": "navigation" }] },
"debuggers": [{ "type": "acme", "label": "Acme", "languages": [],
  "configurationAttributes": { "launch": { "required": [], "properties": { "stopOnEntry": { "type": "boolean", "default": true } } } },
  "initialConfigurations": [{ "type": "acme", "request": "launch", "name": "Acme: run" }]
}]
```

Registrations, all inside `activate(context)`, all pushed to `context.subscriptions`:

```ts
vscode.window.registerWebviewViewProvider("acme.page", provider);
vscode.window.registerTreeDataProvider("acme.tree", tree);
vscode.commands.registerCommand("acme.refresh", () => tree.refresh());
vscode.debug.registerDebugConfigurationProvider("acme", { provideDebugConfigurations: () => [LAUNCH] });
vscode.debug.registerDebugAdapterDescriptorFactory("acme", {
  createDebugAdapterDescriptor: () => new vscode.DebugAdapterInlineImplementation(new Session()),
});
```

The activity-bar icon must be a single-colour SVG with `stroke="currentColor"` — VS Code masks it.

## The debug adapter

- Extend `LoggingDebugSession` from `@vscode/debugadapter` (plus `@vscode/debugprotocol` for the
  types). It already implements `vscode.DebugAdapter`, so `DebugAdapterInlineImplementation` takes
  it directly: no socket, no `--server` flag, no stub process.
- **`pathFormat: "path"` is mandatory in `initialize`.** The library answers
  `success: false, message: "debug adapter only supports native paths"` and the UI shows a
  session that immediately dies.
- Order matters: `initialize` → set capabilities → `sendEvent(new InitializedEvent())`; then
  `launch` → `sendResponse(response)` → `sendEvent(new StoppedEvent(reason, threadId))`. A stop
  before the launch response leaves the editor waiting.
- No source? Then a frame is an instruction: `frame.instructionPointerReference = "0x00000010"`,
  `new Source("rom", "program")`, line/column 0. That pointer is what makes step-into and
  instruction breakpoints work (`supportsInstructionBreakpoints: true`,
  `setInstructionBreakpointsRequest`).
- `pause` must not block: set a flag your run loop reads between slices.
- `disconnect`/`terminate` must kill the child and send `TerminatedEvent`, or the toolbar stays.

## Driving the adapter without an editor

`LoggingDebugSession.start(inputStream, outputStream)` takes any two streams, so a Node script can
be the client. This is the only way to prove a debugger works in CI.

- Frame by **bytes**: `Content-Length` counts bytes; register aliases and any non-ASCII text make
  a decoded string's length wrong, the next frame is eaten, and it looks like the adapter ignored
  a request.
- Build the whole conversation: initialize → initialized → launch → stopped → stackTrace → scopes
  → variables → evaluate → next → stopped → continue → exited → disconnect → terminated, asserting
  both responses *and* events.

## Webviews

- One document builder for both a `WebviewView` and a `WebviewPanel`; the editor decides where to
  put it. `retainContextWhenHidden` exists only on panels.
- CSP that works: `default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-…'`. A nonce
  in `style-src` makes `'unsafe-inline'` be **ignored** per spec, so every style applied from
  script is blocked and the page still looks nearly right.
- Payload as `<script type="application/json" id="model">` and an app script that reads it. Escape
  `</` as `<\/` in both inline blocks, or a `</script>` in the data ends the element.
- Theme: publish role tokens as custom properties that prefer `var(--vscode-…)` with a fallback;
  then no renderer file ever names a colour. Shout at yourself with a check script that greps for
  `#rrggbb`.
- A bootstrap script that calls a global (`window.acmeRender(payload)`) keeps the app a plain
  script — no bundler, no module loader. Two such apps need **two tsconfigs**: as global scripts
  they share one scope, and IIFE-wrapping breaks `interface Window` merging.

## Testing the extension without clicking

- `scripts/check.mjs`: compare `contributes.views` with the `register*ViewProvider`/
  `registerTreeDataProvider` calls, `contributes.commands` with `registerCommand`, and the debug
  `type` with the adapter factory. A view contributed but never registered is an empty box; a
  command contributed but never registered appears in the palette and does nothing.
- Render the webview document from Node (`scripts/preview.mjs`) with the editor's dark variables
  stubbed in, then look at it in a browser. The palette stub must go in `<head>`: an app that
  calls `body.replaceChildren` on load will delete a stub parked in the body.
- Launch a dev host for a **plain** folder. `--extensionDevelopmentPath` on a folder that was
  previously opened in a dev container gives you an extension host inside the container, where
  host paths do not exist.

## The manifest is a schema, and the editor validates it

Open `package.json` in the dev host and read the Problems pane: VS Code ships the extension
manifest schema, so it will tell you about a missing `icon` on a view, `altText` spelled `alt`,
or `markdown` given as a string where an array of blocks is required. None of those are errors the
editor reports at runtime — an invalid walkthrough is silently *dropped*, and
`openWalkthrough` then falls back to the plain Welcome page, which looks like the command is
wrong. Read the Problems pane before debugging behaviour.

## Traps that cost the most time

- **A panel is the answer to "nothing here can say this".** If the content is a list with columns —
  regions, clocks, registers, recent instructions — a tree is the native view: collapsible,
  keyboard-navigable, theme icons, a description column, an editable variables pane. Reach for a
  webview when the content is a canvas (a waveform, a map drawn to scale) and not before.
- **A model that lives in Rust does not need a subprocess.** `cargo run` per refresh is a process
  launch, a PATH assumption, and a second build of the same model. A Node-API binding
  (`#[napi]`, `crate-type = ["cdylib"]`, rename the artifact to `.node`) is a function call —
  keep the subprocess only as the fallback for a fresh clone. The renderer has to live in the
  library for this: a `--json` mode implemented in `main.rs` cannot be called in-process.
- **A GUI-launched editor has no shell PATH.** `spawn("cargo")` works from a terminal and fails
  from the Dock, because `~/.cargo/bin` is added by a shell profile; the failure shows up as
  silently empty trees. Resolve the binary (`$CARGO`, then `~/.cargo/bin`, then PATH).
- **Even an error page is a webview.** `<pre>${error}</pre>` makes the editor warn that the
  extension created a webview without a CSP, and that warning is the only trace a reader gets.
- Registering `<viewId>.focus` yourself: the editor already registers it, so "show the view"
  becomes infinite recursion.
- Debugging an adapter with a hand-written DAP client that omits `pathFormat` — you will debug a
  request VS Code never makes.
- Forgetting `sendEvent(new InitializedEvent())`: the session starts and the toolbar never appears.
- Treating `variablesReference` numbers loosely; they are yours to define, and a collision between
  a scope and a variable container silently returns the wrong pane.
- **The debug UI is free once the adapter answers.** `output` events make the console live,
  `exited` makes the toolbar say the exit code, `setVariable` makes the variables editable,
  `evaluate` by name makes the watch pane work, and `supportsSteppingGranularity` stops "step
  over" from being a lie on a machine with one kind of step.
