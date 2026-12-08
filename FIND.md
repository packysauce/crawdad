# Find it

A map for the question you already have. Every row is a path and the reason it is that path; if a
row is wrong, the map is the bug.

## The two algebras

Everything in this repository is a view of one of two tables. Knowing which one you want is most of
the wayfinding.

| I want | go to |
|---|---|
| **what has already been tried and what it measured** | [`docs/JOURNAL.md`](docs/JOURNAL.md) — every fit this project has spent, with numbers; read it before starting a slice |
| **what an instruction means** — the body that runs when `addi` executes | [`riscv/isa/src/microcode/`](riscv/isa/src/microcode) — one `impl Instruction` per instruction, ~440 lines in total. `i.rs` is the integer set, `a.rs` the atomics, `zicsr.rs` the CSR ops, `value.rs` the twenty-seven that share one body |
| **the verbs those bodies speak** — `word`, `put`, `store`, `jump`, `csr_update` | [`riscv/isa/src/execution.rs`](riscv/isa/src/execution.rs) — `Core`, the capability surface an instruction is given, and the rule each verb carries once |
| **the instruction table itself** — opcodes, masks, mnemonics, docstrings | [`riscv/isa/build.rs`](riscv/isa/build.rs) reads the downloaded database and emits them; [`riscv/isa/build/inst.rs`](riscv/isa/build/inst.rs) is the emission half |
| **what the machine *is*** — regions, registers, IRQs, clocks, ports | [`riscv/soc/src/machine.rs`](riscv/soc/src/machine.rs) — one const table, validated at compile time |
| **what the machine *is*, as the kernel sees it** | [`riscv/soc/src/consts.rs`](riscv/soc/src/consts.rs) (generated addresses) and [`riscv/soc/src/wire.rs`](riscv/soc/src/wire.rs) (the HAL wiring, sealed at compile time) |

## The hardware

| I want | go to |
|---|---|
| **the CPU** — five phases, the register file, CSRs, trap entry | [`riscv/src/core.spade`](riscv/src/core.spade); its phase alphabet and its transition are rendered from [`typestate::RULES`](riscv/soc/src/typestate.rs) by [`views/core_phase.rs`](riscv/soc/src/views/core_phase.rs), its CSR addresses from [`isa::Csr`](riscv/isa/src/lib.rs) by [`views/core_csr.rs`](riscv/soc/src/views/core_csr.rs), and its `mcause` codes from [`isa::CAUSES`](riscv/isa/src/lib.rs) by [`views/core_cause.rs`](riscv/soc/src/views/core_cause.rs) |
| **the machine** — the core wired to the bus | [`riscv/src/machine.spade`](riscv/src/machine.spade) |
| **the devices** | hand-written: `console`, `timer`, `exit`, `mailbox`, `sdram` in [`riscv/src/soc/`](riscv/src/soc); rendered: `decode`, `exec`, `alu`, `core_phase`, `core_csr`, `core_cause`, the bus and the memories arrive there as **symlinks** from [`riscv/build/generated/`](riscv/build/generated) |
| **the video generator** | [`riscv/src/main.spade`](riscv/src/main.spade) |
| **the PMP** — the matcher and its register bank; `CRAWDAD_WITHOUT=pmp` renders a core without it |  [`riscv/src/pmp_match.spade`](riscv/src/pmp_match.spade), [`riscv/src/pmp_bank.spade`](riscv/src/pmp_bank.spade) |
| **the generated decoder and execution slice** | [`riscv/soc/src/views/isa.rs`](riscv/soc/src/views/isa.rs) and [`riscv/soc/src/views/exec.rs`](riscv/soc/src/views/exec.rs) render them |

## The generator

`riscv/soc/` is a Rust crate that is two things: the machine table a kernel links against, and the
host program that turns it into RTL, constants and documentation.

| I want | go to |
|---|---|
| **the views** — every file `make machine` writes | [`riscv/soc/src/views/`](riscv/soc/src/views) and the registry in [`mod.rs`](riscv/soc/src/views/mod.rs) |
| **the jobs** — every `make` target, in one list | [`riscv/soc/src/tasks.rs`](riscv/soc/src/tasks.rs) |
| **the timeline** — what ran, as spans | `make spans` (the scheduler) or `soc spans --cpu` (the machine); the recorder is [`os/tracing-host`](os/tracing-host/src/lib.rs), the spans are the `#[instrument]` attributes on `Core`'s verbs and the generated `traced!` in [`execution.rs`](riscv/isa/src/execution.rs) |
| **the hardware's own timeline** — one record per retired instruction, in the same file `soc spans` reads | `vvp sim_random +RVFI_TRACE=<path>`; the bench writes it from `rvfi_valid` in [`tb_random.v`](riscv/verify/tb_random.v) |
| **the carrier's Verilog half** | [`riscv/soc/src/views/core_top.rs`](riscv/soc/src/views/core_top.rs) writes `board/pocket/src/fpga/generated/machine.vh` |
| **the figures** — bitfield, bus, wave, schematic, floorplan | [`riscv/soc/src/plot.rs`](riscv/soc/src/plot.rs), with interchange formats in [`interchange.rs`](riscv/soc/src/interchange.rs) |
| **the maps** — address space, opcode space, ISA coverage, cell area, and what Quartus made of it: fit, memory, timing, the critical path down to the device site, the path graph, every violated path grouped by shape, the cells that carry all of them, the cost of distance on the fabric, the phase graph those paths belong to, and `compare` for two runs side by side | `cargo soc map --help`; code in [`map.rs`](riscv/soc/src/map.rs), [`fit.rs`](riscv/soc/src/fit.rs), [`timing.rs`](riscv/soc/src/timing.rs), [`paths.rs`](riscv/soc/src/paths.rs), [`graph.rs`](riscv/soc/src/graph.rs), [`graph_page.rs`](riscv/soc/src/graph_page.rs), [`splat.rs`](riscv/soc/src/splat.rs), [`shapes.rs`](riscv/soc/src/shapes.rs), [`flow.rs`](riscv/soc/src/flow.rs), [`typestate.rs`](riscv/soc/src/typestate.rs) and [`closure.rs`](riscv/soc/src/closure.rs) |

## The system

| I want | go to |
|---|---|
| **the kernel** | [`os/kernel/src/main.rs`](os/kernel/src/main.rs) |
| **the HAL seam** — the slots a machine fills | [`os/hal/src/lib.rs`](os/hal/src/lib.rs), schedule in [`schedule.rs`](os/hal/src/schedule.rs), protection in [`protection.rs`](os/hal/src/protection.rs) |
| **the debugger** | [`sim/dap/src/lib.rs`](sim/dap/src/lib.rs) and the extension in [`sim/vscode/`](sim/vscode) |
| **the window** | [`sim/ui/`](sim/ui) |
| **the site** | [`sim/vscode/scripts/build-site.mts`](sim/vscode/scripts/build-site.mts) |
| **the Pocket's project** — Quartus files, constraints, the carrier's top | [`board/pocket/src/fpga/`](board/pocket/src/fpga) |

## Prove it

| I want | go to |
|---|---|
| **the gate, and what each step proves** | `make verify`, steps in [`riscv/soc/src/verify.rs`](riscv/soc/src/verify.rs) |
| **the benches** | [`riscv/verify/`](riscv/verify) — one script per gate, `run_*.sh` |
| **what is *not* implemented** | `make roadmap`; the list is generated in [`riscv/isa/build.rs`](riscv/isa/build.rs) from the whole instruction database |

## Three naming traps

- **`riscv/src/` is Spade; `riscv/isa/` and `riscv/soc/` are Rust.** The first is the hardware, the
  second is the model of the instruction set, the third is the model of the machine plus the
  generator. `riscv/src/soc/` is where Spade *finds* its modules: hand-written devices are files,
  generated ones are symlinks into `riscv/build/generated/`.
- **Generated files are not in the tree.** Rendered Spade, bench vectors and the kernel constants
  live under `riscv/build/generated/` or `riscv/soc/gen/`; what is in `src/` is what a person wrote.
- **`core` is the CPU; `machine` is the core plus the bus.** It used to be the other way round.
- **"microcode" is not `const fn`.** The bodies are `fn exec`, because they transact with a bus and
  a bus is not a compile-time thing. The `const fn`s are the encoding path: `encode`, `decode`,
  `expand` and the row constructors — they are the table being *read*, not the instruction being
  *run*.
