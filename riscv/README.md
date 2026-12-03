# riscv — the hardware, and the two models of it

Three things live here, and their names are the first thing to get straight.

| path | what | language |
|---|---|---|
| `src/` | the design: `core.spade` (the CPU), `machine.spade` (core + bus), `main.spade` (video), `pmp_*` (protection) | Spade |
| `isa/` | the instruction set as data: generated table, decoder, encoder, microcode, PMP, a simulator | Rust |
| `soc/` | the machine as data: memory map, registers, IRQs, clocks — **and** the generator that turns it into RTL, constants and docs | Rust |

`src/soc/` holds the devices a person wrote — `console`, `timer`, `exit`, `mailbox`, `sdram` — and,
beside them, **symlinks** to the modules `make machine` renders (`decode`, `exec`, `alu`, the bus,
the three memories). Spade resolves modules inside `src/`, so the link is how generated code reaches
the compiler without living in the tree: the rendered files are in `riscv/build/generated/`, one
symlink each, and `make clean` takes them away. Never edit a symlinked module — edit the table
(`soc/src/machine.rs`) or the view (`soc/src/views/`).

## The loop

```sh
make spec     # download the instruction database (once; every target does it anyway)
make machine  # the table -> Spade devices, bench vectors, kernel constants, documents
make verify   # the gate: 22 steps, five of them RTL against the model
make build    # swim build + sanitise + copy into the Quartus project
make bitstream  # Quartus in a container -> the .rbf
```

## Tests

- `bench/` — generated vectors, included by the benches. Not hand-written; a bench cannot describe a
  wire the machine does not have.
- `verify/` — one script per gate (`run_isa.sh`, `run_core.sh`, `run_equiv.sh`, …), driven by
  `soc verify`.
- `vsim/` — the Verilator model, for running the kernel in milliseconds instead of minutes.

See [../FIND.md](../FIND.md) for the question-to-path map.
