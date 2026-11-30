# pocket-spade

A video generator for an Analogue Pocket openFPGA core, written in [Spade](https://spade-lang.org)
and dropped into Analogue's `open-fpga/core-template` project.

The Spade code replaces the template's hardcoded gray test screen with a
scrolling RGB gradient: 320x240, 60 Hz, driven by a frame counter.

```
Spade (src/main.spade)
  -> swim build -> build/spade.sv
    -> pocket/src/fpga/spade/spade.sv
      -> Quartus (Cyclone V) -> ap_core.sof -> .rbf -> .rbf_r
        -> pocket/output/bitstream.rbf_r -> SD card
```

## Layout

| path | what |
|---|---|
| `src/main.spade` | the actual hardware design |
| `swim.toml` | Spade build config |
| `verify/` | iverilog testbench that diffs the Spade video against the template's original Verilog |
| `tools/sanitize_verilog.py` | flattens Spade's escaped Verilog identifiers — Quartus 22.1 truncates them at the `#` |
| `pocket/` | Analogue `open-fpga/core-template` @ `da3a021` (core JSONs, APF framework, Quartus project) |
| `build.sh` | `swim build` + copy generated Verilog into the Quartus project |
| `quartus.sh` | Quartus in an amd64 container, then `.sof` -> `.rbf` -> `bitstream.rbf_r` |
| `package.sh` | assemble the SD card folder and zip it |

## Scripts

```sh
./build.sh      # Spade -> Verilog -> Quartus project
./verify/run.sh # simulate: cycle-diff vs the original timing + pattern checks
./quartus.sh    # full bitstream (needs Docker; Quartus has no macOS build)
./package.sh    # zip the core for the SD card
```

Prereqs: `cargo install --git https://gitlab.com/spade-lang/swim`, then `swim install-tools`
(brings iverilog/verilator/yosys), and `pip install pf-dev-tools` (for `pf reverse`).

## What the seam looks like

`pocket/src/fpga/core/core_top.v` no longer contains the timing block; it instantiates the
generated module and unpacks it:

```verilog
video spade_video_inst (
    .clk_i     ( clk_core_12288 ),   // 12.288 MHz pixel clock
    .rst_i     ( ~reset_n ),         // Spade resets are synchronous, active high
    .output__  ( spade_video )       // { r[7:0], g[7:0], b[7:0], de, vs, hs }
);
```

## Verification

`./verify/run.sh` runs 4 frames (614,401 cycles, 844,800 checks) against a replica of the
template's original timing block:

- `de` / `vs` / `hs` identical to the original Verilog on every cycle
- every active line exactly 320 px, frame exactly 512 x 400 = 204,800 cycles (60 Hz)
- `g == visible y`; `r == vis_x + phase`; `b == vis_x + vis_y + phase`, where `phase` is
  constant within a frame and advances by exactly 1 per frame

Yosys also synthesises `video` to 55 flip-flops / 475 cells, so the generated Verilog is
real synthesizable RTL, not just simulatable.

## Quartus notes

- Quartus doesn't run on macOS at all: `quartus.sh` uses
  `didiermalenfant/quartus:22.1-apple-silicon` under `--platform linux/amd64`.
  In Docker Desktop enable *Virtualization framework* and *Rosetta for x86/amd64 emulation*.
- Device is `5CEBA4F23C8` (Cyclone V), taken from the template's `ap_core.qsf`.
- Full compile is ~80 s under Rosetta: 422/18,480 ALMs (2%), 749 registers, 1 PLL,
  0 errors.
- **Spade's escaped identifiers break Quartus**: it emits modules named
  `\core::ops::impl#76::wrapping_add[1539]`, and Quartus truncates the name at the `#`,
  producing "instantiates undefined entity core" errors. `tools/sanitize_verilog.py`
  rewrites every escaped identifier to a plain `sp_*` name in both definitions and
  references; `build.sh` always runs it. Simulation still passes after sanitising.
- Spade emits `(* src = ... *)` attributes Quartus ignores (warning 10335, harmless).
- The Pocket needs the bitstream bit-reversed — that's the `pf reverse` step producing
  `bitstream.rbf_r`.

## Installing on the Pocket

`./package.sh` produces `Packy.SpadeTest_0.1.0_<date>.zip`. Unzip it at the root of the
Pocket's SD card; it lays out exactly what the Pocket expects:

```
Cores/Packy.SpadeTest/{core.json,video.json,bitstream.rbf_r,icon.bin,...}
Platforms/ex_platform.json
Platforms/_images/ex_platform.bin
```

The core shows up under the "Example Cores" platform. To rename it, change
`metadata.author` / `metadata.shortname` in `pocket/core.json` **and** `NAME` in
`package.sh` — the folder name has to match `<Author>.<Shortname>`.

