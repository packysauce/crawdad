# crawdad

An Analogue Pocket openFPGA core in [Spade](https://spade-lang.org), built on Analogue's
`open-fpga/core-template` — and the computer that grew inside it.

Named for a hybrid: the kernel is Rust, whose mascot is a crab; the hardware is Spade, whose
name is a fish; a crawdad is both at once.

It boots. `make vsim` runs the kernel on the machine and prints `Hi` at cycle 46. The CPU is ours —
`riscv/src/core.spade`, a five-phase RV32I with Zicsr and the standard trap model — and the kernel
is `no_std` Rust against a HAL the SoC fills at compile time. Nothing below the kernel is
borrowed: the core, the bus, the devices, the toolchain glue and the build are all in this tree,
and the things that are borrowed are called out by name.

```
riscv/src/main.spade
  -> swim build -> riscv/build/spade.sv
    -> board/pocket/src/fpga/spade/spade.sv
      -> Quartus (Cyclone V) -> ap_core.sof -> .rbf -> .rbf_r
        -> board/pocket/output/bitstream.rbf_r -> SD card
```

## The map

One machine, four zooms, every pane generated from the same table —
[docs/14-zoom.html](docs/14-zoom.html) draws them all: the address space, a region's registers, one
register's words, and the packed reply every device sends back. The point is that the address in
the first is the same value as the offset in the second and the bit range in the fourth.

Different renderers, one value:

| renderer | what it shows | where |
|---|---|---|
| HTML/SVG, generated | all four zooms | [docs/14-zoom.html](docs/14-zoom.html) |
| markdown, generated | the manual, from the source it quotes | [docs/CPU.md](docs/CPU.md) |
| JSON, generated | the same rows for a webview | `soc --json` |
| gpui, live | zoom 1, with the plan and the console | [`make ui`](#run-it) |
| PNG, headless | zoom 1 as pixels, asserted to have drawn | [docs/images/machine-view.png](docs/images/machine-view.png) |

<!-- Rendered by `make ui`'s headless screenshot test: no window, the real text system and the
     real renderer, so this is proof the paint pass ran rather than a promise that layout worked. -->
![the machine view, rendered headlessly](docs/images/machine-view.png)

## Layout

Three concepts at the root, plus the two directories that span all of them.

| path | what |
|---|---|
| `riscv/` | **the SoC** — Spade RTL including the CPU, the ISA crate, the generator, and every testbench |
| `board/` | **the Pocket** — APF seam, Quartus project, core JSONs, whole-core sim, bitstream scripts |
| `os/` | **crawdad OS** — the kernel, and the HAL seam the SoC fills |
| `docs/` | explainers, placement data, `PLAN.md`, `ROADMAP.md` |
| `tools/` | scripts that serve all three |

Inside them:

| path | what |
|---|---|
| `riscv/src/main.spade` | the actual hardware design |
| `riscv/soc/` | the SoC as a Rust type — memory map, registers, IRQs, clocks as associated consts — plus the wiring the kernel consumes and the views it generates |
| `os/hal/` | the seam between kernel and machine: the slots a machine fills and the platform it seals |
| `riscv/soc/src/consts.rs` | generated: the same table as constants, which the kernel links against (`soc::CONSOLE_BASE`) |
| `riscv/src/core.spade` | the CPU: RV32I + Zicsr + traps, five phases, an RVFI port; diffed against `riscv/isa` |
| `riscv/isa/` | the ISA as data — tables, decoder, encoder, simulator — and `rv32`/`rv64` arithmetic from one source |
| `riscv/bench/` | generated vectors: the same constants the benches include, so a bench cannot describe a wire the machine lacks |
| `riscv/verify/` | the benches, the static checks, and the random harness |
| `riscv/swim.toml` | Spade build config. `verilog.sources` is empty: the machine is Spade |
| `sim/ui/` | the gpui window: machine view, report, console — standalone, so `make verify` does not pay for gpui |
| `sim/vscode/` | the debugger extension: tree views, preview pages, trace, an inline DAP |
| `.devcontainer/` | one container that builds and tests everything above the bitstream |
| `board/pocket/` | Analogue `open-fpga/core-template` @ `da3a021` (core JSONs, APF framework, Quartus project) |
| `board/sim/` | whole-core simulation: APF + `core_top` + the Spade blocks |
| `board/build.sh` | `swim build` + copy generated Verilog into the Quartus project |
| `board/quartus.sh` | Quartus in an amd64 container, then `.sof` -> `.rbf` -> `bitstream.rbf_r` |
| `board/package.sh` | assemble the SD card folder and zip it |
| `riscv/soc/src/text.rs` | the host tools: `sanitize` (Spade's escaped identifiers, flattened for Quartus 22.1), `hoist` and `pads` (vendor RTL, made palatable to iverilog), `ppm2png` |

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
make bitstream  # Quartus -> .sof -> .rbf -> bitstream.rbf_r (container on macOS)
make pkg        # the SD-card zip
```

`cargo soc <task>` is the same thing without make (see [.cargo/config.toml](.cargo/config.toml)), and
`cargo soc verify --list` prints every step in the gate — no count is written down here to go stale.
The jobs live in [`riscv/soc/src/main.rs`](riscv/soc/src/main.rs) — the generator, the gate, the
builds and the sims — because a second entry point is a second place for the list to drift. The
Makefile is a shim: every target is one line onto `soc`. The scripts a task shells out to
(`board/quartus.sh`, `riscv/vsim/run.sh`) still run on their own.

`cargo soc verify` keeps going after a failure and writes one log per step to
`riscv/build/verify/`, so one run says everything that is broken rather than the first thing.

`make verify` is the one that matters, and [docs/12-gates.html](docs/12-gates.html) says what each
gate proves *and what it cannot see*. A bench that only printed `FAIL` was a bench the build could
not see; they abort now, so a red bench is a red build.

On a machine with nothing installed:

```sh
docker run --rm -v "$PWD:/workspace" -w /workspace crawdad-dev bash -lc "make verify"
```

built with `docker build -f .devcontainer/Dockerfile -t crawdad-dev .` — or open the folder in VS
Code and let the devcontainer do it.

The SoC is a type in `riscv/soc/src/machine.rs` — `struct Pocket`, implementing a `Machine`
trait of associated consts (what is cast) and a `Board` one (where it landed), each entry built by
a `const fn`. It is all checked at
compile time: a region that overlaps, a size that is not a power of two, or a base that is
not aligned does not build. `make machine` regenerates its seventeen stable views — the Spade bus and
devices, the ISA decoder and its vectors, the kernel's constants, the manual, and the pages — and
`make verify` fails if any stable one is stale, so an address is written once.

The same table is also a program, twice over. In Rust, `Pocket::init` binds each region to
the device that needs it and `soc::READY` is that wiring sealed at compile time by
`os/hal`; a machine that forgets the console does not build. In Spade, the table generates
the bus itself — decode, one instance per device, and the mux — and requires a device file
for every region, so a region can be neither unwired nor unanswered. `docs/09-machine.html`
is the same table drawn as a block diagram.

Four more pages are generated rather than written beside it:
[docs/12-gates.html](docs/12-gates.html) is every gate with what it proves and what it cannot see,
[docs/13-traps.html](docs/13-traps.html) is the trap path — seven causes, one frame, the cause
numbers checked against `isa::Trap` by a test —
[docs/14-zoom.html](docs/14-zoom.html) is the same machine at four zooms, and
[docs/11-progress.html](docs/11-progress.html) reads the plan out of the repository itself.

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

[docs/12-gates.html](docs/12-gates.html) is the matrix: thirteen gates, what each proves, and what
each is blind to. The shape of it:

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
- Full compile is ~80 s under Rosetta: **507/18,480 ALMs (3%), 799 registers, 1 PLL,
  0 errors**, and the 74 MHz clock closes with **5.85 ns** of slack — measured on our own core,
  where the vendor one took 483 ALMs and closed at 5.9 ns.
- **Spade's escaped identifiers break Quartus**: it emits modules named
  `\core::ops::impl#76::wrapping_add[1539]`, and Quartus truncates the name at the `#`,
  producing "instantiates undefined entity core" errors. `soc sanitize` rewrites every escaped
  identifier to a plain `sp_*` name in both definitions and references; `board/build.sh` always
  runs it. Simulation still passes after sanitising.
- Spade emits `(* src = ... *)` attributes Quartus ignores (warning 10335, harmless).
- The Pocket needs the bitstream bit-reversed — that's the `pf reverse` step producing
  `bitstream.rbf_r`.

## What the fit and the bitstream showed

Two experiments, run once with throwaway scripts that have since been deleted; the findings are
what survived, because they are the part worth keeping.

**The placed design.** `docs/04-floorplan.html` and `docs/05-wires.html` draw the real fit as a
3D skyline — one column per placement site, height = how many cells landed there, orange = cells
generated from Spade. The data came straight from Quartus' chip database (`quartus_cdb -t
<export.tcl>` for `name -> chip coordinates`, `quartus_cdb ap_core --vqm=ap_core.vqm` for the
post-fit netlist), joined on cell name. VQM names cells with Quartus' suffixes (`~I`,
`~feeder_I`, `~DUPLICATE_I`) and a hierarchy prefix while Chip Planner reports bare short names;
peeling both until the name resolves took the join from 55% to 100% of logic cells.

The arcs there are **logical nets** (cell to cell), drawn as idealized curves. Physical routing —
which wire segments and muxes actually carry them — is not in the netlist, and there is no public
routing model for this chip.

## Decoding the bitstream (Mistral)

The `.rbf` is not opaque after all. [Mistral](https://github.com/Ravenslofty/mistral) documents the
Cyclone V bitstream, and `5CEBA4F23C8` (the Pocket's part, `e50f` die / `e50b` variant) is in its
model table.

```sh
git clone https://github.com/Ravenslofty/mistral
# build in Linux: libmistral embeds generated blobs with `ld -r -b binary`, which macOS ld rejects
docker run --rm -v "$PWD:/src" -w /src debian:bookworm-slim bash -lc \
  "apt-get update -qq && apt-get install -y -qq build-essential cmake liblzma-dev && \
   cmake -B build -DCMAKE_BUILD_TYPE=Release && cmake --build build -j8"

./build/mistral-cv/mistral-cv models                      # find your part
./build/mistral-cv/mistral-cv decomp 5CEBA4F23C8 ap_core.rbf ap_core.bt
```

The `r` chains in that `.bt` are the routing resources; walking them gives complete block-to-block
paths at real tile coordinates.

What comes back from this design (788,224 byte bitstream):

| kind | count | meaning |
|---|---|---|
| `r` | 5,760 | configured routing resources |
| `s` | 7,088 | block mux / clock-select settings |
| `i` | 484 | programmable inverters |

Chained, the `r` lines become **2,608 complete block-to-block paths totalling 6,381 hops**.
`docs/06-routing.html` draws them.

Mistral is honest about its gaps: LAB clock/enable/clear routing, MLAB ram/rom modes, and the DSP
and M10K port mapping are still unknown, so this is a good map, not a complete one.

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

