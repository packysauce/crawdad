# soc — the machine as data, and the generator that renders it

Two crates in one coat. Read the `#[cfg(feature = "std")]` gates in `src/lib.rs` as the seam.

## The half a kernel links (no `std`)

| file | what |
|---|---|
| `machine.rs` | the table: regions, registers, IRQs, clocks, ports — `const fn` all the way through |
| `validate.rs` | the checks that make a bad table a compile error: overlaps, alignment, sizes, two writers, a port wider than the bus |
| `wire.rs` | the same table read as a program: every `mmio` region dispatched to the driver that needs it, sealed at compile time as `READY` |
| `cap.rs`, `consts.rs` | capabilities, and the generated addresses a kernel writes down (`soc::CONSOLE0_BASE`) |

## The host half — `make machine`, `make verify`

| path | what |
|---|---|
| `views/` | every generated file: Spade sources, bench vectors, kernel constants, documents, the carrier's Verilog |
| `map.rs`, `fit.rs` | text maps: address space, opcode space, ISA coverage, cell area (yosys), fitter occupancy (Quartus report) |
| `plot.rs`, `interchange.rs`, `schematic.rs` | the figure vocabulary, and the formats other tools read (SVG, Mermaid, JSON, WaveDrom, VCD, DOT, Markdown) |
| `report.rs`, `page/`, `html.rs` | the machine as a document, and the DSL that draws it |
| `tasks.rs` | every job, in one list; `make` is a one-line shim onto it |
| `verify.rs` | the gate: what runs, in what order, and what each step claims |

**A view is the only place a fact is turned into text.** If you are about to type a number into a
generated file's template, the number belongs in `machine.rs` and the template should ask for it.

See [../FIND.md](../FIND.md) to find a specific one.
