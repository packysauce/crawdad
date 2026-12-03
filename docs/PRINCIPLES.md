# Principles

What this project is actually about, written down so the next decision can be checked against it.
Every rule here was paid for by a bug in this repository; the ones with a number were paid for
twice.

## 1. Complete representation in types

A value should be able to express exactly the states that are legal, and no others.

- `Decoded { op, rd, rs1, rs2, imm }` was a **field bag**: every instruction carried every field, so
  an R-type had a meaningless immediate and `lui` had a meaningless `rs2`. Only the reader knew
  which fields mattered, and only the reader kept them straight.
- `Instr::Branch { rs1, rs2, target: Offset }` says what a branch has. There is no way to write a
  branch with an immediate operand, because no such term exists.
- The rule generalises: `Xreg` cannot be confused with `Shamt`, `UImm` with `Simm`. If two things
  are different, they are different types.
- `Result`/`Option` over sentinels. `None` means "this format has no funct3"; `u32::MAX` meant "the
  author said so", and a wildcard that matches everything is a wildcard that hides a bug.
- **No magic strings.** An identifier is the fact: `instructions!`-era tables wrote `Op::Beq, "beq"`
  and the two could drift. The identifier *is* `beq` now, and every rendering (assembly, docs, the
  Spade tag) is derived from it.
- A field that is only ever set to one value is not a field.

## 2. Correctness by construction, at compile time

If a rule can be checked by the compiler, it must not be checked by a test.

- The machine table is `const` data validated by a `const fn`: a region that overlaps, a size that
  is not a power of two, a region naming a clock that does not exist **does not build**.
- The decoder is a `const fn`, so a table can be decoded where it is written:
  `const DECODED: Instr = match decode(word) { Ok(d) => d, Err(_) => panic!("…") };`
- `encode` is a `const fn` too, so a program is a `const` array of `Instr` that rustc packs. There
  is no assembler to write, and no hex to mistype.
- Exhaustive `match` is the design's spine: adding `mul` to a family makes every place that has to
  handle it a compile error, in order, in the file it lives in. The compiler is the to-do list.
- Clock domains are borrows. `Domain<'a>` carries the lifetime of the clock it branched from, so a
  driver cannot outlive the clock it hangs off — the borrow checker is the clock-tree checker.
- **A red build named the next file is the working state.** A green build that needed a runtime
  assertion is a missed opportunity.

## 3. One table, many views

An address, an encoding, a device is written **once**. Everything else is a rendering.

- The machine table produces the Spade bus, the kernel's constants, the docs page, the testbench
  header, and the diagram.
- The ISA table produces the decoder, the disassembler, the simulator, the Spade decode, and the
  vectors that check the Spade decode.
- Views are **stable** (reproducible from the table alone) or **unstable** (read the world: the
  file tree), and either may live in git. `make check` compares the committed stable ones; a
  published page or an unstable view is regenerated, never verified.
- Generated output is not committed when it can be reproduced. `spade.sv` left git; the report left
  git and became a CI artifact. What stays in git is what a human wrote or what cannot be rebuilt.

## 4. Documentation is a view, not a copy

- `docs/generated/CPU.md` described `f3(Op::Beq, "beq", 0)` two commits after that form was deleted. Prose
  quoting code is a copy, and a copy drifts.
- Now the prose lives in `docs/CPU.tmpl.md` and every code block is an include:
  `{{include riscv/isa/src/lib.rs#table}}`. A renamed region is a build failure.
- The general rule: **a doc that names a symbol needs either a generated excerpt or a test that
  asserts the claim.** Prose can state intent; it cannot be trusted with facts.

## 5. Every layer gets a harness that does not need the layer above

- The ALU and the devices have iverilog benches. The bus has a bench. The CPU has a bench against an
  always-ready memory. The whole machine has a bench that runs a program and checks what came out.
- The ISA has unit tests and a **round-trip property**, which found two encoder bugs the moment it
  existed: `srai` losing its funct7, `ebreak` becoming `ecall`.
- The generated decoder has a bench driven by generated vectors, so the bench cannot describe an
  instruction set the table does not have.
- A layer that can only be tested through the layer above it is a layer whose bugs are attributed to
  the layer above.

## 6. Two implementations, or one unverified one

- The simulator and the hardware are diffed against each other; neither is trusted alone.
- The HTML page and the native window render the same models; a decision made in one must not be
  remade in the other.
- `Tone` is decided once and rendered per target. A colour is a renderer's business; a state is the
  model's.

## 7. Prove the check fires

- A check nobody has seen fail is indistinguishable from a check that does not work.
- Delete the thing it guards, watch it fail, restore it. `--check` was proved by editing one
  `funct3`; the round-trip was proved by it catching a real bug on the first run.
- A negative assertion has to go through the code under test. The first `test_gate.py` called the
  detector and the recorder separately, so deleting the line joining them left it green.

## 8. The seam is the design

- `riscv/isa` is a declaration; `riscv/soc` renders it. `os/hal` is the seam the kernel compiles
  against. `machine.rs` is the single point where core and docs meet.
- Two lanes: **behaviour** (`*.spade`, `os/`, `machine.rs` as data) and **presentation**
  (`views/`, `html.rs`, `docs/`). They touch only at the table, which is why a region added there
  becomes a card on the map for free.
- The docs lane may only render what the table or the facts module knows. A hand-typed number in a
  view is a bug with a delay fuse.

## 9. Say what is not true yet

- The progress page draws a dashed card for a region with no device instead of hiding it.
- Commit messages record what was **not** verified: "the CPU never ran" was a bench bug, and the
  message said the SoC bench only proved elaboration.
- The roadmap is GitHub issues. Nothing in the tree restates it, so nothing in the tree ages.

## The one-line version

> Declare the shape you want, in types that cannot express anything else, in a place the compiler
> checks. Then let the errors tell you what is left, and generate every copy you would otherwise
> have written by hand.
