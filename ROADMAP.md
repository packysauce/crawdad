# ROADMAP — from video core to a computer

## where we are (S0, done)

- Spade video generator, cycle-identical to Analogue's timing, `./verify/run.sh` passes
- full pipeline works: Spade → Verilog → Quartus (container) → `.rbf` → `pf reverse` → SD zip
- 422 / 18,480 ALMs, 749 registers, 0 errors, timing closed with 5.9 ns slack
- the placed core, its nets, and its real routed wires are all viewable in `docs/`

## the ladder

| step | goal | what it proves | budget |
|---|---|---|---|
| **S1** | RV32I core in the fabric, blinking a counter to the screen | clock domain, ROM/RAM, black-box Verilog inside a Spade build | ~800 ALMs |
| **S2** | PSRAM controller + CoreMark number | external memory actually works, and how fast | ~1,700 ALMs |
| **S3** | text console: 40x25 cells in the framebuffer, Pocket buttons as input | you can see what a program is doing | ~1,900 ALMs |
| **S4** | RTOS (FreeRTOS or Zephyr) with timer + interrupts | real enough to write programs against | ~2,100 ALMs |
| **S5** | MMU + S-mode + timer → **xv6-riscv** boots | memory protection and traps are correct | ~2,900 ALMs |
| **S6** | Linux 5.x/6.x RV32 | SDRAM timing, caches, device tree, block device | ~3,100 ALMs |

The chip does not get tight until roughly S6, and even there it is 17%.

## how the pieces fit

- **CPU**: don't write one. VexRiscv (SpinalHDL → Verilog) or Hazard3. Build it as a black box
  and let `swim` import the Verilog (`[verilog]` in `swim.toml`), so the SoC glue stays in Spade.
- **video**: our existing generator keeps scanning out; the CPU only writes a framebuffer. Two
  separate worlds, one clock domain boundary, no coupling.
- **memory**: PSRAM first (16 MB, simpler), SDRAM later (64 MB, needs refresh + bank timing).
- **I/O**: the APF bridge already gives the core a byte-oriented file API and the controller
  bytes. That is your block device and your keyboard, before you own a single pin.

## parking lot (disjoint ideas, unranked)

- audio: the 66 DSP blocks are doing nothing — a wavetable synth feeding the I2S path
- cartridge bus as a peripheral: read the real GB cart from a CPU peripheral window
- the pixel clock is 12.288 MHz and the CPU wants 100 — genre-bending clock-domain work
- a debugger: expose the CPU's JTAG, or draw the pipeline state on screen
- use the 3D wire view as a silicon-debug layer: highlight the nets a given instruction touches
- Spade vs Verilog for the SoC: how much of a bus fabric is the language good at?

## risks, in the order they will bite

1. **No console until S3** — every bug before that is invisible. Build the console earlier if it hurts.
2. **SDRAM controller** — refresh + bank timing under cache-miss patterns; expect the longest single task.
3. **MMU + caches together** — a wrong page walk hangs with no message. Test the MMU standalone first.
4. **APF boot** — the framework decides when you start; there is no reset vector you control.
5. **Video must never stall** — a CPU that spends 200 ms in a memcpy still owes the scaler 60 frames/s.
