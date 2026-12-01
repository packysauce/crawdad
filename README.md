# crawdad

An Analogue Pocket openFPGA core in [Spade](https://spade-lang.org), built on Analogue's
`open-fpga/core-template` — and the place where a RISC-V SoC on this fabric is being grown.

Named for a hybrid: the kernel is Rust, whose mascot is a crab; the hardware is Spade, whose
name is a fish; a crawdad is both at once.

Today it is a video generator: the Spade code replaces the template's hardcoded gray test
screen with a scrolling RGB gradient, 320x240 at 60 Hz, driven by a frame counter.

Next it becomes a computer. See [docs/ROADMAP.md](docs/ROADMAP.md).

```
riscv/src/main.spade
  -> swim build -> riscv/build/spade.sv
    -> platform/pocket/src/fpga/spade/spade.sv
      -> Quartus (Cyclone V) -> ap_core.sof -> .rbf -> .rbf_r
        -> platform/pocket/output/bitstream.rbf_r -> SD card
```

## Layout

Three concepts at the root, plus the two directories that span all of them.

| path | what |
|---|---|
| `riscv/` | **the SoC** — Spade RTL, the vendor CPU, unit testbenches |
| `platform/` | **the Pocket** — APF seam, Quartus project, core JSONs, whole-core sim, bitstream scripts |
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
| `riscv/swim.toml` | Spade build config |
| `riscv/src/core.spade` | the CPU: RV32IM with Zicsr and traps, in Spade, diffed against `riscv/isa` |
| `riscv/verify/` | iverilog testbenches: video timing diff, SDRAM timing model |
| `platform/pocket/` | Analogue `open-fpga/core-template` @ `da3a021` (core JSONs, APF framework, Quartus project) |
| `platform/sim/` | whole-core simulation: APF + `core_top` + the Spade blocks |
| `platform/build.sh` | `swim build` + copy generated Verilog into the Quartus project |
| `platform/quartus.sh` | Quartus in an amd64 container, then `.sof` -> `.rbf` -> `bitstream.rbf_r` |
| `platform/package.sh` | assemble the SD card folder and zip it |
| `riscv/soc/src/text.rs` | the host tools: `sanitize` (Spade's escaped identifiers, flattened for Quartus 22.1), `hoist` and `pads` (vendor RTL, made palatable to iverilog), `ppm2png` |

## Scripts

```sh
./platform/build.sh    # Spade -> Verilog -> Quartus project
./riscv/verify/run.sh  # simulate: cycle-diff vs the original timing + pattern checks
./platform/quartus.sh  # full bitstream (needs Docker; Quartus has no macOS build)
./platform/package.sh  # zip the core for the SD card
```

`make` prints the same list, plus the whole-core sim.

The SoC is a type in `riscv/soc/src/spec.rs` — `struct Crawdad`, implementing a
`Machine` trait of associated consts, each entry built by a `const fn`. It is all checked at
compile time: a region that overlaps, a size that is not a power of two, or a base that is
not aligned does not build. `make machine` regenerates its three views —
`riscv/src/soc/main.spade`, `riscv/soc/src/consts.rs`, `riscv/src/soc/bram.spade` — and `make verify`
fails if any of them is stale, so an address is written once.

The same table is also a program, twice over. In Rust, `Pocket::init` binds each region to
the device that needs it and `soc::READY` is that wiring sealed at compile time by
`os/hal`; a machine that forgets the console does not build. In Spade, the table generates
the bus itself — decode, one instance per device, and the mux — and requires a device file
for every region, so a region can be neither unwired nor unanswered. `docs/09-machine.html`
is the same table drawn as a block diagram.

Two more pages are generated from the same source rather than written beside it:
`docs/12-gates.html` is every gate in `make verify` with what it proves and what it cannot see,
and `docs/13-traps.html` is the trap path — seven causes, one frame — with the numbers checked
against `isa::Trap` by a test, so the page and the simulator cannot drift apart.

Prereqs: `cargo install --git https://gitlab.com/spade-lang/swim`, then `swim install-tools`
(brings iverilog/verilator/yosys), and `pip install pf-dev-tools` (for `pf reverse`).
`platform/quartus.sh` looks for `pf` on PATH, then at `~/.venvs/pf/bin/pf`, and tells you if neither exists.

## What the seam looks like

`platform/pocket/src/fpga/core/core_top.v` no longer contains the timing block; it instantiates the
generated module and unpacks it:

```verilog
video spade_video_inst (
    .clk_i     ( clk_core_12288 ),   // 12.288 MHz pixel clock
    .rst_i     ( ~reset_n ),         // Spade resets are synchronous, active high
    .output__  ( spade_video )       // { r[7:0], g[7:0], b[7:0], de, vs, hs }
);
```

## Simulation

`./platform/sim/run_pocket.sh` boots the whole thing in iverilog — APF framework, `core_top`, the Spade
video generator and the SDRAM controller — captures a frame and writes `platform/sim/frame.png`. About
25 s for three frames.

```
framework out of reset at 441326000
--- video: 3 frames, 76800 pixels captured
--- dram: 1 MRS, 4858 refresh, 0 activate, 2485508 nop
RESULT: PASS - video frames captured, SDRAM initialised and refreshing
```

Three things make this work without hardware:

- `platform/sim/quartus_stubs.v` — behavioural stand-ins for `altera_pll`, `altsyncram`,
  `altddio_bidir` and `altddio_out`. Not vendor models, no timing meaning.
- `soc hoist` — Quartus accepts signals used before they are declared, iverilog does not, so patched
  copies are generated under `platform/sim/build/` instead of editing vendor RTL.
- `force top.ic.reset_n` — the core's reset is released by a host command over the bridge, and
  there is no host in a testbench, so the harness asserts it directly.

The first run of this caught a real bug: `core_top.v` unpacked only the red byte of the
packed `{r,g,b,de,vs,hs}` word, so the Pocket would have shown a blue screen. It is exactly
the kind of mistake that survives four frames of cycle-accurate unit testing because the unit
test never looked at the whole picture.

## Verification

`./riscv/verify/run.sh` runs 4 frames (614,401 cycles, 844,800 checks) against a replica of the
template's original timing block:

- `de` / `vs` / `hs` identical to the original Verilog on every cycle
- every active line exactly 320 px, frame exactly 512 x 400 = 204,800 cycles (60 Hz)
- `g == visible y`; `r == vis_x + phase`; `b == vis_x + vis_y + phase`, where `phase` is
  constant within a frame and advances by exactly 1 per frame

Yosys also synthesises `video` to 55 flip-flops / 475 cells, so the generated Verilog is
real synthesizable RTL, not just simulatable.

## Quartus notes

- Quartus doesn't run on macOS at all: `platform/quartus.sh` uses
  `didiermalenfant/quartus:22.1-apple-silicon` under `--platform linux/amd64`.
  In Docker Desktop enable *Virtualization framework* and *Rosetta for x86/amd64 emulation*.
- Device is `5CEBA4F23C8` (Cyclone V), taken from the template's `ap_core.qsf`.
- Full compile is ~80 s under Rosetta: 422/18,480 ALMs (2%), 749 registers, 1 PLL,
  0 errors.
- **Spade's escaped identifiers break Quartus**: it emits modules named
  `\core::ops::impl#76::wrapping_add[1539]`, and Quartus truncates the name at the `#`,
  producing "instantiates undefined entity core" errors. `soc sanitize` rewrites every escaped
  identifier to a plain `sp_*` name in both definitions and references; `platform/build.sh` always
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

`./platform/package.sh` produces `Packy.SpadeTest_0.1.0_<date>.zip` at the repo root. Unzip it at the root of the
Pocket's SD card; it lays out exactly what the Pocket expects:

```
Cores/Packy.SpadeTest/{core.json,video.json,bitstream.rbf_r,icon.bin,...}
Platforms/ex_platform.json
Platforms/_images/ex_platform.bin
```

The core shows up under the "Example Cores" platform. To rename it, change
`metadata.author` / `metadata.shortname` in `platform/pocket/core.json` **and** `NAME` in
`platform/package.sh` — the folder name has to match `<Author>.<Shortname>`.

