# Working notes for agents

## Communication

- Match the user's vibe.
- Short ask, short answer. No padding, no recap.
- Short words but a big ask (a design question, a review, a plan)? A long answer is welcome.
- One thought per line, emoji bullets for context.
- Applies to chat, commit messages and doc prose. Source comments stay plain.

## Project

- Code generation is Rust: the SoC lives in `riscv/soc/src/spec.rs` as const data and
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

- `@` is the slice being worked; the empty changes above it are the plan, so amend descriptions
  rather than inventing new ones. `jj describe -r <rev>` rebases descendants safely.
- Move a stray file into an earlier commit with
  `jj squash --from @ --into <rev> <paths>`; it keeps the current slice about one idea.
- A red build is fine during a slice, but a committed slice should end green.

## Branches

- `main` is real work only. `plans` is the stack of empty, described changes — the roadmap,
  kept as commits.
- When a slice is finished it is rebased onto `main` and the bookmark follows; `plans` is
  rebased onto the new tip. Both push together: `jj git push -b main -b plans`.
- `base` is the imported template, so `base..` is the whole journey the report draws.

## The window (sim/ui)

- `sim/ui` is a standalone workspace: gpui is heavy and pre-1.0, so `make verify` does not pay for it.
  `make ui` runs its tests, including the headless screenshot that asserts glyphs.
- Run it with `cargo run --bin crawdad-ui` (add `report` to open on the report tab).
- Widgets take `theme::Tokens`; `rgb(` outside `theme.rs` fails `tests/theme.rs`.
- Read `.github/skills/gpui/SKILL.md` before touching it: the font and theme traps there each
  cost a debugging session.

## Two lanes

- **Core lane** owns behaviour: `riscv/src/machine/*.spade`, `riscv/src/cpu.spade`, `os/`,
  and `spec.rs` as the data.
- **Docs lane** owns presentation: `html.rs`, `widgets.rs`, `views/*` (except `spec.rs`),
  `docs/*.html`.
- They meet at `spec.rs`: a region or field added there becomes a card on the map for free.
- The docs lane may only render what the table or `facts.rs` knows — never a hand-typed number.
- `make machine` writes the table's views; `make report` writes only the page that reads the
  jj log, so core work does not drag report churn into every commit.
