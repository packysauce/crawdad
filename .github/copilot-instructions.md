# Working notes for agents

## Communication

- Match the user's vibe.
- Short ask, short answer. No padding, no recap.
- Short words but a big ask (a design question, a review, a plan)? **Take the words** — long is fine when it is carrying evidence or tradeoffs.
- Numbers, comparisons and status boards render as `vscode-ui` blocks (`<Metric>`, `<BarChart>`, `<Table>`, `<Disclosure>`), not as prose. `html-preview` only when layout is the point; `open_canvas` opens Chrome, not an editor pane.
- Files are links, code fences are tagged, long evidence is collapsed.
- Applies to chat, commit messages and doc prose. Source comments stay plain.

## Project

- Code generation is Rust: the SoC lives in `riscv/soc/src/machine.rs` as const data and
  the views emit Spade, Rust constants and docs. No Python for code generation.
- Compiler-guided development: declare what should exist, then follow the errors. A red build
  is a to-do list, and every error should name the next file or field.
- One table, many views: an address is written once. `make machine` regenerates, and
  `make verify` fails if a view is stale.
- Every layer gets a harness that does not need the layer above it.
- Prove claims with the smallest command: `make verify` for unit layers, `make sim` for the
  whole core.
- Every bench includes `riscv/verify/trace.vh` and reports through it: `trace_begin`,
  `trace_case(what, a, b, got, want)`, `trace_end`. `+VERBOSE` prints every case and
  `+TRACEFILE=<path>` writes them for `soc trace <path>`. Field offsets come from a generated
  include, never a hand-sliced range.
- No Python. Host tools are subcommands of the generator (`soc sanitize|hoist|pads|ppm2png|field|
  trace`), so the repository is one language; `riscv/soc/src/text.rs` says why each survives.
- The kernel has no global allocator, so anything reachable from it must not pull in `isa`'s text
  path (`String`, `Display`). Gate such items behind `feature = "std"`, as `rom.rs` does: the
  failure is `no global memory allocator found` at kernel link time, not a warning.

## jj

- `@` is the slice being worked; amend its description rather than inventing a new change.
  `jj describe -r <rev>` rebases descendants safely.
- Move a stray file into an earlier commit with
  `jj squash --from @ --into <rev> <paths>`; it keeps the current slice about one idea.
- A red build is fine during a slice, but a committed slice should end green.

## The gate is necessary, not sufficient

- `make verify` covers the host build, the RTL benches and the Spade parse. It does **not** cover
  the target matrix or the docs build, which is exactly what CI adds:
  - `cargo build --no-default-features --target riscv32imac-unknown-none-elf` for `isa`, `hal`,
    `soc` and the kernel — anything that drags `tracing` in fails there, because `tracing-core`
    reaches `once_cell`, which has no `race` module without std.
  - `make spans`, which builds `hal`'s `trace` example and needs its feature named.
- So: after a push, `gh run list --limit 2` before starting the next slice. Five pushes went out
  red in one session because the local gate was green every time and nobody looked.

## A fit is only about the source if the source was built

- `soc bitstream` runs `board/quartus.sh`, which compiles whatever `generated/spade.sv` is lying
  there. `make bitstream` used to never rebuild the Spade, so two experiments came back identical
  to three decimals against a netlist nobody was editing. `quartus.sh` builds first now — do not
  remove that step, and do not trust a fit that came back *exactly* unchanged.

## Numbers come from `make numbers`

- `make numbers` prints slack, fmax, area, the worst element, the hottest net, CPI and MIPS on one
  screen. It only reads reports, so it is instant and worth running before and after every change.
- It prints the age of every input and calls out anything older than the netlist. **Quote it, do
  not remember it** — CPI and slack were both being argued from memory for hours.
- `./board/quartus.sh` makes the fit reports (~10 min); `make verify` makes the CPI logs (~1 min).
  `make numbers` never starts either.
- `.github/skills/quartus/SKILL.md` has the table of which command regenerates which number.

## Branches and the roadmap

- `main` is real work, and work lands as commits on it. There is no plan branch: the roadmap
  is **GitHub issues**, and an issue is where a slice is described, discussed and closed.
- A slice in progress is a commit on `main` that ends green (`make verify`).
- `base` is the imported template, so `base..` is the whole journey.

## The window (sim/ui)

- `sim/ui` is a standalone workspace: gpui is heavy and pre-1.0, so `make verify` does not pay for it.
  `make ui` runs its tests, including the headless screenshot that asserts glyphs.
- Run it with `cargo run --bin crawdad-ui` (add `report` to open on the report tab).
- Widgets take `theme::Tokens`; `rgb(` outside `theme.rs` fails `tests/theme.rs`.
- Read `.github/skills/gpui/SKILL.md` before touching it: the font and theme traps there each
  cost a debugging session.

## Two lanes

- **Core lane** owns behaviour: `riscv/src/machine/*.spade`, `riscv/src/machine.spade`, `os/`,
  and `machine.rs` as the data.
- **Docs lane** owns presentation: `html.rs`, `views/page/*`, `docs/*.html`.
- They meet at `machine.rs`: a region or field added there becomes a card on the map for free.
- The docs lane may only render what the table or `facts.rs` knows — never a hand-typed number.
- `make machine` writes the table's views; `make report` writes only the page that counts
  files on disk, so core work does not drag that churn into every commit.
- `core.spade` no longer declares its data: the phase alphabet and the transition come from
  `typestate::RULES`, the CSR addresses from `isa::Csr`, the `mcause` codes from `isa::CAUSES`,
  each rendered and symlinked into `riscv/src/soc/`. What is left in the file is the datapath.
