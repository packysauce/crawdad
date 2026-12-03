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
cargo soc map fit --fit board/pocket/src/fpga/output_files   # what the fitter decided
```

The bitstream is a build output: it is not tracked, because a stale one beside a changed design is a
lie.
