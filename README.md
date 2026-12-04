# crawdad

An Analogue Pocket openFPGA core in [Spade](https://spade-lang.org), built on Analogue's
`open-fpga/core-template` — and the computer that grew inside it.

Named for a hybrid: the kernel is Rust, whose mascot is a crab; the hardware is Spade, whose
name is a fish; a crawdad is both at once.

It boots. `make vsim` runs the kernel on the machine and prints `Hi`. The CPU is ours —
`riscv/src/core.spade`, a five-phase RV32I with Zicsr, the standard trap model and a PMP — and the
kernel is `no_std` Rust against a HAL the SoC fills at compile time. Nothing below the kernel is
borrowed: the core, the bus, the devices, the toolchain glue and the build are all in this tree,
and the things that are borrowed are called out by name.

The instruction set is not written here at all. It is generated from the
[RISC-V unified database](https://github.com/riscv/riscv-unified-db) — decoder, encoder,
disassembly, mnemonics and documentation — and what remains hand-written is what an instruction
*does*, one three-line body each. See [the instruction algebra](#the-instruction-algebra).

```
riscv/src/main.spade
  -> swim build -> riscv/build/spade.sv
    -> board/pocket/src/fpga/generated/spade.sv
      -> Quartus (Cyclone V) -> ap_core.sof -> .rbf -> .rbf_r
        -> board/pocket/output/bitstream.rbf_r -> SD card
```

## The map

One machine, four zooms, every pane generated from the same table —
[docs/14-zoom.html](https://packysauce.github.io/crawdad/14-zoom.html) draws them all: the address
space, a region's registers, one register's words, and the packed reply every device sends back.
The point is that the address in the first is the same value as the offset in the second and the
bit range in the fourth.

Different renderers, one value:

| renderer | what it shows | where |
|---|---|---|
| HTML/SVG, generated | all four zooms | [docs/14-zoom.html](https://packysauce.github.io/crawdad/14-zoom.html) |
| markdown, generated | the manual, from the source it quotes | [the CPU manual](https://packysauce.github.io/crawdad/CPU.html) |
| JSON, generated | the same rows for a webview | `soc --json` |
| text, live | the same rows for a terminal | `soc report --text` |
| gpui, live | zoom 1, with the plan and the console | [`make ui`](#run-it) |
| PNG, headless | zoom 1 as pixels, asserted to have drawn | [docs/images/machine-view.png](docs/images/machine-view.png) |

<!-- Rendered by `make ui`'s headless screenshot test: no window, the real text system and the
     real renderer, so this is proof the paint pass ran rather than a promise that layout worked. -->
![the machine view, rendered headlessly](docs/images/machine-view.png)

## Layout

## Finding your way

New here? [**FIND.md**](FIND.md) maps questions to paths — "where is an instruction implemented",
"where is the CPU", "where is the memory map", "what does the gate prove". Every directory with more
than a couple of files also has its own README saying what it is and what is next to it.

Two algebras, and the things that read them.

An **instruction** is a Rust type generated from the RISC-V unified database, and running one is a
three-line sentence over the machine's verbs. A **machine** is const data — regions, registers,
IRQs, clocks, ports — and every artefact below is a view of one of the two. Nothing else in the
tree is a third source of truth.

| path | what |
|---|---|
| `riscv/` | **the SoC** — Spade RTL including the CPU, the ISA crate, the generator, and every testbench |
| `board/` | **the Pocket** — APF seam, Quartus project, core JSONs, whole-core sim, bitstream scripts |
| `os/` | **crawdad OS** — the kernel, and the HAL seam the SoC fills |
| `docs/` | explainers and project notes; the reference pages are generated |
| `sim/` | everything that reads the machine from outside: the window, the debugger, the site |

Inside them:

| path | what |
|---|---|
| `riscv/src/main.spade` | the actual hardware design |
| `riscv/soc/` | the SoC as a Rust type — memory map, registers, IRQs, clocks, ports as associated consts — plus the wiring the kernel consumes and the views it generates |
| `riscv/soc/src/machine.rs` | the machine algebra: one const table, validated at compile time (overlaps, sizes, alignment, port widths) |
| `riscv/soc/src/consts.rs` | generated: the same table as constants, which the kernel links against (`soc::CONSOLE_BASE`) |
| `os/hal/` | the seam between kernel and machine: the slots a machine fills and the platform it seals |
| `riscv/src/core.spade` | the CPU datapath: five phases, the CSR file, trap entry, an RVFI port; diffed against `riscv/isa` |
| `riscv/isa/build.rs` | the instruction algebra: reads the database, emits the types, the decoder, the encoder, the mnemonics and the gap |
| `riscv/isa/spec/fetch.sh` | downloads the whole database at a pinned commit into `spec/udb/` (ignored by git) |
| `riscv/isa/src/execution.rs` | the machine as an instruction sees it: `Core`'s verbs, `Instruction`, `Outcome` |
| `riscv/isa/src/microcode/` | what no specification states: one `impl Instruction` each, 439 lines for the lot |
| `riscv/isa/src/pmp.rs` | the protection file, its matcher, and the decisions a load, a store and a fetch ask for |
| `riscv/bench/` | generated vectors: the same constants the benches include, so a bench cannot describe a wire the machine lacks |
| `riscv/verify/` | the benches, the static checks, and the random harness |
| `riscv/swim.toml` | Spade build config. `verilog.sources` is empty: the machine is Spade |
| `sim/ui/` | the gpui window: machine view, report, console — standalone, so `make verify` does not pay for gpui |
| `sim/vscode/` | the debugger extension: tree views, preview pages, trace, an inline DAP |
| `sim/dap/` | the debug adapter itself, and the machine model the extension steps |
| `sim/napi`, `sim/web` | the same model behind a Node binding and a WebAssembly one |
| `riscv/soc-macros/` | `#[device]`: a region's register block from one declaration |
| `.devcontainer/` | one container that builds and tests everything above the bitstream |
| `board/pocket/` | Analogue `open-fpga/core-template` @ `da3a021` (core JSONs, APF framework, Quartus project) |
| `board/sim/` | whole-core simulation: APF + `core_top` + the Spade blocks |
| `board/build.sh` | `swim build` + copy generated Verilog into the Quartus project |
| `board/quartus.sh` | Quartus in an amd64 container, then `.sof` -> `.rbf` -> `bitstream.rbf_r` |
| `board/package.sh` | assemble the SD card folder and zip it |
| `riscv/soc/src/text.rs` | the host tools: `sanitize` (Spade's escaped identifiers, flattened for Quartus 22.1), `hoist` and `pads` (vendor RTL, made palatable to iverilog), `ppm2png` |
| `riscv/soc/src/tasks.rs` | every job, in one list — `make` is a shim onto it and `soc help` prints it |

## Maps

`soc map` draws the shapes a table cannot show, in text — the surface that is always there.

```
$ make map                      # the address space, with the holes named
pocket address space

  0x00000000-0x00001fff      8 KiB  ram   memory           bram::bram
  0x00002000-0x00003fff      8 KiB  ram   framebuffer      framebuffer::framebuffer
  0x00004000-0x00005fff      8 KiB  ram   dataram          dataram::dataram
  ·       2 GiB unclaimed
  0x80000000-0x80000fff      4 KiB  mmio  console          console::console
  …

$ cargo soc map opcodes         # what the decoder has to tell apart, and what is free
$ cargo soc map isa             # a bar per extension: defined, executed
$ cargo soc map area              # what a top costs in cells, from yosys (four seconds)
pocket, synthesised by yosys

  cell            count
  flip-flops     398802
  logic cells    473684
  muxes          296820

  398802 flip-flops, 3 cell kinds
  memories are counted as flip-flops here; `map memory --fit <dir>` is what Quartus built

$ cargo soc map fit --fit board/pocket/src/fpga/output_files
fit — apf_top on 5CEBA4F23C8

  Logic utilization (in ALMs)  7,586 / 18,480 ( 41 % )
  Total registers              2762
  Total block memory bits      207,360 / 3,153,920 ( 7 % )
  Total RAM Blocks             29 / 308 ( 9 % )

  ALMs needed
  apf_top                        ████████████████████████████    7585.5
    core_top                       ███████████████████████████     7394.6
      core_bridge_cmd                █                                149.6
      pocket                         ██████████████████████████      7091.7
        bus                            █                                289.5
        core                           █████████████████████████       6802.1
          exec                           █                                368.3
          matcher                        █████████████████               4632.4
            pmp_match_check                █████████████████               4632.4
              pmp_match_overlaps ×16         ████                            1021.3
              pmp_match_region                                                130.9
  …

$ cargo soc map memory --fit board/pocket/src/fpga/output_files
memory

  6 memories — 202.5 KiB of block memory in 29 M10K

  memory                                 mode                depth  width       bits   M10K  lanes
  core_bridge_cmd|mf_datatable           True Dual Port        256     32       8192      2  1
  bus|bram                               Simple Dual Port     2048      8      65536      8  4
  bus|dataram                            Simple Dual Port     2048      8      65536      8  4
  bus|framebuffer                        Simple Dual Port     2048      8      65536      8  4
  bus|mailbox                            Simple Dual Port       16     32        512      1  1
  pocket|core                            Simple Dual Port       32     32       2048      2  2

$ cargo soc map timing --fit board/pocket/src/fpga/output_files
timing

  clock                                          period   required       fmax   setup    hold  of the cycle
  bridge_spiclk                                  13.468  74.25 MHz 340.14 MHz  10.528   0.550  █████···············  22%
  clk_74a                                        13.468  74.25 MHz  49.71 MHz  -6.647   0.452  ████████████████████ 149%
  clk_74b                                        13.468  74.25 MHz          -       -       -  ···················· no paths
  …l_i|general[0].gpll~FRACTIONAL_PLL|vcoph[0]    1.660 602.41 MHz          -       -       -  ···················· no paths
  …i|general[0].gpll~PLL_OUTPUT_COUNTER|divclk   81.359  12.29 MHz 137.59 MHz  74.091   0.589  ██··················   9%

  worst setup slack -6.647 ns on clk_74a — the design does not close

$ cargo soc map path --fit board/pocket/src/fpga/output_files
path

  20 setup paths, worst -6.647 ns

path #1 — clk_74a → clk_74a, 13 logic levels
  from    core_top›pocket›core›instr[12]
  to      core_top›bus›dataram›ram_block1a0~porta_we_reg
  24.768 ns arrival · 18.121 ns required · -6.647 ns slack

  where the time goes
    data, routing       11.089 ns    45%  ███████████·············
    data, logic          9.507 ns    38%  █████████···············
    the clock path       4.172 ns    17%  ████····················

  time    incr    site                   element                                      source
    4.169   0.661 FF_X26_Y15_N31         core_top›core›decode›_e_12396[1]~10_OTERM145 src/soc/decode.spade:110,12
    5.005   0.836 LABCELL_X26_Y14_N36    core›decode›_e_12396[1]~11_RTM0146›dataf     src/soc/decode.spade:110,12
    6.316   0.420 LABCELL_X25_Y14_N48    core›decode›_e_12285[1]~16›dataf             src/soc/decode.spade:86,5
    6.721   0.298 LABCELL_X25_Y14_N54    core›Decoder6~0›datac
    8.748   1.452 LABCELL_X26_Y22_N30    core›wrapping_add›Add0~93›dataa
  …

  8 logic sites, X23–X35, Y23–Y33
  across the fabric: 29,33 → 29,32 → 28,25 → 35,23 → 34,25 → 28,27 → 24,27 → 23,30
```

The last column is the Spade line each element came from. The compiler writes
`(* src = "src/core.spade:202,14" *)` above every declaration and the fitter keeps the attribute —
it is what *Locate in RTL* reads — so ten of the thirty-four elements name a line to go and read.
The rest are names the fitter invented: `Add0~93` is a carry chain, `Decoder6~0` a decoder, and
neither was ever in the source.

$ cargo soc map compare --before riscv/build/before --fit board/pocket/src/fpga/output_files
compare

  resource                               before        now     change
  ALMs                                    7,586      7,192       -394
  registers                               2,762      3,446       +684
  RAM blocks                                 29         29          –
  memory bits                           207,360    207,360          –

  clock slack (ns)                       before        now     change
  clk_74a                               -10.193     -6.647     +3.546

  the worst path                         before        now     change
  logic levels                               15         13         -2
  arrival ns                             27.383     24.768     -2.615
    of it routing                        15.285     11.089     -4.196
    of it logic                           7.915      9.507     +1.592
  slack ns                              -10.193     -6.647     +3.546
```

A change to the machine is never one number moving. `map compare` keeps the previous run's reports
and prints the pairs that matter — registers up, routing down, the bottleneck moved — because that
is what a timing-closure loop actually looks like.

`make` takes targets, not arguments, so the variants are `cargo soc map <what>`.

The first three come from the table and the decoder, so they cannot drift. The last three read the
fitter's reports — external data, parsed by shape — and each says which design it measured rather
than pretending the numbers are the core's.

The four Quartus views are one directory and one report each: `fit` is what the design cost,
`memory` is what the memories became (a memory missing from that list was not inferred at all, and
is hiding as registers), `timing` is how much of each clock's period the design actually uses, and
`path` is the worst line through the netlist, cell by cell and site by site. `compare` puts two
runs side by side, which is the only way to see whether a change helped. Today's answer to the
third is that it does not close: the core reaches 42 MHz on this part, and `clk_74a` asks for 74.25.
The fourth says why, and it is mostly routing — 56% of the arrival time — with the signal crossing
fifteen columns of fabric and doubling back.

## Run it

### 🌐 GitHub Pages

The Pages workflow publishes a learning guide, a reference library, and an instruction lab.
Start in the lab to step through the kernel and see the PC, registers, trace and console change;
its expanded controls also offer address breakpoints, register edits, memory reads and the live
SoC report. The library collects the generated views alongside diagrams and project notes.
The workflow regenerates the docs and scheduler timeline on every push to `main`.
The kernel is built during publication and runs locally in WebAssembly on the ISA simulator;
this is not the cycle-accurate RTL simulation.

In repository settings, set **Pages → Build and deployment → Source** to **GitHub Actions**.
To build the same site locally:

```sh
rustup target add wasm32-unknown-unknown
npm ci --prefix sim/vscode
make kernel machine report spans
cargo build --locked --release --target wasm32-unknown-unknown --manifest-path sim/web/Cargo.toml
node sim/vscode/scripts/build-site.mts
node sim/vscode/scripts/site-check.mts
```

Serve `riscv/build/site/` over HTTP. The existing VS Code extension uses native Node bindings
and subprocesses, so the static site does not embed VS Code or build edited kernels. A browser
version of the editor would need a web extension and browser-compatible replacements for those
host APIs.

Pull requests also capture desktop and narrow-screen previews in the `field-guide-preview`
Actions artifact. To capture them locally after building the site, run
`CHROME=/path/to/chrome node sim/vscode/scripts/site-preview.mjs`.

```sh
make            # every job, one line each — the list lives in `soc`, not in the Makefile
make verify     # the whole gate: kernel, unit tests, every bench, the core, random programs, lint
cargo soc verify alu  # only the steps whose tag matches (make takes targets, not arguments)
make random     # constrained-random programs against the simulator (SEEDS=, OPS=)
make vsim       # the machine as a C++ model: runs the kernel in milliseconds
make sim        # the whole SoC in iverilog: APF, video, SDRAM, a captured frame
make targets    # each machine's rustc target, checked against the ISA it declares
make roadmap    # what the instruction database defines and this machine does not
make bitstream  # Quartus -> .sof -> .rbf -> bitstream.rbf_r (container on macOS)
make pkg        # the SD-card zip
make spec       # download the instruction database (every target does this first)
```

`cargo soc <task>` is the same thing without make (see [.cargo/config.toml](.cargo/config.toml)), and
`cargo soc verify --list` prints every step in the gate — no count is written down here to go stale.
The jobs live in [`riscv/soc/src/tasks.rs`](riscv/soc/src/tasks.rs) — the generator, the gate, the
builds and the sims — because a second entry point is a second place for the list to drift. The
Makefile is a shim: every target is one line onto `soc`. The scripts a task shells out to
(`board/quartus.sh`, `riscv/vsim/run.sh`) still run on their own.

`cargo soc verify` keeps going after a failure and writes one log per step to
`riscv/build/verify/`, so one run says everything that is broken rather than the first thing.

`make verify` is the one that matters, and
[docs/12-gates.html](https://packysauce.github.io/crawdad/12-gates.html) says what each gate proves
*and what it cannot see*. A bench that only printed `FAIL` was a bench the build could not see;
they abort now, so a red bench is a red build.

On a machine with nothing installed:

```sh
docker run --rm -v "$PWD:/workspace" -w /workspace crawdad-dev bash -lc "make verify"
```

built with `docker build -f .devcontainer/Dockerfile -t crawdad-dev .` — or open the folder in VS
Code and let the devcontainer do it.

### The instruction algebra

`riscv/isa/build.rs` reads the [RISC-V unified database](https://github.com/riscv/riscv-unified-db)
and writes the instruction layer: a struct per instruction carrying its operands, the `Instr` enum,
the decode, the encode, the disassembly, the mnemonics and the prose a hover shows. None of it is
typed twice, and `make spec` is the only setup it needs.

What is left in `riscv/isa/src` is the part no specification states — `microcode/`, 439 lines over
`Core`'s verbs, where the whole of `addi` is `core.put(self.rd, core.alu(...))`. Decoding is
mechanical and generated; execution is a decision about the machine, so it is written down.

The database is fetched **whole** — all 69 extensions, not only this core's — because the
difference is the roadmap. `make roadmap` prints it by extension, a word the decoder cannot place
traps as `NotImplemented(0x0000200f, "cbo.zero")` rather than "illegal", and
[the manual](https://packysauce.github.io/crawdad/CPU.html) carries the same table computed at
build time.

The SoC is a type in `riscv/soc/src/machine.rs` — `struct Pocket`, implementing a `Machine`
trait of associated consts (what is cast) and a `Board` one (where it landed), each entry built by
a `const fn`. It is all checked at
compile time: a region that overlaps, a size that is not a power of two, or a base that is
not aligned does not build. `make machine` writes the generated views — the Spade bus and devices,
the ISA decoder and its vectors, the kernel's constants, the manual, and the pages — and
`make check` fails if a view that lives in git is stale, so an address is written once. The pages
are a build output: the [published site](https://packysauce.github.io/crawdad/) regenerates them on
every push.

The same table is also a program, twice over. In Rust, `Pocket::init` binds each region to
the device that needs it and `soc::READY` is that wiring sealed at compile time by
`os/hal`; a machine that forgets the console does not build. In Spade, the table generates
the bus itself — decode, one instance per device, and the mux — and requires a device file
for every region, so a region can be neither unwired nor unanswered. `docs/generated/09-machine.html`
is the same table drawn as a block diagram.

Four more pages are generated rather than written beside it:
[docs/12-gates.html](https://packysauce.github.io/crawdad/12-gates.html) is every gate with what it
proves and what it cannot see,
[docs/13-traps.html](https://packysauce.github.io/crawdad/13-traps.html) is the trap path — seven
causes, one frame, the cause numbers checked against `isa::Trap` by a test —
[docs/14-zoom.html](https://packysauce.github.io/crawdad/14-zoom.html) is the same machine at four
zooms, and [docs/11-progress.html](https://packysauce.github.io/crawdad/11-progress.html) reads the
plan out of the repository itself.

If you would rather not install anything: the container has all of it (below). On a host:
`cargo install --git https://gitlab.com/spade-lang/swim`, then `swim install-tools` (iverilog,
verilator, yosys, sby and four solvers come with it), plus `pip install pf-dev-tools` for
`pf reverse`. `board/quartus.sh` looks for `pf` on PATH, then at `~/.venvs/pf/bin/pf`.

## What the seam looks like

`board/pocket/src/fpga/core/core_top.v` no longer contains the timing block; it instantiates the
generated module and unpacks it:

```verilog
video spade_video_inst (
    .clk_i     ( clk_core_12288 ),   // 12.288 MHz pixel clock
    .rst_i     ( ~reset_n ),         // Spade resets are synchronous, active high
    .output__  ( spade_video )       // { r[7:0], g[7:0], b[7:0], de, vs, hs }
);
```

## Simulation

`make sim` (which runs `board/sim/run_pocket.sh`) boots the whole thing in iverilog — APF framework, `core_top`, the Spade
video generator and the SDRAM controller — captures a frame and writes `board/sim/frame.png`. About
25 s for three frames.

```
framework out of reset at 441326000
--- video: 3 frames, 76800 pixels captured
--- dram: 1 MRS, 4858 refresh, 0 activate, 2485508 nop
RESULT: PASS - video frames captured, SDRAM initialised and refreshing
```

Three things make this work without hardware:

- `board/sim/quartus_stubs.v` — behavioural stand-ins for `altera_pll`, `altsyncram`,
  `altddio_bidir` and `altddio_out`. Not vendor models, no timing meaning.
- `soc hoist` — Quartus accepts signals used before they are declared, iverilog does not, so patched
  copies are generated under `board/sim/build/` instead of editing vendor RTL.
- `force top.ic.reset_n` — the core's reset is released by a host command over the bridge, and
  there is no host in a testbench, so the harness asserts it directly.

The first run of this caught a real bug: `core_top.v` unpacked only the red byte of the
packed `{r,g,b,de,vs,hs}` word, so the Pocket would have shown a blue screen. It is exactly
the kind of mistake that survives four frames of cycle-accurate unit testing because the unit
test never looked at the whole picture.

## Verification

`make verify` is a live pass/fail dump: one line per gate as it finishes, the verdict on the same
line, and the instruction coverage at the end. Nothing waits for the run to be over.

```
[ 1/22] kernel — the image the bram is loaded with                 PASS    0.1s
…
[19/22] soc — the machine runs its first program                   PASS   27.7s
[22/22] decode — the bus decode at every boundary                  PASS    0.5s

22 steps in 51s: all passed; logs in riscv/build/verify

isa: 197 of 1397 instructions executed (1321 mnemonics assemble, 1124 trap by name)
```

A failure keeps its line, prints the log path, and shows the last twelve lines there rather than
the first twelve — the tail is where a bench says what it wanted.

[docs/12-gates.html](https://packysauce.github.io/crawdad/12-gates.html) is the matrix: thirteen
gates, what each proves, and what each is blind to. The shape of it:

- **Static** — verilator's full warning set and yosys's synthesis view on the generated Verilog. No
  width mismatch, no inferred latch, no multiple driver, no combinational loop.
- **The tables against the RTL** — the rendered decoder, ALU and execution slice agree with
  `riscv/isa` on every row, and on corner cases stated from the manual rather than computed.
- **The core against the simulator** — one program through the whole machine (fetch, register file,
  memory, CSR file, traps) ends with the register file and memory `riscv/isa` predicts, and reports
  one retirement per instruction.
- **Random programs** — `make random` generates programs from the families the machine implements,
  runs each through both models, and compares 32 registers, 16 memory words and the retirement
  count. `SEEDS=512 OPS=64` is about thirty thousand instructions.
- **The machine end to end** — the first program runs on the SoC bench, in the Verilated model, and
  in the whole-core APF simulation.

That is where the bugs came from. The random harness found `div` being *silently retired* (the
table has `M`, the generated executor does not implement it, and `rd` was left untouched — now it
traps) and `mtvec` masking its own mode bits on write. Chasing RVFI's `pc_rdata` found that loads
and stores reported the *next* instruction's address, which was the trap frame's `mepc` too.

### The video gate, in detail

`riscv/verify/run.sh` runs 4 frames (614,401 cycles, 844,800 checks) against a replica of the
template's original timing block:

- `de` / `vs` / `hs` identical to the original Verilog on every cycle
- every active line exactly 320 px, frame exactly 512 x 400 = 204,800 cycles (60 Hz)
- `g == visible y`; `r == vis_x + phase`; `b == vis_x + vis_y + phase`, where `phase` is
  constant within a frame and advances by exactly 1 per frame

Yosys also synthesises `video` to 55 flip-flops / 475 cells, so the generated Verilog is
real synthesizable RTL, not just simulatable.

## Quartus notes

- Quartus doesn't run on macOS at all: `board/quartus.sh` uses
  `didiermalenfant/quartus:22.1-apple-silicon` under `--platform linux/amd64`.
  In Docker Desktop enable *Virtualization framework* and *Rosetta for x86/amd64 emulation*.
- Device is `5CEBA4F23C8` (Cyclone V), taken from the template's `ap_core.qsf`.
- Full compile is ~80 s under Rosetta, 0 errors. The fit and timing numbers live in the report
  the build writes, not in this file: the carrier's top does not instantiate the machine yet.
- **Spade's escaped identifiers break Quartus**: it emits modules named
  `\core::ops::impl#76::wrapping_add[1539]`, and Quartus truncates the name at the `#`,
  producing "instantiates undefined entity core" errors. `soc sanitize` rewrites every escaped
  identifier to a plain `sp_*` name in both definitions and references; `board/build.sh` always
  runs it. Simulation still passes after sanitising.
- Spade emits `(* src = ... *)` attributes Quartus ignores (warning 10335, harmless).
- The Pocket needs the bitstream bit-reversed — that's the `pf reverse` step producing
  `bitstream.rbf_r`.

## Licence

`LICENSE` is the [PolyForm Noncommercial License 1.0.0](https://polyformproject.org/licenses/noncommercial/1.0.0).
Hobby projects, study, universities, charities, public research and government use it freely,
whatever their funding; so does anyone evaluating it privately. Commercial use needs a licence —
see `LICENSE-COMMERCIAL.md` for the tiers, which include a small-business rate and a discount for
contributors.

Not OSI open source, and deliberately so: the noncommercial field-of-use restriction is the point.
The Spade toolchain that compiles `riscv/src` is vendored and keeps its own terms: EUPL-1.2 (the
generated Verilog is output, not a derivative of the compiler). Nothing else is vendored — the CPU
used to be, and now it is `riscv/src/core.spade`.

## Installing on the Pocket

`./board/package.sh` produces `Packy.SpadeTest_0.1.0_<date>.zip` at the repo root. Unzip it at the root of the
Pocket's SD card; it lays out exactly what the Pocket expects:

```
Cores/Packy.SpadeTest/{core.json,video.json,bitstream.rbf_r,icon.bin,...}
Platforms/ex_platform.json
Platforms/_images/ex_platform.bin
```

The core shows up under the "Example Cores" platform. To rename it, change
`metadata.author` / `metadata.shortname` in `board/pocket/core.json` **and** `NAME` in
`board/package.sh` — the folder name has to match `<Author>.<Shortname>`.

