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

## Next, in order

1. **A change you can see.** The probe flipped a bit whose effect nobody knows. The next one should be
   chosen from the design rather than at random: walk the `.bt` back from the LCD pin routes to the
   LUTs that drive them, flip one, and expect the picture to move. A visible change is the difference
   between "the device took the file" and "the device is running our logic".
2. **Edit by name, not by hand.** Done: `soc bitset <in.bt> <block>:<setting>[.le] <value> <out.bt>`
   rewrites exactly one line, keeps every other byte (line order, trailing `; pin` comments, the
   file's own line endings), prints a diff-shaped line, and refuses a name that is missing or
   ambiguous rather than quietly changing the wrong cell. Checked against the file on the card: the
   tool's output compiles to the same bitstream a hand edit did, byte for byte.
3. **Only then the router** — and start from the measurement above: a hand-placed circuit of a few
   hundred nets is a 10^4-per-net search, which is a weekend. Thirty-two thousand nets is a project.
