---
description: Rules for the SoC crate — the const-fn layout that generates Spade, Rust and docs.
applyTo: 'riscv/soc/**'
---

# The SoC layout

`riscv/soc/src/machine.rs` is the single source: regions, registers, interrupts, and which
device answers for each. It is two traits: `Machine` is the design (word, address, instruction,
bus, page, counter, and the numbers derived from them) and `Board` is the placement (name, table,
regions, interrupts, clocks). A bound names the one it reads. Views in `riscv/soc/src/views/` turn it into
`riscv/src/soc/main.spade`, `riscv/soc/src/consts.rs` and `docs/generated/09-machine.html`.
`soc machine` regenerates; `soc check` fails if a *checked-in* view has drifted. Generated
*hardware inputs* (`riscv/src/soc/*.spade` written by the generator, `riscv/bench/*.vh`) and the
progress page are gitignored build outputs, so they can never conflict with a commit; the generated
*documentation* (`docs/generated/*.html`, `docs/generated/CPU.md`) and `riscv/soc/src/consts.rs` stay in git —
`consts.rs` because the crate cannot compile without it.

`Machine::ISA` is what the core *implements* — width and extensions — and `Machine::TARGET` is the
rustc triple for it; both are declared once per machine, and `soc targets` is the check. It is a
different fact from the ISA table in `riscv/isa`, which says what an instruction *means*: the
table has an `M` row so the decoder and the simulator can handle `mul`, and the Pocket traps it.
The target must claim no more than `ISA` does (`rustc --print cfg` is the compiler's opinion), and
the kernel builds for `TARGET`. `docs/generated/CPU.md`'s `{{isa}}` is rendered from `ISA`, so the prose
cannot claim an extension the core does not retire.

## One entry point

`soc` (`riscv/soc/src/main.rs`) is the front door for every job here: the generator, the gate, the
builds and the sims. The job list is one array in `tasks.rs` and the gate's steps are one array in
`verify.rs`; help, filtering (`soc verify alu`) and the step count all read those arrays, so a
hand-typed list cannot drift from what runs.

- `make <task>` is a one-line shim, kept for muscle memory. Do not put logic back in the Makefile.
- `cargo soc <task>` works from the root via `.cargo/config.toml`; there is no root workspace, and
  adding one would make the window's gpui build share a target dir with the kernel's.
- `soc verify` keeps going after a failure and writes `riscv/build/verify/NN-tag.log` per step.

## const fn limits (stable Rust, measured)

- Const fns cannot be trait methods: `E0379`. Use inherent `impl` blocks or free fns.
- `&mut impl Trait` in a const fn: `E0015`, because trait methods are not const. The HAL must
  be a concrete struct with inherent const fns.
- No `format!` in const: `E0015`. Text is a build-tool step, never a const.
- No slice *range* indexing (`&xs[..n]`): `E0658`. `slice::split_at` works.
- Enum `==` is not const: use `matches!(x, Kind::Mmio)`.
- `str::eq` and `char::is_ascii_*` on `&str` are not const — write byte-wise helpers
  (`validate::str_eq`, `validate::is_ident`).
- Fixed capacities are unnecessary if the data is an associated const: `&'static [T]` in a
  const item is promoted, so regions may differ in shape.

## Algorithms that render to hardware

The ALU is not written twice. `riscv/isa/src/word.rs` is a word algebra — the arithmetic
operators, `lit`, `ltu`, `mux` — with two implementations: `Val(u32)` for the simulator, and
`Sym` for a node graph. A function written over `W: Word` is then both the reference
implementation and the thing `riscv/soc/src/expr.rs` prints as Spade, so there is no
per-operator view to drift and no `expr()` to keep in step.

Two rules when writing one:

- **No data-dependent `if`.** A symbolic word has no value to branch on. Static dispatch (`match`
  on a tag) is fine; a choice on a value is `cond.mux(a, b)`. That is the whole difference
  between code that describes a computation and code that describes a circuit.
- **The algorithm owns the ISA's masking.** The leaf ops panic on a shift past the word, so a
  forgotten `& 0x1f` is a test failure rather than silent agreement with a masking host.

The cost is that `Word` is a trait: such a function cannot be a `const fn`, so its specification
is checked by `cargo test` and by the rendered vectors, not by the compiler. Say so where the
function lives rather than implying the build still refuses a wrong operator.

Because the rendering is mechanical, a *rewrite* of one is provable rather than hopeful:
`riscv/verify/run_equiv.sh` miters the built ALU against a frozen reference netlist and proves the
difference unsatisfiable. When you print a piece that was hand-written before, keep a reference
and do the same — vectors cannot rule out the case nobody thought of.

## Adding an instruction

1. `make spec` downloads the RISC-V unified database (pinned commit, gitignored), and a `Group` in
   `riscv/isa/build.rs` names the opcode class, its format and its width.
2. Its mnemonics go into `FAMILIES`. The build then emits the instruction struct, the `Instr`
   variant, the decode, the encode, the disassembly, the mnemonic and the dispatch arm.
3. The body goes in `riscv/isa/src/microcode/`, in the `impl` of that extension's generated trait
   (`RvI`, `RvM`, `RvA`, `RvZicsr`, `RvPrivileged`). The compiler names the ones still missing.
4. An instruction the machine cannot execute is declared `ABSENT` in `build.rs` with a reason.

## Adding a device — the checklist

1. `Region { .. .device("name::name") }` in `machine.rs`. Every `mmio` region must name one, and
   the machine does not compile without it.
2. `riscv/src/soc/name.spade` returning `DeviceOut` (`ready`, `rdata`, `irq`, `tx`, `halt`).
   The `mod` list is generated, so a missing file is a build error naming the path.
3. If the kernel needs it: a branch in `wire()` and a `Need` in `os/hal`. If only the bus
   needs it, do nothing there — `wire` binds what the kernel asks for and `Hal::seal` catches
   omissions.
4. `make machine`, then `make verify`.

## Failure messages

- Bad table: `E0080: riscv/soc/src/machine.rs: the machine table is invalid`.
- Detail: `cargo test --lib` names the region (`size is not a power of two in region console`).
  The assert is `#[cfg(not(test))]`, and the lib is built normally for the bin's tests, so
  plain `cargo test` hits the E0080 first.
