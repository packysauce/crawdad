---
name: spade
description: Writing, reading and debugging Spade HDL in this repo — Rust-to-Spade mapping, compiler behaviours verified by experiment, the block-RAM API, and iverilog testbench traps.
---

# Spade

Spade is an HDL that borrows Rust's syntax and type system and removes everything a chip
cannot do. Build it with `cd riscv && swim build`, which writes `riscv/build/spade.sv`
(readable Verilog) that both Quartus and the iverilog benches consume.

## Rust to Spade

| Spade | Rust | hardware |
|---|---|---|
| `entity video(clk: clock) -> Out` | a module with a signature | a Verilog module; the returned struct is one packed output port |
| `let x: uint<10> = a + b;` | `let` | a wire, combinational |
| `reg(clk) x = next;` | nothing | a flip-flop: `x` is this cycle, the right-hand side is next |
| `fn` | `const fn` roughly | inlined logic, no module boundary |
| `struct` / `enum` | same | wires / an encoding; `enum State` is a few bits |
| `match` | same, **exhaustive** | a mux tree |
| `+.` `-.` | `wrapping_add` | add without carry |
| `trunc(x)` | `x as u8` | keep low bits |
| `inst` | — | required to instantiate an entity |

A state machine is a `struct` of state + one pure `fn step(c) -> C` + one `reg(clk) c = step(c)`.
`riscv/src/machine/sdram.spade` is the worked example.

## Verified compiler behaviour (measured, not guessed)

- **`mod foo;` resolution.** At the crate root: `src/foo.spade` or `src/foo/main.spade`.
  Inside a non-root module: `src/<module>/foo.spade`. Creating `src/<module>/` makes Spade
  demand `src/<module>/main.spade` as its entry point — a directory module needs one.
- **Missing file:** `error: Did not find src/machine/bram.spade or src/machine/bram/main.spade`.
- **`match` is exhaustive:** `error: Non-exhaustive match: pattern Op::Nop not covered`, with a
  span over the whole match.
- **A wildcard escapes that check silently.** `_ => x` on an already-complete match is accepted
  with no warning; there is no unreachable-pattern lint. Exhaustiveness is only as strong as the
  rule against `_`.
- **Struct literals must name every field:** `error: Missing argument: hs`.
- **`else` needs a block:** `if c { a } else { 0 }`, never `else 0`.
- **`trunc` needs a type in scope:** annotate once — `let sel: uint<4> = trunc(addr);` — or
  `error: Type of expression is not fully known`.
- **`#[no_mangle]` matters.** Without it a module is named `\pocket_spade::machine::region_bases`
  and Quartus 22.1 truncates at the `#`. `board/build.sh` runs
  `soc sanitize` for the rest.
- **Arithmetic widens.** `a + b` and `a - b` on `uint<32>` infer `uint<33>`; `+.` and `-.` stay
  in the width. The same goes for `a << s` — the shift is one bit wider than the left operand, so
  every shifted arm needs `trunc` back to the word.
- **`as` does not change signedness.** `uint<32> as int<32>` is a type error, so signed operators
  are built unsigned: `slt` flips the sign bit before comparing, `sra` shifts down and ORs
  `0xFFFF_FFFF -. (0xFFFF_FFFF >> s)` — which also avoids a shift by thirty-two.
- **`<<` wants both operands at one width.** Shift by `b & 0x1F` kept at `uint<32>`, not by a
  `uint<5>` amount.
- **Generic entities** use turbofish with `$`: `inst dp_bram::<13, uint<32>, 4096>$(clk, clk)`.

## Pipelines — the construct the core is not built from

`pipeline(N)` is a unit with `N` stages, each bare `reg;` a boundary, and the depth is part of the
type when it is instantiated:

```spade
pipeline(3) pl(clk: clock, a: int<16>) -> int<18> {
    let x = a << a;
    reg;
    let y = x + a;
    reg;
    let res = y + y;
    reg;
    res
}

entity top(clk: clock) -> int<18> {
    inst(3) pl(clk, 0)      // a wrong depth is a compile error, not a surprise in the fitter
}
```

What that *emits* is the useful part. A value in scope at a `reg;` is copied into a register named
`s<stage>_<value>`, one `always @(posedge clk)` block each, carrying the `reg;` line in its `src`:

```verilog
reg[31:0] \s1_address ;   reg[31:0] \s1_end ;
reg[31:0] \s2_address ;   reg \s2_inside ;
assign \inside = \s1_address < 4096;    // stage 1 reads only s1_*
```

Three consequences:

- **The boundaries are named.** `s1_*` → `s2_*` is a crossing you can ask the fitter about:
  `set_max_delay -from [get_registers *s1_*] -to [get_registers *s2_*]`. A hand-rolled `reg state`
  machine has no such names, which is why per-stage slack budgets were impossible to write here.
- **Everything in scope is copied at every boundary**, used or not — a port that is read in one
  stage still gets an `s3_` register. The synthesiser drops the dead ones, but the netlist carries
  them until it does.
- **A wrong depth is a compile error**, not a surprise in the fit: `inst(3)` on a `pipeline(2)`.

Shorthand and cross-stage references: `reg*4;` for four boundaries, `stage(-1).a` and
`stage(+1).x` to read another stage, and `stage.valid` / `stage.ready` for ready/valid signalling
("dynamic pipelines" in the changelog) — which is the shape of a bus handshake.

`riscv/src/core.spade` predates all of it: one `reg state`, one combinational `next_state`, and
every other stage boundary a plain `reg` the synthesiser may move. That is why the timing report
and the source disagree about where the stages are.

## Quartus, measured

*Fitting, timing and the Tcl that answers "why is this slow" are in the `quartus` skill. The
entries here are the ones that change how Spade is written.*

- **`make bitstream` used to fit a stale netlist.** `soc bitstream` runs `board/quartus.sh` alone,
  which compiles whatever `generated/spade.sv` is lying there. Two experiments came back
  byte-identical, to three decimals, before anyone checked. `quartus.sh` now runs `board/build.sh`
  first — a fit is only about the source if the source was built.
- **A `reg` in the source is not a stage boundary in the silicon.** Retiming ON measured better
  than OFF (−6.6 vs −10.4 ns), but it re-forms the cone the source split. `PRESERVE_REGISTER` pins
  one boundary; it does nothing if the critical path does not cross that register — check where the
  path starts before pinning anything.
- **The critical path names itself if you read the start node.** Two attempts to pin a stage
  measured exactly nothing because the path never crossed the register being pinned: the report's
  *from* was the decoder, not the pipeline register. Read `from` before constraining anything.
- **A pipeline register has to carry the operands, not just the value.** `act` registered the
  address and left the access kind and size coming from the decoder, so the protection file's
  comparison cone still started at the instruction register and ran to the write enable.
  Registering all three: worst slack −6.8 → −3.3 ns, 15 → 11 logic levels.
- **`.qsf` cannot name a path outside the project directory.** Quartus stops reading its file list
  at that assignment and reports `Top-level design entity "ap_core" is undefined`.
- **M10K inference needs a registered read, and that register must not have a reset.**
- Probing a fit: `quartus_sta -t script.tcl`, then `get_registers` / `get_node_info` /
  `get_timing_paths`. Tcl substitutes `[...]` and splits on `|` — brace every node name or it
  quietly queries something else.
- The arrival table names nodes two ways in one table: `core_top:ic|…|core:sp_core_0|…` gives the
  entity, `ic|spade_machine_inst|sp_core_0|…` does not.
- The generated Verilog carries `(* src = "src/core.spade:202,14" *)` above every declaration, and
  the fitter keeps it — that is `soc map path`'s `source` column, and what *Locate in RTL* reads.

## In the testbench, not the language

- **`array[i][3:0]` on an unpacked array of parameters is silently zero in iverilog.** A bench that
  part-selects a vector element gets zeros, every case takes the first arm, and the results look
  like a broken module. Emit the column at its own width (`localparam [3:0] OP [...]`) or a
  `reg`, rather than part-selecting.
- **A trailing comma in an unpacked `'{...}` literal is a syntax error.** Build the list by
  joining, so the comma belongs to the separator and not to the last element.

## Block RAM

`std::mem` is the only memory primitive; there is no `mem` keyword.

```spade
use std::mem::clocked_memory;
use std::mem::read_memory;

let words: Memory<uint<32>, 4096> = inst clocked_memory(clk, [(write, addr, data)]);
reg(clk) rdata: uint<32> = inst read_memory(words, addr);   // read_memory is async; register it
```

- Whole values only — a write port cannot strobe bytes of `D`.
- For byte-enabled RAM use one lane per byte (`Memory<uint<8>, N>` each) with its own write
  enable. That is how `riscv/src/machine/bram.spade` avoids read-modify-write.
- `dp_bram<W, D, C>` wraps this as `(WritePort, ReadPort)` with a registered read.
- Memory contents start undefined — a testbench reading an unwritten word sees `x`.

## iverilog testbench traps

- `byte` is a SystemVerilog keyword — never name a task argument `byte`.
- ANSI-style task ports want `task automatic name(input ...);`.
- `32'd("H")` is not a literal; use `32'h48`.
- Device outputs are one packed struct: first field is the **most significant** bits.
  `DeviceOut { ready, rdata, irq, tx: Option<uint<8>>, halt: Option<uint<8>> }` is 52 bits —
  ready `[51]`, rdata `[50:19]`, irq `[18]`, tx tag `[17]` payload `[16:9]`, halt `[8:0]`.
- A combinational ack is only valid on the cycle the request is asserted; capture it in an
  `always @(posedge clk)` block, not after the transaction task returns.
- Registered devices (bram, mailbox) ack one cycle later: sample at `@(posedge clk); #1;`.

## Modules, externs and vendor Verilog (learned wiring picorv32)

- **Cross-module paths are absolute from the project name.** From `machine.spade`, refer to a
  sibling as `use pocket_spade::machine;` — `crate::`, `super::` are not accepted. The root is
  whatever `name` says in `swim.toml`.
- **Any directory under `src/` becomes a module** and then demands `src/<dir>/main.spade`.
  Keep Verilog shims outside it: `riscv/hdl/*.v`, listed in `swim.toml` as
  `verilog.sources = ["hdl/x.v", "vendor/.../x.v"]`.
- **Extern port names get suffixed.** An `extern entity` port `mem_ready` instantiates as
  `.mem_ready_i(...)`; an `inv` output `trap` as `.trap_o(...)`. Name the Verilog module's
  ports that way or elaboration fails with `port 'mem_ready_i' is not a port of ...`.
- **Extern outputs come back through mutable wires**, not a struct return:
  `let trap = inst ports::new_mut_wire();` → pass it to the `inv` port → `inst
  ports::read_mut_wire(trap)`. `decl x;` is only a *forward* declaration; it must still be
  defined by a `let` or `reg`.
- **`inst` takes positional arguments.** For named arguments the callee needs the `$` suffix
  (`inst foo$(a: 1, b: 2)`).

## Packed structs in a testbench

- A Spade struct's Verilog port is **one packed vector, fields most significant first** — the
  declaration order is the bit order, and an `Option<T>` is a tag bit plus `T`.
- So `SocOut { tx: Option<uint<8>>, halt: Option<uint<8>>, trap: bool }` is 19 bits:
  `tx` tag `[18]` payload `[17:10]`, `halt` tag `[9]` payload `[8:1]`, `trap` `[0]`.
- Getting this off by one bit is silent: the bench reads a payload bit as a tag and sees
  nothing at all. Two sessions lost time to it — write the offsets down in the bench and
  prefer a generated header (`riscv/bench/device_io.vh`) over mental arithmetic.
- Debugging recipe: add the signals you need to the entity's output struct, rebuild, and slice
  them by the rule above. That is how the "CPU never ran" turned out to be a mis-sliced bench.
