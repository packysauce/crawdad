# crawdad-silicon

A canvas that draws the crawdad figure model — the same model `svg`, `native`, `mermaid` and
`to_json` draw, rendered a fourth time by a page that knows nothing about this repository.

```sh
cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- floor  --json   # the plan
cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- figures --json  # bus + address space
cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- spans riscv/build/trace/cpu.json --json
```

Hand the `figures` array to the canvas: `open_canvas({ canvasId: "crawdad-silicon", input })` the
first time, `load` afterwards.

Six nouns, six renderers: `floor`, `timeline`, `wave`, `bus`, `bitfield`, `strip`. A noun with no
renderer says so on the page instead of drawing nothing — that is the check that the vocabulary is
a vocabulary and not a transcript of one drawing.

Colours are the editor's own (`--vscode-charts-*`), so the panel belongs to the theme.
