# board — where the design lands

`pocket/` is Analogue's openFPGA target: the APF framework, the Quartus project, and the carrier's
top. Only two files in it are ours in any meaningful sense:

| file | who owns it |
|---|---|
| `pocket/src/fpga/core/core_top.v` | Analogue's skeleton, with our two Spade instances spliced in from the generated `machine.vh` in `pocket/src/fpga/generated/` |
| `pocket/src/fpga/core/core_constraints.sdc` | ours: the clock groups. The periods are checked against the machine table by a test |

Everything else is vendor plumbing: `apf/` (framework), the PLL wizard, the SDRAM controller, the
`core_bridge_*` glue.

```sh
make build       # swim build + sanitise + the generated instantiation -> the Quartus project
make bitstream   # Quartus in an amd64 container -> .sof -> .rbf -> bitstream.rbf_r
make pkg         # the SD-card folder and zip
cargo soc map fit    --fit board/pocket/src/fpga/output_files   # what the design cost
cargo soc map memory --fit board/pocket/src/fpga/output_files   # what the memories became
cargo soc map timing --fit board/pocket/src/fpga/output_files   # how much of each clock it uses
cargo soc map path   --fit board/pocket/src/fpga/output_files   # the worst path, cell by cell
cargo soc map compare --before <old dir> --fit board/pocket/src/fpga/output_files
```

Copy `output_files/*.rpt` somewhere before a change and `map compare` will put the two runs side by
side: ALMs, registers, per-clock slack, and the worst path's length and routing split.

`PHYSICAL_SYNTHESIS_REGISTER_RETIMING` is **off** in `ap_core.qsf`. Retiming is a good default and
the wrong setting for a machine with hand-placed pipeline stages: it moves them back across the
logic they were meant to split.

`map path` reads `output_files/ap_core.paths.rpt`, which `board/pocket/src/fpga/paths.tcl` writes
after the fit. Every element on that path carries its device site, so the map can say which
`LABCELL` the signal walks through and where it doubles back.

The carrier instantiates `pocket` — the core *and* its bus, with the program already in the block
RAM — and reads its packed output at the bridge window `0x1000_0000`. That read is what keeps the
machine in the fit; nothing else observes the CPU, and the fitter deletes logic nothing observes.

## Cutting Quartus out of the loop

Quartus is needed to *place and route*, and for nothing else after the first fit of a given shape.

```sh
board/mistral.sh build                     # one time, ~5 min
board/mistral.sh decomp out.rbf design.bt  # bitstream -> 75 lines of text
$EDITOR design.bt                          # `s LAB.036.006:LUT_MASK.9 ...`, `r <from> <to>`
board/mistral.sh comp design.bt new.rbf    # text -> bitstream, no Quartus
```

Measured on a one-LUT design: `cycle` (load and save) is **byte-identical**, and a hand-edited
`LUT_MASK` re-emits a bitstream that matches Quartus's own fit to **10 bits** — all of them header
metadata in bytes 188–295. Mistral writes the per-frame `crc16` and the CRAM `crc32` itself, so the ten
are a design identity field, not a checksum it skipped.

So a change that is a *setting* — a LUT mask, a register enable, a route — needs no fitter. A new
*structure* still does, once, and its `.bt` is then the template.

The bitstream is a build output: it is not tracked, because a stale one beside a changed design is a
lie.
