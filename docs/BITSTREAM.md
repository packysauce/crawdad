# The bitstream, and how far Quartus is already out of it

Two different asks get confused in this file, so they are separated:

| ask | answer |
| --- | --- |
| **stop needing Quartus to change a design** | not yet — placement and routing are the part nobody has written for this die |
| **stop needing Quartus to build, check and ship a design** | **done for everything but a new net**, and the remaining piece is proven to the byte |

The loop as it stands today:

```
Quartus once   →  .rbf  --decomp-->  .bt  --edit-->  .bt  --comp-->  .rbf
                  ^                                                  |
                  +------------ no fitter after this point ----------+
```

## What is proven, on this design

`board/mistral.sh` wraps Mistral (`Ravenslofty/mistral`), which documents this die. Measured on
`board/pocket/src/fpga/output_files/ap_core_plain.rbf` (2,632,660 bytes, uncompressed), x86-64:

| step | result |
| --- | --- |
| `decomp` | 174,806 lines of text in **1.5 s** |
| `comp` (untouched) | **byte-identical** — same SHA-256 as the input |
| hand-edit one `LUT_MASK`, `comp` | matches Quartus's own fit to **10 bits** |
| those 10 bits | `o JTAG_ID` — Quartus's own header field, and settable by hand |
| the real core, edited and re-emitted | byte-identical once `JTAG_ID` matches |

And on the **compressed** stream that actually ships (`bitstream.rbf_r`, 1,042,656 bytes, reversed
and decompiled to 174,136 lines), the same holds in both directions:

| step | result |
| --- | --- |
| `decomp` of the shipping stream | 174,136 lines — the compressed form carries only configured resources |
| `comp` back, untouched | **byte-identical** (SHA-256 `8a73e218…`) and **still compressed**: 1,042,656 bytes in, 1,042,656 out |

So compression survives the round trip. That matters because the compressed form is the thing on the
SD card, and it is not the same file as the lab's uncompressed one.

`soc bitnet` reads that text back as a netlist: this design is **9,372 blocks**, **6,669 `LUT_MASK`
settings**, and **119 distinct setting names** — against the 125 that exist on the device. Most
settings announce what they are (`A_DATA_WIDTH 20`, `TRUE_DUAL_PORT`, `USE_WEAK_PULLUP`); the diff,
not the file, is the map.

## Do not re-derive what Mistral already drew

The whole ALM is a figure in the repository we already cloned: `docs/lab-cell.svg` and
`docs/cyclonev_details.rst`. The LUT is **64 bits split in six parts, one per input**, with `TMODE`,
`BMODE`, `TARITH_SEL`, `BEF_SEL`, the carry chain and the share chain labelled. A 16-design sweep
recovered the same structure from the outside at the cost of sixteen fits and one wrong claim about
"bit 4 selects the half" (it is *which fracturable input is used*, `E` or `F`, that selects it).

Read the diagram first; experiment second.

## The addressing is boring, which is the useful result

82 rows of `mistral-cv diff`, each carrying `(block+local)` and the frame number, fit exactly:

```
frame   =  59 · block_x  +  local_x  +  963
offset  =  86 · block_y  +  local_y  +  2
```

Zero residual. So there is **no Morton, Hilbert or interleaved coding in the address**: one frame
per x, one offset per y, both plain linear forms. Every shuffle this device has lives *inside* a
word — the LUT's six slices, the bit order within a frame — which bounds the search to 64 and 544
bits instead of the die.

## The routing graph, measured

`mistral`'s `e50f-r.txt` is the pip database: **695,446 muxed destinations**, **11,878,060 legal
pips**, out of 838,298 named nodes. Measured against the real core's 38,863 routes
(`mistral-cv routesp`):

| | |
| --- | --- |
| routed nets (with at least one pip) | **32,234** |
| hops per net | mean **4.95**, median **4**, max **31** |
| legal inputs per hop (arity) | mean **11.6**, **modal 13** (118,400 of 159,585 hops) |
| raw path candidates per net | median **10^4.4 ≈ 23,000**, p90 10^8.2, max 10^32 |

And the number that decides whether a router is a solver or a mountain: **the dead-end discount is
zero.** Taking 300 random nets of 2–8 hops and counting, at each hop, the legal inputs that can still
reach the destination through the pip graph, every one of them can — ratio 1.00. The wire graph is
directed and layered, so *connectivity is never the constraint*.

Which relocates the difficulty precisely. Routing one net of a fixed placement is an A\* over ~10^4
candidates: cheap. Routing 32,000 nets is **congestion**, not search — rip up and reroute, negotiated
cost, PathFinder's discipline — plus timing, which needs delays the vendor never published
(`mistral-cv timing` can compute some, subject to its own gaps).

## What is still Quartus's

| piece | state |
| --- | --- |
| Verilog → netlist (synthesis) | yosys could; Quartus's own is tuned for its own cells |
| netlist → placed, routed `.bt` | **nobody** — this is the missing program, not a missing fact |
| `.bt` → `.rbf` | **Mistral, done** |
| read / verify a fit without the fitter | **done** — `decomp`, `bitnet`, `bitdiff` |

So the reachable version of "cut Quartus out" is not a synthesiser. It is **a template and a
patcher**: one fit bootstraps the structure, and every later change is a setting — a LUT mask, a
register mode, an existing route's mux. That is enough for a phasor, a strobe, a fixed circuit, and
it is exactly what the fits in this repo are. It is not enough for arbitrary Spade.

## What the flash settled

A bitstream with **no fitter in its history** boots the Pocket:

| | |
| --- | --- |
| what was written | the fit already on the card, `decomp`'d, one mask bit flipped, `comp`'d, reversed |
| the edit | `LAB.010.018:LUT_MASK.0 00330032.…` → `00330033.…` |
| the file | **one** CRAM bit differs, `(010.018+002.78)`; seven bytes in total, counting the frame's `crc16` and the CRAM `crc32` |
| the result | twinkling, **no observable difference** |

So: the device accepts a bitstream we emitted, and it accepts one that is not byte-identical to any
fit — `JTAG_ID` is answered for shipping, not just for round-tripping a file Quartus already made.
That bit is inert in this picture, which is the boring outcome and the useful one: nothing about
acceptance depends on the change being visible.

## The video pins, and the logic behind them

`ap_core.qsf` names the panel bus: `scal_vid[11:0]`, `scal_de`, `scal_hs`, `scal_vs`. Every one of them
carries a `; <pin>` comment in the `.bt`, so the pin is the entry point and the logic is a walk away.

**Routes are written source first** — `r <src> <dst>` — so the driver of a node is the line whose
*second* field is that node. (Reading it as destination-first walks into the pin and stops, which is
what happened the first time.) Walking back from each pad:

| signal | pin | driven by |
| --- | --- | --- |
| `scal_vid[11]` | R16 | `LAB.053.016` LE 2 / LE 3 |
| `scal_vid[10]` | R15 | `LAB.053.016` LE 5 / LE 2 |
| `scal_vid[9]` | R22 | `LAB.053.016` LE 2 |
| `scal_vid[2]` | N16 | `LAB.053.016` LE 8 / LE 3 |
| `scal_vid[0]` | R21 | `LAB.053.016` LE 0 / LE 5 |
| `scal_de` | N20 | `LAB.053.017` LE 8 |
| `scal_hs` | P17 | `MLAB.049.016` LE 2 |
| `scal_vs` | T15 | `LAB.050.016` LE 4 |

So the picture is one LAB of output registers (`LAB.053.016`), the data enable is the LE beside it, and
the syncs come from a pantry two tiles down. Which means a *visible* edit is a one-line one: pick a
pin, take its LE, change the mask.

## The test core

`board/testcore.sh` fits `ap_core_test.qsf` — the same device, pins and constraints as the real core,
with `test/core_top.v` in place of the Spade build. The picture is the counters and nothing else:

| signal | value |
| --- | --- |
| red | `x[9:2]` — ramps across the line |
| green | `y[9:2]` — ramps down the frame |
| blue | one bit that flips about once a second |
| `de` / `vs` / `hs` | 400×512 total, 320×240 visible, 10-pixel porch — the same numbers as the Spade generator |

Measured, on the same host and flow as the real core:

| | real core | test core |
| --- | --- | --- |
| ALMs (our side, `core_top`) | thousands | **235** — of which the picture is ~12; the rest is the carrier's own command handler |
| `.bt` after `decomp` | 174,806 lines | **13,184 lines** |
| fit time | minutes | **40 s** |

**A core that drops `core_bridge_cmd` does not run.** The first cut of this was the video generator and
nothing else, 32.5 ALMs, and the Pocket answered with a host framework error: that module *is* the
framework — it answers the commands at `0xF8xxxxxx` and hands out `reset_n`. It is the carrier's, not
machinery to be trimmed, so the second cut keeps it and drops only the machine, the SDRAM controller
and the phasor. The lesson generalises: the smallest thing that boots is *carrier plus whatever you
wanted to test*, and the carrier is about 200 ALMs.

The point is not the demo, it is that 13,184 lines is a document you can read while holding the design
source. Every LE in it has a one-line Verilog equation behind it, so an edit has a prediction attached
*before* it is flashed — which the full core cannot offer at 6,669 unnamed LUTs.

It runs: the panel reports **60.000 Hz, sync ok**, with the ramps and the once-a-second blue flip, at
39.3 °C. So the carrier, the handshake, the timing and the pin mapping are all confirmed by a design
whose every net is one line of Verilog.

The output stage is worth reading, because it is not logic. Every `scal_vid` pin is driven by one LE
in `LAB.053.014`/`LAB.053.015`, and most of those LEs carry the *same* mask — `fbfbffff.fbfbffff`, or
`ffffff3f.fff3ffff` — which is a LUT programmed as a **wire**: a five-input mux with one input kept.
The DDR split shows up here too: each pin has two of them, one per phase, because 24 bits go out over
12 pins on both edges. That is what a synthesised "assign" looks like once it has been fitted, and it
is why an edit to these cells moves a *bit of a colour*, not a colour.

## What Mistral knows about this die, and what it does not

`mistral-cv bels 5CEBA4F23C8` enumerates the die's 2,354 blocks, and the text tables say what each one's
bits mean:

| block | count | state |
| --- | --- | --- |
| `lab` | 1,364 | LUT bits, the six-way split, `TMODE`/`BMODE`, carry and share chains documented; the **common control** sub-block (clock/enable/clear routing) is "very unsure" |
| `mlab` | 484 | identical wiring to `lab`; RAM/ROM mode is the part marked unknown |
| `m10k` | 308 | ports listed, **mux usage not understood** |
| `dsp` | 66 | "we are only able to do 18x18 multipliers, 18x19 configuration is not understood"; the data-input → multiplier-port table *is* published |
| `gpio` | 68 | ports and DDIO mapped — this is what the video bus uses |
| `dqs16` | 17 | serdes blocks, used by the panel clock |
| `fpll`/`dll`/`cmuxc`/`cmuxv`/`cmuxh` | 4/4/4/2/2 | clock tree, five levels: GCLK/RCLK → SCLK → HCLK → TCLK |
| `serpar`, `lvl`, `cbuf`, `term`, `hmc`, `ctrl` | 10/8/8/3/1/1 | memory interface and housekeeping |

On the routing side the model is 695,446 muxed destinations and 11.9 million legal pips, in 70 driver
patterns, with inversion polarity recorded per port.

**What that means in practice, measured rather than asserted:** `mistral-cv routes2` (unresolved active
routes) reports **zero** on both our designs, and the generated tables carry **no** `?` inversion flags
at all — 0 of 1,408 recorded port connections. So the prose is more cautious than the tables: for the
blocks we actually instantiate, nothing is unmapped.

Where the gaps are, and which ones can bite us:

| gap | bites when |
| --- | --- |
| LAB common control (clock/enable/clear) | we route a new clock, or need an enable that is not tied |
| MLAB RAM/ROM mode | we want 640-bit storage without an M10K |
| M10K and DSP mux usage | we want a multiplier or block RAM — i.e. almost any real machine |
| clock-network inversion | we move a clock between network levels |
| timing | always: `tnet`/`trun` are RC network models "subject to availability", not a characterised delay table |

And one thing that is not a gap in *knowledge* at all: place and route. Further mapping does not produce
a router — see the correction in "What a router of our own would need" below, where it turns out one
does exist and the real question is whether it works here.

## Reading the picture

`tools/routemap.py` draws a routed design where it physically is, and the first four things that stand
out in the test core are the whole vocabulary of a placed design:

| what you see | what it is |
| --- | --- |
| `CMUXHG.054.022.0:CLKOUT` runs "up" to row 0, then back down into a video pin | the pixel clock leaves the right-edge clock mux, enters the clock tree at the top row, and returns to the pad's DDIO clock port (`T18` = `scal_vid[7]`) |
| `LAB.041.015.9:FFB1` runs to the bottom with a dogleg | it is the **audio MCLK** pin (`K16` = `scal_audmclk`), 12 hops from the logic band at y≈15 to a pad at y=45; the dogleg is the vertical network, which steps 12 tiles at a time (`V12` + a `WM` wire mux at y=40, 28, 16) |
| `GPIO.042.045.0:DATAIN.0` is also at the bottom | an **input** pin (`H14` = `bridge_spiss`), 9 hops up into `LAB.048.014` |
| `CMUXVG.021.000.0:CLKOUT` reaches 64 clock inputs, all from one trunk | the design is single-clock: one SCLK at (39,0) fans out to every `CLKIN` between x=37 and x=53, and `CLKFBOUT` carries the PLL feedback to `FPLL.054.000` |

So the shape is not a routing curiosity: pads sit on the die edges, clocks enter at row 0, and the
logic itself is a thin band at y≈14–24 because nothing forced the fitter to spread it. Every long
vertical line in the picture is a boundary crossing — a pad or a clock trunk — and every short one is
the cluster.

## What a router of our own would need

**Correction, after looking properly: the program exists.** `nextpnr` ships a `mistral` architecture
backend (`nextpnr-mistral`, upstream in YosysHQ/nextpnr) that does the whole chain — `pack.cc` to ALM
and M10K cells, the standard placer, the PathFinder router, and `bitstream.cc`, which writes a `.bt`
through Mistral's own library. It even reads the Quartus `.qsf` for pin constraints (`qsf.cc`). Its
`bitstream.cc` contains the things this repo has been calling unknown: the ALM's LUT-mask construction,
the M10K init permutation (a 40-bit shuffle, then inverted), the IO/DQS16 bypasses, and signoff timing
through Mistral's analogue models.

So the state of the world is: **it exists, it is marked experimental, and nobody has shown it booting a
Pocket core.** Another project (Silinx) reports it building for `5CEBA4F23C7` and `5CSEBA6` with
`synth_intel_alm -nodsp`, with the `.rbf` **not yet checked on hardware**, no DSP support, and no PLLs.

What that changes: the work is not "write a router", it is "make this one work on our board, or find out
precisely where it stops". The remaining chain, in order of what would kill it first:

| link | state |
| --- | --- |
| netlist | `synth_intel_alm -family cyclonev` — exists, no DSP |
| placement | `nextpnr-mistral` — exists, untested here |
| routing | `nextpnr-mistral` (PathFinder) — exists, untested here |
| PLL | **not supported** — and our video clock comes from one, so the test core is the awkward case |
| emitting the `.bt` | `bitstream.cc` — written, unverified on this die |
| checking it | signoff timing via Mistral's models; no independent simulator |

The first experiment is therefore cheap and decisive: build `nextpnr-mistral` against our Mistral, feed
it the test core's Verilog, and compare its `.bt` with Quartus's. Either it boots and the thread is
finished, or the failure is specific and small enough to be interesting.

**And a number that should be on the wall:** the real core's current fit **fails setup on `clk_74a` —
worst-case slack −3.166 ns, TNS −1,759 ns** (`ap_core.sta.summary`, Slow 1100 mV 85 °C). The 12.288 MHz
pixel clock has 74 ns of room; the 74.25 MHz system clock does not. So the machine is already over
budget on its own clock, in the vendor's own fit, and everything below is measured against a design
that is out of time.

### The delay table, tried

The obvious source of delays is Mistral's own analogue models, so the command was run. The invocation is
not the documented one — `timing` takes the temperature slot by name (`n55`, `n40`, `0`, `85`, `100`,
`125`) and a delay type from a table that only contains `max` and `min`, whatever the help says:

```
mistral-cv timing 5CEBA4F23C8 ap_core_test.rbf 85 max
```

It segfaulted, consistently, on the test core with a binary built from the same commit as the checkout:

```
SIGSEGV in mistral::CycloneV::ri2ro(unsigned int)   ri = 0xffffffff
  #1 rnode_to_pnode(unsigned int)
  #2 timing(char**)
```

The cause is in `mistral-cv/main.cc`, not the library. The per-hop loop marks the last hop with
`dst = 0xffffffff`, then calls `rnode_to_pnode(dst)` *before* the `dst != 0xffffffff` test that only guards
the printing. `rnode_to_pnode` → `ri2rc` → `ri2ro` → `ri_info[0xffffffff]`, which is 16 GB past the end of
a table indexed by rnode count. Resolve the destination only when it exists and the crash is gone; the
patch is `board/mistral-timing-guard.patch`, one hunk, no library change.

With it applied, the delay table exists. Test core, slow 85 °C:

| | |
| --- | --- |
| paths | 2,714 |
| hops | 10,476 |
| median path | 723 ps |
| worst path | **4,415.8 ps, 15 hops** — `LAB.041.015.9:FFB1` → … , the audio MCLK dogleg to `K16` |
| max single hop | 485.7 ps |
| typical hop | TD→LAB 200–275 ps, H6→TD 290–362 ps, TD→MLAB 179–192 ps, MLAB→TD 80–107 ps |

Two things follow. First, 4.4 ns against an 81 ns pixel period is 5% of the budget — the slowest net in
the test core is nowhere near binding, which is what the hand-drawn route map said and now has a number.
Second, the worst path is the same net that was found by eye from `tools/routemap.py`, which is the first
independent check of one instrument against another.

What this is *not* yet: a register-to-register slack. `timing` walks routed nets and their hops; it does
not know the ALM delays between them, so a path that spans two nets and a LUT is the sum of our numbers
and somebody else's.

### Calibration, first pass

Quartus's own full-path report for the same test-core fit, same corner, `clk_74a`:

| | Quartus | ours |
| --- | --- | --- |
| relationship | 13.468 ns | 81.4 ns (pixel clock, not this one) |
| worst setup slack | 7.387 ns | — |
| data delay on the worst path | 5.635 ns | 4.416 ns worst single net |
| clock skew | −0.166 ns | — |
| worst path | `pmp_addr[25]` → `bridge_rd_data_out[6]~DUPLICATE` | `LAB.041.015.9:FFB1` → `K16`, 15 hops |

The two agree in shape: their worst path spends 5.6 ns end to end, our worst *net* is 4.4 ns, and the
difference — about 1.2 ns — is exactly the launch and setup of the two ALMs at its ends, which `timing`
does not model. That is a consistent first calibration on the dominant term, not a proof: their path and
our net are not yet proven to be the same wire, because their endpoints are named by *atom*
(`pmp_addr[25]`) and ours by *block* (`LAB.041.015.9:FFB1`), and joining the two names needs the fitter's
placement database.

Which is the next thing to build, and it is worth building: an atom-to-block map turns every future
Quartus report into a cross-check of our own tooling, and it is the same map a placer needs in order to
place the design the way the fitter did.

One thing the list of twelve worst paths says without any join at all: they all land between 7.387 and
7.470 ns, and they cluster on two structures — `pmp_addr[25..27]` driving `bridge_rd_data_out[*]`, and
`audgen_accum[*]` feeding `audgen_accum[18]`. That is a wide read multiplexer and an accumulator adder
chain, not routing. The lesson transfers directly to the machine: **the CSR read mux is the structure
that will eat `clk_74a`**, and it is worth deciding how wide it is before it is written, because now the
decision can be priced.

### nextpnr-mistral, tried

The backend builds, but not against the Mistral anyone has. It wants `mistral@ebfc0dd` (2022-03-18),
which is the revision nextpnr's CI pins (`MISTRAL_REVISION` in `.github/workflows/arch_ci.yml`). Public
Mistral HEAD is four years newer and has no `CycloneV::pos_t`, so every translation unit fails on
`archdefs.h:79`. With the pinned revision checked out into a worktree, it builds clean:

```
git -C ~/mistral worktree add ~/mistral-ebfc0dd ebfc0dd
cmake -S ~/nextpnr -B ~/nextpnr/build -G Ninja -DARCH=mistral \
      -DMISTRAL_ROOT=$HOME/mistral-ebfc0dd -DBUILD_GUI=OFF -DBUILD_PYTHON=OFF \
      -DCMAKE_BUILD_TYPE=Release
ninja -C ~/nextpnr/build nextpnr-mistral
```

The first design through it is `np/blinky.v` — a 24-bit counter on the real video pads, chosen because
it needs no Altera IP, no PLL and no framework, which are the three things that stop yosys at the door
(our actual test core instantiates `mf_pllbase`, `mf_ddio_bidir_12` and `mf_datatable`, none of which
`synth_intel_alm` can elaborate). `board/nextpnr.sh` is the whole flow.

| | |
| --- | --- |
| yosys `synth_intel_alm -family cyclonev` | 24 `MISTRAL_ALUT_ARITH`, 24 `MISTRAL_FF`, 1 `MISTRAL_NOT`, 7 `MISTRAL_OB`, 1 `MISTRAL_IB` |
| nextpnr-mistral | placed, routed, wrote `blinky.rbf` |
| bitstream size | **2,632,660 bytes** — the same size as every Pocket fit |
| our `decomp` reads it | 454 lines, 171 routes, 22 `GPIO` and 14 `DQS16` settings, logic in columns 51–54 by the pads |
| `decomp` → `comp` | **3 bytes differ, all in the header** (offsets 133, 295, 296); the CRAM is byte-identical |

That last row is the one that matters beyond the experiment: a bitstream no Quartus built is fully
representable in our `.bt` vocabulary, so `soc bitset` can edit nextpnr's fit and `comp` can write it
back. The two toolchains now share a readable artifact.

What is not yet known: whether it boots (blinky has no `core_bridge_cmd`, so the carrier would report a
host framework error regardless), and whether it survives a design with memory, a PLL or a carry chain.

### The same netlist through both fitters

`np/blinky.v` was compiled by each toolchain, unchanged, same pins, same device:

| | Quartus | nextpnr-mistral |
| --- | --- | --- |
| LAB tiles | **3** | **5** |
| routes | **66** | **171** |
| Manhattan sum | 93 | 282 |
| mean hop distance | 1.41 | 1.65 |
| intra-LAB routes | 48 | 80 |
| ALMs / registers (Quartus's report) | 13 | 24 FFs, no carry chain |
| `.rbf` | 2,632,660 B | 2,632,660 B |
| its own timing | *not measurable* — no SDC | 210.04 MHz, 4.76 ns critical path |

Two readings worth keeping. First, **the wirelength gap is a packing gap**: mean hop distance is only
17% worse, but there are 2.6× as many routes, because Quartus puts a carry chain across 13 ALMs in three
LABs while nextpnr leaves 24 registers standing alone in five. Second, **nextpnr's own timing says the
design is idle** — 210 MHz against a 74.25 MHz clock, with the critical path entirely inside one tile
(`cnt_MISTRAL_FF_Q[21]` at (53,15) to itself, through a `ROUTETHRU`). So the extra routes are not paying
for speed; they are simply waste.

The Quartus column's timing is deliberately blank: the first run had no `.sdc`, so Quartus reported
−2.102 ns against a default period and printed four "Timing requirements not met" critical warnings that
mean nothing. `np/blinky.sdc` now constrains `clk_74a` to 13.468 ns so the next comparison is real.

### What a Pocket core would take, sized

The three megafunctions are not the problem. They are three instantiations and about ninety lines of
stand-in RTL (`np/stubs.v`):

| megafunction | where | stand-in | honest gap |
| --- | --- | --- | --- |
| `mf_pllbase` (altera_pll) | `core/core_top.v` | divide-by-6 counter | 12.375 MHz not 12.288 (frames 0.7% fast), `outclk_1` not 90° shifted |
| `mf_ddio_bidir_12` ×3 | `apf/apf_top.v` | single-edge register | video repeats each word instead of alternating → picture half width; syncs and the clock pad are exact |
| `mf_datatable` (altsyncram) | `core/core_bridge_cmd.v` | inferred dual-port RAM, 256 × 32 | none, if yosys maps it to a block |

Three things learned getting that far, all of which would have cost an evening each:

1. **The top is `apf_top`, not `core_top`.** `apf_top` owns all 89 pads and instantiates the user core;
   `core_top` is the core. Synthesis against `core_top` gives a 102-port module whose pads do not match
   the qsf (the test core exposes `video_vs`, `audio_mclk` and friends for probing, and its `cram0_a` is
   6 bits where the qsf wants 22), and nextpnr refuses unconstrained IO outright.
2. **yosys will not tie an unused output pad to `x`.** The error is `Output port ... connected to
   constants: 1'x`, and the fix is `synth_intel_alm ... -noiopad`, then `setundef -zero -undriven`, then
   an explicit `iopadmap` — same options, run by hand in the right order.
3. **The clock model is the wall.** With all of that applied, the design synthesises (13.4 MB JSON,
   3,818 ALUTs, 8,877 FFs) and nextpnr packs it, then stops:

   ```
   MISTRAL_CLKENA:  5/ 2  250%
   ERROR: Unable to place cell 'ic.audgen_sclk_..._CLKBUF_A',
          no BELs remaining to implement cell type 'MISTRAL_CLKBUF'
   ```

   The backend creates clock buffers only from `cmuxh_get_pos()` — two on this die — and models two
   clock-enable bels. Our design wants five enables and three derived clocks, because that is what a
   design with a PLL and an audio divider looks like.

So the remaining work is one of two things, and they are different projects:

- **Restructure the core to one clock.** No PLL, no divided audio clock, enables instead of clocks. That
  is the right shape for a PLL-less core anyway, and it is a change to *our* test core, not to the tools.
- **Or extend the backend's clock model** (`arch.cc: create_clkbuf`, the CLKENA bel) so a derived clock
  can be placed at all. Upstream, useful to everyone, and a much better understood piece of work now
  that the failure is one line of utilisation report.

## Next, in order


1. **A change you can see.** On the card: `LAB.053.016:LUT_MASK.3`, the E-half of the LUT registered
   onto `scal_vid[11]`, complemented — `ffffc0cc.ffffbb33` → `ffffc0cc.000044cc`. Complementing a
   half complements that 5-LUT's truth table, so the register now carries the inverse of the colour
   bit. **32 CRAM bits** move, all inside `(053.016)`, 152 bytes in the file once CRCs are counted,
   and nothing else in the design moves at all — no route, no placement, no other block.
2. **Edit by name, not by hand.** Done: `soc bitset <in.bt> <block>:<setting>[.le] <value> <out.bt>`
   rewrites exactly one line, keeps every other byte (line order, trailing `; pin` comments, the
   file's own line endings), prints a diff-shaped line, and refuses a name that is missing or
   ambiguous rather than quietly changing the wrong cell. Checked against the file on the card: the
   tool's output compiles to the same bitstream a hand edit did, byte for byte.
3. **Only then the router** — and start from the measurement above: a hand-placed circuit of a few
   hundred nets is a 10^4-per-net search, which is a weekend. Thirty-two thousand nets is a project.
