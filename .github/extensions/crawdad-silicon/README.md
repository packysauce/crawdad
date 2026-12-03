# crawdad-silicon

A canvas that draws the crawdad figure model — the same model `svg`, `native`, `mermaid`, `dot`,
`wavedrom`, `vcd`, `trace` and `to_json` draw, rendered a fourth time by a page that knows nothing
about this repository.

Open it and it reads the checkout it is open in; hand it figures and it draws those instead.

```sh
cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- schematic --json
cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- figures   --json
cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- floor     --json
cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- spans riscv/build/trace/cpu.json --figures
```

- `open_canvas({ canvasId: "crawdad-silicon", input: {} })` — the panel fills itself from the repo.
- `open_canvas({ canvasId: "crawdad-silicon", input: { figures } })` — draw exactly these.
- `load({ figures })` — replace what it shows.
- `refresh({})` — re-read the repo (a `load` that arrives during a refresh wins).

Seven nouns: `floor`, `timeline`, `wave`, `bus`, `bitfield`, `strip`, `schematic`. A noun with no
renderer says so on the page instead of drawing nothing — that is the check that the vocabulary is
a vocabulary and not a transcript of one drawing.

A figure is a **tree**, not a leaf: `plot.zoom` holds the pictures one level in, drawn recursively
under "one level in". `soc schematic` attaches the fitter's floorplan that way, so the block
diagram zooms to where the logic actually landed.

## Taking a picture elsewhere

The page is a viewer; the interchange formats are the generator's, so every tool gets the model
rather than a screenshot.

| noun | notation | read by |
| --- | --- | --- |
| `wave` | WaveDrom JSON (`--wavedrom`) | wavedrom.com, editor extensions |
| `wave` | VCD (`--vcd`) | GTKWave, Surfer, logic analysers |
| `timeline` | Chrome Trace Event Format (`--trace`) | Perfetto, `chrome://tracing` |
| `bus` | Graphviz DOT (`--dot`) | `dot`, Graphviz |
| any | GitHub Markdown (`--markdown`) | a README, a pull request |
| any | SVG (`--svg`) | a page, a slide, a diff |

```sh
soc figures --dot | dot -Tsvg > bus.svg
soc spans --trace > trace.json        # open in Perfetto
soc spans --vcd   > wave.vcd          # open in GTKWave
soc figures --markdown >> README.md
```

## The graphs are Cytoscape's

`bus` and `schematic` are graphs, and the model already says which column and row each box is in,
so the layout is `preset` and the library owns the rest: pan, wheel zoom, edge routing, and the
level of detail that drops the second line and the edge labels when you are zoomed out.

- Vendored: `vendor/cytoscape.min.js`, Cytoscape 3.35.0, MIT (the licence banner is in the file).
- The page loads it with a plain `<script>`; if the file is missing the panel falls back to a
  list of boxes and wires, and the chart nouns are unaffected.
- `Fit`, `−` and `+` are the only controls the page adds.
- Rust still renders the same figure for the docs (`soc schematic --svg`), because a printed page
  has no library.

## Hosts

- No inline scripting: the page loads `/assets/app.js` and `/assets/app.css`, so a content policy
  that refuses inline JavaScript still gets the drawings.
- No scripting at all: the server renders a table per figure into the page, and `<noscript>` says
  so — a panel is never blank.
- Colours are the editor's own (`--vscode-*`), so the panel belongs to the theme.

## Endpoints

`/` · `/figures` · `/events` (SSE) · `/refresh` (POST) · `/assets/app.js` · `/assets/app.css`
