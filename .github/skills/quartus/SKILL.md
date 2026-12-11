---
name: quartus
description: Fitting the crawdad core with Quartus 22.1 in a container — the fit-versus-source traps, the Tcl that actually answers "why is this slow", the constraint syntax that silently does nothing, and which .qsf options are worth touching. Use for any fit, timing, placement or bitstream question.
---

# Quartus

Quartus has no macOS build, so `board/quartus.sh` runs it in an amd64 Linux container. On Apple
Silicon, Docker Desktop needs "Use Virtualization framework" and "Use Rosetta" — with both on,
this design fits in 5–15 minutes.

## Regenerating the numbers

`make numbers` is the dashboard — slack, fmax, ALMs, registers, worst element, hottest net, CPI,
MIPS — and it is **instant**, because it only reads reports. That is the point: it never starts a
fit, so it can be run after every edit without thinking about it.

What it reads, and how each one is made:

| number | written by | takes | lands in |
|---|---|---|---|
| slack, fmax, levels, worst element | `./board/quartus.sh` (fit + STA) | 5–15 min | `output_files/ap_core.sta.rpt`, `.paths.rpt` |
| ALMs, registers, M10K, PLLs | the same fit | — | `output_files/ap_core.fit.rpt` |
| placement boxes | `paths.tcl`, `placement.tcl`, `cone.tcl` in that script | seconds | `output_files/ap_core.*.rpt` |
| CPI | `make verify` → `run_random.sh`, which prints `cpi N.NN cycles=… retired=…` | ~1 min | `riscv/build/random/<seed>.log` |
| CPU cell counts | `map area core` (yosys on `riscv/build/spade.sv`) | seconds | stdout |

    make numbers                     # read what is on disk
    ./board/quartus.sh               # regenerate the fit reports (~10 min)
    make verify                      # regenerate the CPI logs (~1.5 min, 23 steps)

    # A one-off subcommand. `soc` is how the help and the Makefile name this crate; there is no
    # `soc` binary on PATH, so spell it out:
    cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- map area core
    cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- measure --fit <dir>

**`measure` flags its own staleness.** Every input's age prints, and an input older than the
netlist is called out, because the failure mode this repository already had was quoting a fit
from before the source changed. If the report says the fit is 28 minutes old and you edited Spade
since, the numbers are about a design that no longer exists.

`board/quartus.sh` runs `board/build.sh` first — it did not used to, and two experiments came back
identical against a netlist nobody was editing. Do not run `quartus_fit` directly to save time;
you will fit whatever `generated/spade.sv` is lying there.

For a one-off Tcl probe, the script needs `create_timing_netlist` between `project_open` and any
`get_nodes`:

    project_open ap_core
    create_timing_netlist
    foreach_in_collection n [get_nodes -nowarn *pattern*] { puts [get_object_info $n -name] }
    project_close

    docker run --rm --platform linux/amd64 -e HOME=/tmp -v "$PWD:/work" -w /work \
      didiermalenfant/quartus:22.1-apple-silicon quartus_sta -t probe.tcl

Without it the only error is "Timing netlist does not exist", which reads like a broken project.

## The trap that cost a session

**`soc bitstream` runs `board/quartus.sh`, which compiles whatever `generated/spade.sv` is lying
there.** It does not rebuild the Spade. Two experiments came back byte-identical, to three
decimals, before anyone checked. `quartus.sh` now runs `board/build.sh` first — never remove that
step, and treat *exactly unchanged* results as a stale netlist until proven otherwise.

## The assembler is a step, and leaving it out fails silently

`quartus_map && quartus_fit && quartus_cpf` reads like the whole flow and is not: **`quartus_asm` is what
writes the `.sof`.** Without it `quartus_cpf` fails with `File name "output_files/x.sof" does not exist`
while `quartus_map` and `quartus_fit` both report success — so the failure surfaces three steps away from
its cause, as "the bitstream is missing".

`quartus_sh --flow compile <top>` is every step in the order it has to happen, and it is what
`board/quartus.sh` runs. `board/bitstream.sh fit <dir>` is the lab's version of the same call.

## Bitstream diffs: the control first

`board/bitstream.sh` plus `soc bitdiff` turn "what did that change do to the netlist" into a number. Two
rules, both learned the hard way:

- **Fit the same design twice before believing any diff.** It must report `identical`. It does at
  `FITTER_EFFORT "STANDARD FIT"`, which is what makes every other diff a statement about the design.
- **The shipping bitstream is compressed, and a diff of compressed streams is noise.** `quartus.sh` asks
  for `bitstream_compression=on`; the lab asks for the plain form, which is 2,632,660 bytes against
  1,045,028.

What the first grid measured on a 5CEBA4F23C8, all against `a & b`:

| change | bits | clusters | reading |
| --- | --- | --- | --- |
| `a & b` → `b & a` | **0** | 0 | the fitter canonicalises; the design is fitted, not the syntax |
| `a & ~b` | 42 | 2 | one LUT-input inversion is **inside one cell's 26 bits** |
| `a \| b` | 64 | 3 | two cells, 41,856 bits apart |
| `a & b & c` | 1,300 | 63 | an added **pin** — routing moves everywhere |
| registering the output | 1,280 | 66 | also a pin (`clk`), same explosion |

So: **change the port list and the experiment is about placement; keep it fixed and the diff is about the
cell.** The 12-bit cluster near offset 1,479 is metadata (a checksum or hash) and moves in every diff —
subtract it before counting.

## What a bit *means* — Mistral already knows

`Ravenslofty/mistral` is a Cyclone V bitstream library, BSD-3, and its die table starts with
**`{ "e50f", "5CEBA4F23C7" }`** — our die. The model list has `5CEBA4F23C8` by name.

```sh
cmake -B build -DCMAKE_BUILD_TYPE=Release && cmake --build build -j32     # ~5 min on 32 cores
mistral-cv models                                    # 5CEBA4F23C8 is listed
mistral-cv cycle 5CEBA4F23C8 in.rbf out.rbf          # load and save
mistral-cv diff  5CEBA4F23C8 a.rbf b.rbf             # what changed, in block coordinates
mistral-cv routes 5CEBA4F23C8 in.rbf                 # every active route
mistral-cv timing 5CEBA4F23C8 in.rbf 25 tt           # delay from the *bitstream*, not the fitter
```

**`cycle` on this design's bitstream is byte-identical.** So the format is not something to derive: it is
already derived, for exactly this part, and `soc bitdiff`'s raw bit offsets are the wrong coordinate
system — Mistral's are `(blockX.blockY+localX.localY)`, which is what makes a diff readable.

Worked example, two one-LUT designs pinned to `LABCELL_X36_Y6_N54`, `a & b` → `a | b`:

| | `soc bitdiff` | `mistral-cv diff` |
| --- | --- | --- |
| count | 46 bits in 5 clusters | **3 bits**: 1 `oram`, 2 `cram` |
| where | offsets near 13.2 M | `(036.006+004.37)` and `(036.006+012.37)` |

The two CRAM bits are the two minterms that differ between AND and OR, in the LAB we pinned — and the
other 43 were replication (the same field again 8 frames later) plus checksum. Mistral is the tool that
tells those apart; `soc bitdiff` is the tool that says a change happened at all, and is worth keeping for
the determinism control.

What Mistral does **not** do is place and route, so it does not remove Quartus: it removes the *guesswork*
about what Quartus produced.

## What the three maps answer

| command | answers | cost |
|---|---|---|
| `soc map path --fit output_files` | which cells the worst path crosses, and the Spade line each came from | 0 s |
| `soc map die` | where that path goes on the fabric | 0 s |
| `soc map occupancy` | where the whole design sits, every register | 2 s |
| `soc map cone` | what a net *reaches* — the question a fit answers by surprise | 3 s |

`soc map cone` exists because of a wrong guess: a change took the matcher off the bus's write
enable and put it on the region bank's. The state register reaches **seventeen write enables** in
six hops, so masking a signal with a phase bit cannot isolate anything — the phase bit is live
whenever the register is.

## Tcl, in `quartus_sta -t script.tcl`

- **Node locations:** `get_node_info -location <node object>`. Not `-name`, and `get_object_info`
  has no `-location` at all. `-name` and `-location` are mutually exclusive; the argument is a
  *node object*, so `[get_nodes -nowarn <name>]` first. 33 ms per hundred.
- **Fanout:** `get_node_info -fanout_edges <one node>` → edge ids → `get_edge_info -dst <edge>`.
  `get_fanouts` exists but its filter form is not obvious; three attempts returned zero.
- **`string match *D[0-9]*` is a Tcl command substitution** — `invalid command name "0-9"`. Brace
  every pattern: `string match {*D[0-9]*} $name`.
- Node names contain `[`/`]` and `|`, so quote or brace them everywhere they are not a bare word.
- `puts` inside a script does not reach the log; write the report to a file.
- A failed `read_sdc` leaves the fitter to run without constraints and then report
  `Can't fit design in device` — the SDC error is the real one, scroll up.

## Constraints that do nothing

- **`set_clock_uncertainty` takes the value last**, one clock per call:
  `set_clock_uncertainty -setup -to $clock 0.150`. Any other order is
  `More than 1 positional argument specified`.
- **Do not invent the value.** 150 ps looks modelled and is a number somebody liked — strictly
  worse than an absent term. `derive_clock_uncertainty` asks Quartus what its own clock model
  implies; measured on this design it changes slack by **0.000 ns**, because nothing tells the tool
  what the cartridge oscillator does. That zero is the honest state: mechanism present, input
  missing.
- **`set_false_path -from A -to B` only helps if the worst path crosses that pair.** Two attempts
  measured exactly 0.000 because the reported `from` was not what I assumed — read `map path`'s
  *from* node before constraining anything.
- **`-through [get_cells *decide*]` matched nothing** and the fit came back byte-identical. If a
  constraint changes nothing at all, it did not apply; remove it rather than ship decoration.
- The false path that *did* work is a claim about the FSM: `writing = at_issue && is_store` and the
  protected address is `pc` only when `at_fetch`, so the two ends are never live together. When
  writing such a line, also write what would invalidate it.

## Memory inference

M10K needs a **registered read whose register has no reset**. A preloaded BRAM gives Quartus
`(276007) RAM ... uninferred due to asynchronous read logic` and 65k flops per window instead.
Check with `soc map memory`; `Info (276014)`/`Info (276007)` in the fit log name the reason.

## Settings worth touching, and which are not

- `FITTER_EFFORT "AUTO FIT"` vs `"STANDARD FIT"`: the reference manual says Auto Fit minimises
  compile time *while still achieving timing*, and **for difficult designs both use maximum
  effort**. A failing design gains nothing from switching.
- `FITTER_AUTO_EFFORT_DESIRED_SLACK_MARGIN` asks Auto Fit for extra margin — again only meaningful
  when Auto Fit is choosing to stop early, which it is not for a failing design.
- `PHYSICAL_SYNTHESIS_REGISTER_RETIMING ON` measured **better than OFF** here (−6.6 vs −10.4 ns).
  Retiming is not the enemy; it re-forms a cone the source had split, which is a source problem.
  `set_instance_assignment -name PRESERVE_REGISTER ON -to <register>` pins one boundary — and does
  nothing if the critical path does not cross that register.
- `SEED` was swept, not assumed: seeds 1–4 gave **−2.926 / −3.195 / −3.241 / −3.089 ns**. The
  default (seed 1) was the best of the four, and the whole spread is 0.32 ns against a 2.9 ns
  deficit — an order of magnitude short. A seed sweep is worth running when a design misses by a
  few hundred picoseconds; it is not a lever for 18%. `board/sweep.sh` does it in N fits.
- `MAX_CORE_JUNCTION_TEMP 85` with `TIMING_ANALYZER_MULTICORNER_ANALYSIS ON` means slow and fast
  models are both checked. Hold was +0.443 ns when setup was −2.926: setup fails first, hold is
  thin.

## The fanout column is the diagnosis

The paths report's sixth column is the fanout of every cell the signal crosses. Two rows from this
design's worst path explain more than any aggregate:

    5.966  0.625  LABCELL  pmp_address[5]~17        ← 65 fans
    8.253  2.287  IC       LessThan17~11|datae       ← the wire to reach all of them

A 65-fanout net pays ~2.3 ns on one interconnect hop before it does any logic. **Duplicating the
source signal** (`let a = x; let b = x;` per group of comparators) is what the fitter will not do at
that fanout and the source can.

That also invalidated a tempting aggregate: a scatter of hop-distance against delay said "distance
is not the cost" (correlation −0.52), while the per-element rows said the two biggest items are a
high-fanout wire and a final hop. **Read the per-element report before drawing a conclusion from any
summary**, including one you computed yourself.

## A dead term is still a wire

`at_act && at_check` is never true. The fitter cannot know two phase bits are exclusive, so it keeps
the cone. `faulting = exception || pending || access_denied` therefore put the sixteen-region PMP
compare tree into every enable in the core — `csr_writing` alone drove **47 sinks**: all sixteen PMP
entry write enables, the dataram, the framebuffer and the bram. Fourteen of twenty violated paths
ended on it. Dropping the term is not an approximation; in `act` the tree's answer is always false.

    slack  -2.653 -> -2.549 ns        registers 4,320 -> 3,706

The lesson generalises: a `&&` between signals that are never both high is free logic to a
simulator and a real route to the fitter. When a phase gates a term, gate it at the source.

**Why the fitter cannot see it.** Spade lowers `match state { Phase::Act => true, _ => false }` to

```verilog
assign _e_33566 = __n2[2:0] == 3'd2;          // state == Act
always_comb begin
    priority casez ({_e_33566, _e_33567})
        2'b1?: \at_act = 1'd1;
        2'b01: \at_act = 1'd0;
        2'b?:  \at_act = 1'dx;                // don't-care default
    endcase
end
```

— a `priority casez` whose default is `x`. Quartus widens each predicate's don't-cares
*independently*, so the exclusivity the enum encodes is gone before the minimiser sees it. This is
not a fitter deficiency to work around; it is a fact about the lowering.

So the rule is enforced in the source, by a test: [`fsm.rs`](../../../riscv/soc/src/fsm.rs)
`no_conjunction_names_two_phases` walks every `let`'s cone (stopping at registers, because a flop
is a boundary) and fails if a clause gated by one phase reaches another. It catches the
three-hop form — `csr_writing → faulting → access_denied → checking_data` — at `make verify` time,
for free, instead of after a fit.

## Split a wide check where the address is made

`request_addr → add → sixteen 33-bit tests → sixteen-deep priority → mux → pc_q` was 10 levels and
1.085 ns short; the compare and the chain were ~2 ns each, end to end in the cycle that had to reach
the pc. `core.spade` now builds `hits` and `whole` as **registered vectors in `act`**, where `target`
and `access_size` are made, and `check` is left with `pmp_match::settle` — the priority select alone.

    slack  -2.549 -> -1.568 ns        fmax 62.03 -> 66.51 MHz        CPI 4.37 unchanged
    ALMs    7,725 -> 7,832            registers 4,320 -> 4,442

It costs 32 flops and no cycle, because a cycle that issues a load is never a cycle that writes a
PMP CSR — `hold_regions` cannot move between `act` and `check`.

**That argument does not hold for the fetch check, and the obvious fix does not rescue it.** `pc`
is not made in `act`, it *is* the address, so registering its predicates means sampling
`target_pc` in the cycle the fetch is *issued from* — which is the same cycle a `pmpcfg` write
lands. Making `hold_regions` zero-lag does not help either: the write lands at the edge *after*
the predicates were sampled, so any registered copy misses it by construction. The fetch check can
be made cheaper, not earlier. One cycle of extra visibility lag on a security check is not a trade
to make quietly for 1.5 ns.

After the split all twenty paths are one shape — `pc → compare → priority → mux → pc`, every one
`fetch_fault` — which is the map saying there is exactly one cone left.

## PMP is the design's dominant cost — measure it, do not re-derive it

Known before this file's later entries, and the reason `CRAWDAD_WITHOUT` exists. Current numbers,
for the record rather than as news:

| | with PMP | without PMP |
| --- | --- | --- |
| slack | −0.849 ns | **+0.015 ns — meets 74.25 MHz** |
| ALMs | 5,891 | **2,317** |
| registers | 4,756 | 1,789 |

**Set the flag on the whole script**, `CRAWDAD_WITHOUT=pmp ./board/quartus.sh` — `quartus.sh` runs
`build.sh`, which re-renders the views, so a flag given only to `make machine` is overwritten
before the fit and both fits come back identical.

A dual-port memory does **not** make PMP cheaper. The check reads all sixteen regions in one
cycle, which is why the table is 1,072 flops: a dual-port BRAM returns two rows per cycle, and
storing it transposed (sixteen `start` values in one word) exceeds M10K's 40-bit port. Dual port
buys two independent readers; the matcher needs sixteen simultaneous ones. The lever here is
*how many regions the machine implements*, not how to make sixteen free.

The running record of every experiment — what won, what lost, and the numbers for both — is
[docs/JOURNAL.md](../../../docs/JOURNAL.md). Read it before spending a fit.

## Two bus ports work, and the throughput they buy is not worth the clock

Spade's `Memory` is **already dual-port capable** — no copying, no extern, no replication.
`read_memory` may be called twice on one `Memory`, and with a `reg` on each the Verilog is the
textbook pattern Quartus infers a true dual-port M10K from:

```verilog
logic[8-1:0] \m [16-1:0];
always @(posedge clk) if (wr) \m [addr_a] <= d;
reg [7:0] \x ;  always @(posedge clk) \x <= \m [\a];   // port A
reg [7:0] \y ;  always @(posedge clk) \y <= \m [\b];   // port B
```

It was built end to end: `DEVICE_OUT` grew `ready_b`/`rdata_b`, the four MMIO devices answer
`false` on B (a fetch to them is a fault, not a hang), the bus decodes two channels, the core has
two request/reply pairs, and five benches answer both. `make verify` 23/23, `make vsim` halts,
CPI median 4.00 → **3.40** — the prefetch that lost 7.9 ns on a shared bus is free on its own.

| configuration | slack | fmax | CPI | MIPS | ALMs | M10K |
| --- | --- | --- | --- | --- | --- | --- |
| one port (merged) | **−0.849** | **69.85** | 4.00 | 17.46 | 5,891 | 29 |
| two ports | −1.630 | 66.23 | 4.00 | 16.56 | 5,815 | 53 |
| two ports + prefetch | −3.239 | 59.86 | **3.40** | 17.6 | 5,554 | 53 |

The port split alone costs 0.78 ns — a second decode tree and a 231-bit wider reply path — and the
prefetch then adds 1.6 ns more while buying 15% CPI. `fmax / CPI` lands at 17.6 against 17.46: a
0.8% throughput gain for 2.4 ns of slack. Reverted.

**The lesson is about what MIPS is made of.** A 15% CPI win cannot pay for a 14% clock loss, and on
this design any datapath change of this size costs more than 14%. Throughput has to come from
something that is *also* shorter — which is what a real pipeline is, and why the next step is
stages, not prefetch.

Also worth knowing: `M10K` goes 29 → 53, exactly two blocks per byte lane. That is the real price
of a true dual port on this part, and it is affordable — the timing is what was not.

## Six experiments, six losses: the design is placement-bound, not logic-bound

Every principled change tried after `#89` was measured against the same −0.849 ns baseline and
every one came back worse:

| change | slack | levels |
| --- | --- | --- |
| decode the arriving word (`op_q`) | −2.453 | 8 |
| … + two-stage engine walk | −1.555 | 12 |
| prefetch `next` in `act` | −7.927 | 15 |
| prefetch `pc + 4` in `act` | −7.853 | 16 |
| engine with four ALUs | −1.883 | 11 |
| four ALUs + decode early | −1.883 | 11 |

The pattern is not the logic. Each change removed levels from a cone and each time the *reported*
path was a different one, at a *higher* level count, with area barely changed. That is placement
noise: the fitter re-solves the whole device when the register or LUT count moves, and this design
sits close enough to its limit that any perturbation lands worse.

**What that means for planning:** a slice's worth of RTL is not enough to move this design. Either
the change is large enough to restructure the datapath (a second bus port, which cannot be sliced
— it needs RAM replication, the bus, the core and three benches together), or it needs placement
control this container does not have. Small optimisations here are a coin flip, and the coins have
all come up tails.

The one exception worth remembering: the changes that *did* win — the dead phase term, the
`hits`-only fetch check, the shared region ALU — each **removed a whole cone or a whole block**,
not a level. That is the shape to look for.

## Prefetching an instruction is throughput for clock, and here the trade is bad

The machine is a multi-cycle sequencer, not a pipeline: `asking = at_fetch || at_fetched`, so no
instruction is in flight while another executes. An ALU op costs Fetch, Fetched, Act — three
cycles — and a load six. Measured CPI 3.12–4.54 over 24 programs, median 4.00.

So the obvious fix is to issue the fetch for the successor while `act` executes, which is
provably free on the bus (`valid` is raised only by `asking` or `answering`). It was built, it
works, and it is **not** in the design:

| | cycles per ALU op | CPI median | `vsim` halt | slack | fmax |
| --- | --- | --- | --- | --- | --- |
| as merged | 3 | 4.00 | 273,690 | −0.849 ns | 69.85 MHz |
| prefetch `next` | **2** | **3.40** | **261,881** | −7.927 ns | 46.74 MHz |
| prefetch `pc + 4` | 2 | 3.40 | 261,881 | −7.853 ns | 46.90 MHz |

MIPS is `fmax / CPI`: 17.5 as merged, **15.9** with the prefetch. A 15% throughput gain cost a 33%
clock loss, and the second variant — an adder on a register instead of the `next` mux — did not
help, which says the cost is not the address mux but the shared bus: putting the fetch address into
the same cycle as the datapath makes the bus decode part of the datapath's cone
(`instr → bus_decode → register file`, sixteen levels).

**What would make it pay** is a second port: code lives in `bram` and data in `dataram`, different
devices in different regions, so a fetch and a data access can be in flight together without
touching each other. That is a dual-port bus, and it is the prerequisite for the 3-cycle and
5-cycle paths here becoming 2 and 3 — not a tweak to this core.

## Shortening one cone hands the clock to the next one

After the engine landed at −0.849 ns the critical path was `instr → decode → csr_new → pmpaddr`.
Two fixes were tried, both principled, both measured, both **worse**:

| attempt | result | what happened |
| --- | --- | --- |
| decode the arriving word in the latch cycle (`op_q = decode(rdata)`) | −2.453 ns, 8 levels | removes three levels from every `act` cone and *works* — but the wall moved straight to the engine's walk, which the sharing had made the only copy of the arithmetic |
| … plus a two-stage walk (select into registers, then compute) | −1.555 ns, 12 levels, +464 ALMs | the extra 73 registers cost more placement than the select-then-ALU split saved |

Two lessons worth keeping:

- **A shared block concentrates its own path.** Sixteen copies of `regions_of` each sat near their
  own CSR register; one copy must read `addresses[trunc(at)]` through a sixteen-way select, so
  the walk got *deeper* even as it got smaller. Sharing buys area and costs depth — and the
  walk's depth is a real clock constraint even though its latency is not timed.
- **With no placement control, registers are not free.** Every attempt to break a long path with a
  pipeline register adds area, and area moves the fitter's choices everywhere else. −1.555 with
  twelve levels is a *worse-placed* design, not a worse algorithm.

The −0.849 configuration is the best measured state and is what is merged; the two experiments are
reverted. What would make decode-early pay is depth in the engine's walk *and* the placement to
absorb the registers, and the second is the one this container cannot give.

## The PMP is a block now, and the arithmetic is shared

The area measurement said `hold_regions` was 2,441 ALMs — more than every comparator in the
design — because `regions_of` is sixteen copies of `region()` (a shift, an XOR, two 33-bit adds,
three muxes) **rebuilt every cycle** for a value that changes only when software writes a
`pmpaddr`.

`pmp_match::engine` is that value's own block: sixteen region registers as the memory, **one**
`region()` as the ALU, and a cursor that walks the table after a write and reports `busy`. The
check is untouched — sixteen comparators still answer in one cycle, because an access cannot wait.

    slack  -1.394 -> -0.849 ns      fmax 67.29 -> 69.85 MHz
    ALMs    7,176 -> 5,891  (-1,285)  registers 4,132 -> 4,756

Two things made it work, and both are about the fabric rather than the algorithm:

- `reg(clk) r = if enable { next } else { r }` is a **synchronous load enable**, not a mux per bit,
  so sixteen registers can share one ALU's output. (`pmp.spade`'s `entry` is the same shape at 22
  ALMs.) The shared arithmetic is what the saving is; the enable is why it is not given back as
  1,072 muxes.
- The walk costs sixteen cycles and **must not start on the write's own cycle**: `configs` and
  `addresses` are the bank's registers and take the new value at the end of it, so starting then
  computes row 0 from the old CSR. The `pmp_faults` bench caught exactly that — a `pmpaddr` write
  that never took effect. The engine registers the write into `armed` and walks from the cycle
  after.

The stall is one row in `typestate::RULES` — `Arm { guard: "settle", to: State::Fetch }`, ahead of
`fetch_fault` — which is why the phase table being ordered data paid off here: the generated
`next_state`, `map typestate` and the phase-cone guard all picked it up.

## Three stages: the shape that finally beat the sequencer

    7-phase sequencer   69.85 MHz   9 levels   CPI 4.00   17.5 MIPS  5,891 ALMs
    2-stage             36.79 MHz  19 levels   CPI 2.59   14.2 MIPS  6,025 ALMs
    3-stage             56.27 MHz  14 levels   CPI 3.08   18.3 MIPS  5,925 ALMs
    3-stage, decode registered   59.92 MHz  13 levels  CPI 3.08  19.5 MIPS  5,862 ALMs
    3-stage, csr_writing fixed   61.86 MHz  12 levels  CPI 3.08  20.1 MIPS  5,879 ALMs
    3-stage, address reg + 2nd pc 62.88 MHz 12 levels  CPI 3.08  20.4 MIPS  5,792 ALMs
    3-stage, no PMP     67.54 MHz   9 levels   CPI 3.08   21.9 MIPS  2,509 ALMs

**The period is a function of the longest register-to-register path and nothing else here**:
19 levels / 27.18 ns, 14 / 17.77, 13 / 16.69, 12 / 16.17. About 1.1 ns per level, still climbing
at the margin. 74.25 MHz is a 13.47 ns period — two levels from where this now sits.

The two-stage rewrite won 35% on CPI and lost 32 MHz, because `data_allowed` gates `issuing` and
`issuing` is the RAM's write enable: sixteen regions of check were charged to a store whose
operands never touch a region. Splitting execute into D (decode, register read, address, PMP) and
E (execute, bus, writeback) hands the check its own cycle. Worst path is now E's decode fanout,
`xw_q[3] → decode`, 14 levels.

Four traps, each of which cost a fit or an hour:

- **`completes_mem` in the fetch's permission is a combinational loop through the bus.** `valid`
  ← `issue_fetch` ← `ivalid_free` ← `completes_mem` ← `ready` ← the bus's `valid`. Verilator
  prints it as `bus[51]`. Ask only about `completes_alu`, as the two-stage core did.
- **A D/E boundary register needs a load enable.** `reg(clk) x = value` takes D's *next*
  instruction every cycle while E waits for the bus; the register file filled with instruction
  words. `if d_load { value } else { x }`.
- **A fetch is never issued in the cycle before a memory instruction.** The two-stage got this
  free — freeing the boundary left the execution stage empty — and the extra stage leaves an
  instruction in it, so the fetch's reply lands on the same cycle as the data's and `rdata` is
  whichever the bus answered.
- **D holds while `pmp_engine.busy`.** Its answer is a register now, so latching it during the
  engine's sixteen-cycle walk freezes a half-rebuilt region set.

`CRAWDAD_WITHOUT=pmp ./board/quartus.sh` leaves `enabled() -> false` rendered. Every later
simulation then runs a core with the protection file compiled out, and the symptom is *PMP CSRs
trapping*, not "PMP is off". Run `make machine` after any such build.

`swim build` can say "spade.sv is up to date" after a source edit made in the same second as the
last build. `touch src/core.spade` first, or the bench is testing a netlist without the change.

## PMP: two compares beat a subtract, and its depth reaches the write enable

`{base, size}` with `(x -. base) < size` is the shorter *formula* and a longer *path*: two compares
in parallel are one carry chain each, a subtract feeding a compare is two adders deep.

    {active, start, end}   fmax 36.79 MHz  slack -13.712  19 levels  6,025 ALMs  3,801 regs
    {base, size}           fmax 33.18 MHz  slack -16.667  21 levels  5,963 ALMs  3,579 regs

Both pass 23/23 and all 47 PMP spec fixtures; the second is 1% smaller and 3.6 MHz slower. The
path report names the added element — `sp_whole_0|sp_wrapping_sub_1` sits in the worst path from
`instr_q[31]` to `ram_block1a0~porta_datain_reg13`.

**PMP is on the store-data path through an enable, not through data.** `data_allowed` gates
`issuing`, `issuing` gates `write`, `write` is the RAM's write enable — so all sixteen regions'
depth is charged to a store whose operands never touch a region. Fixing that is a scheduling
change (check a cycle earlier, which the deleted `Check` phase did) or a narrower compare
(`start >> 2` against aligned bounds), not a cheaper comparator.

In the two-stage core, `CRAWDAD_WITHOUT=pmp` measures the block at 36.79 -> 54.39 MHz, 19 -> 13
levels, 6,025 -> 2,482 ALMs. Nine tenths of the distance to 74.25 MHz is this block, so the next
move is fewer regions or a check a cycle early — not a formula.

## What the PMP costs, measured by leaving it out

`CRAWDAD_WITHOUT=pmp` renders `soc/core_pmp.spade` with `enabled() -> false`; the core's four
capability points fold and the matcher stops existing. Same kernel, same transcript, same halt
cycle (273,690), so the software does not notice.

| | PMP | no PMP | |
| --- | --- | --- | --- |
| ALMs | 7,176 | **2,338** | **−4,838 (−67%)** |
| registers | 4,132 | 1,765 | −2,367 |
| slack | −1.394 ns | **−1.159 ns** | +0.235 |
| fmax | 67.29 MHz | 68.37 MHz | +1.08 |
| levels | 8 | 9 | +1 |
| worst path | `mtval_q → dataram we` | **`instr → dataram datain`** | different cone |

Two things this settles:

- Production is **two thirds of the area** — the sixteen-region matcher is ~960 comparators and
  their registers — and barely a quarter of a nanosecond. It is not what is stopping the clock.
- Without it the wall moves to `instr → decode → the dataram`, nine levels deep and still 1.159 ns
  short. **The remaining deficit is the datapath**, not protection. Every experiment aimed at the
  fetch check (this whole file's path work) was aiming at 0.235 ns of a 1.394 ns gap.

The seam is four lines in `core.spade` plus a generated literal, which is the modularity claim
worth having: a capability the table declares can be removed by a build input, and the RTL folds.

## Every fitter lever measured on this design, and what each did

Baseline for all of them: `-1.394 ns`, 67.29 MHz, 7,176 ALMs, 8 levels.

| lever | result | note |
| --- | --- | --- |
| `MAX_FANOUT 64 -to "*sp_pc_q*"` | −2.070 ns, 9 levels | applied (fanout 1100 → 852) and worse: a duplicate register is still an LE |
| `PHYSICAL_SYNTHESIS_REGISTER_RETIMING OFF` | −2.138 ns | retiming is doing good here |
| `PHYSICAL_SYNTHESIS_REGISTER_DUPLICATION OFF` + `ROUTER_LCELL_INSERTION_AND_LOGIC_DUPLICATION OFF` | −1.903 ns, 10 levels | duplication is doing good here |
| `PLACE_REGION` | *removed* | not in this edition |
| LogicLock (`LL_*`) | *removed* | no subscription licence — see above |

So the settings are at a local optimum: every switch that looked like a lever made it worse, which
is itself the measurement. What is left is RTL.

The worst path, level by level, is 15.36 ns of data over eight levels — and **4.0 ns of it is pure
distance**: `pc` at X24–X28, a comparator at **X44**, and the result back to X25. Every `pc`
register copy is in X24–X28, so nothing local serves that comparator; the fitter spread the
matcher's ~960 comparator LEs across twenty columns. Without placement control that is the
fitter's call, and it has already duplicated `pc` about four times to cope.

## A narrower mux is not a shorter path

The PMP check answers in three bits (allow / no match / partial / permission) and the core only
ever reads `!= 0`, so splitting it into a one-bit gate plus a three-bit cause looked free. It is
not:

| shape | slack | fmax | ALMs |
| --- | --- | --- | --- |
| one 3-bit select, inline decision | **−1.394 ns** | 67.29 MHz | 7,176 |
| 1-bit gate + 3-bit cause, both present | −1.759 ns | 65.67 MHz | 7,329 |
| 1-bit gate only (the cause was dead logic) | −1.759 ns | 65.67 MHz | 7,329 |

Two things the second and third rows say. Removing the cause changed **nothing**, which means the
synthesiser had already deleted it — the core never read it, so it was never a cone. And the
one-bit select on its own was still slower: hoisting `permits_for` in front of the taps costs more
than the two mux bits it saves, because the extra AND per entry lands on the same cone.

The 3-bit answer is kept and the core derives the bit from it. Recorded rather than re-argued.

## Measure the cost of distance before moving anything

`soc map rate --fit output_files` regresses every wire on a path's `IC` row against the span
between the logic sites at its ends:

| | measured | meaning |
| --- | --- | --- |
| fixed cost per wire | **0.81–0.84 ns** | the LAB's own input route, paid before the wire goes anywhere |
| per column + row | **0.043–0.061 ns** | r² 0.70–0.78 over 124–130 wires |
| median wire | 3–7 columns | 1.0–1.4 ns |

The intercept is fourteen times the slope, which changes what a fix should be. The worst path
travels 45–56 columns and its wires cost 8.5–10.3 ns: **most of that is the count of wires, not
their length.** To buy 1.4 ns a placement move must remove ~25 columns — half the entire walk —
so placement is a weak lever here, and one *fewer logic level* is worth 1.2–1.4 ns.

Two experiments that followed from the old, wrong assumption, both measured and both reverted:

| lever | what happened |
| --- | --- |
| `MAX_FANOUT 64 -to "*sp_pc_q*"` on a 1,100-load `pc` | **applied** (fanout 1100 → 852, net renamed) and made it **worse**: −1.394 → −2.070 ns, fmax 67.29 → 64.36, +105 ALMs. Duplication multiplies endpoints; it does not shorten a wire |
| `PHYSICAL_SYNTHESIS_REGISTER_RETIMING OFF` | worse: −1.394 → −2.138 ns, fmax 67.29 → 64.08, −60 ALMs. It was measured better at a different design state; it is not better here |

What the first attempt got wrong is worth keeping: regressing the **arriving cell's** `incr` on
distance gave 0.017 ns per column and an **r² below zero** — a model worse than the mean. The
wire is the `IC` row; the `CELL` row that follows it is the destination's own logic. When a fit
comes back explaining nothing, suspect the sample before the fabric.

## One consumer, two producers: do not mux the operand

The access check served both a fetch and a data access by muxing the 32-bit address before the
sixteen-region compare tree. That mux's output then had to reach every comparator: **sixty-seven
loads on one net**, costed at 1.8-2.3 ns for a single interconnect hop. Duplication was already
enabled at every level; the fitter simply will not split a net that wide.

Running the whole check twice and muxing the *answer* instead took the net off the critical path
entirely:

    slack  -2.926 -> -2.662 ns      fmax 61.0 -> 62.0 MHz      ALMs 7,156 -> 7,734

The rule: when one consumer has many inputs and two producers feed it, pay for two consumers of
narrow output rather than one consumer with a muxed wide input. The area is real, the fanout is
worse.

## What the fitter cannot be told

Three settings that look like levers and are not, each settled by a fit rather than an argument:

- **`PLACEMENT_EFFORT_MULTIPLIER 4.0`** — the fit came back *byte-identical*. The docs say why:
  the value "cannot be directly increased to a value greater than 1.0". Use `OPTIMIZATION_MODE`.
  A byte-identical fit is never a stubborn design; it is a knob that never moved.
- **`FITTER_EFFORT "AUTO FIT"`** — the log says Auto Fit "may decrease Fitter effort to reduce
  compilation time". Pinning `STANDARD FIT` is worth 0.009 ns here: nothing, but it removes a
  variance source for free.
- **Register duplication** — `PHYSICAL_SYNTHESIS_REGISTER_DUPLICATION` and
  `ROUTER_LCELL_INSERTION_AND_LOGIC_DUPLICATION` were already ON. Check before blaming them.

The LogicLock syntax in this file is **`PLACE_REGION`**, one line, not the `LL_ORIGIN` /
`LL_ENABLED` / `LL_MEMBER_OF` family:

    set_instance_assignment -name PLACE_REGION -to "<inst path>" "X40 Y16 X50 Y30"

Box is lower-left to upper-right inclusive. It works, and it is verifiable: after the fit, grep
`ap_core.placement.rpt` for where the instance landed. If it did not move, the assignment did not
apply. Ours moved the PMP bank X25 -> X32 and bought nothing, because the twelve worst paths all
started somewhere else. **Constrain the path's actual endpoints, not the thing you were looking at.**

## Measure how far a module sprawls before blaming its logic

`placement.rpt` answers a question no timing report does: how big a box the fitter put a module in.

    awk -F'\t' '/sp_check_regions_1/{print $1}' ap_core.placement.rpt \
      | grep -oE "X[0-9]+_Y[0-9]+" | sed 's/X//;s/_Y/ /' \
      | awk '{if($1<mnx||NR==1)mnx=$1; if($1>mxx)mxx=$1; if($2<mny||NR==1)mny=$2; if($2>mxy)mxy=$2; n++}
             END{print "cells",n," X",mnx,"..",mxx," Y",mny,"..",mxy}'

The PMP matcher: **484 cells over X2..X41, Y10..Y36** — most of the die, at 42% utilisation. Ten logic
levels, ~1.5 ns each, and routing is the whole cost. A path-level waterfall says "compare 2.1 ns";
this says *why*, and it is not the comparator.

## Placement is not available in this container

Both placement spellings were tried against the worst path, and **neither can work here**:

| syntax | what Quartus says |
| --- | --- |
| `set_instance_assignment -name PLACE_REGION …` | `Assignment "PLACE_REGION" is not supported in this edition of the Quartus Prime software -- removing assignment` |
| `LL_ENABLED`/`LL_WIDTH`/`LL_HEIGHT`/`LL_ORIGIN` + `LL_MEMBER_OF` | accepted when written, then `Critical Warning (140003): Current license file does not support LogicLock regions. The Quartus Prime software removes all the LogicLock regions in your design automatically` |

The second one is the dangerous kind: `set_*_assignment` succeeds, the QSF keeps the lines, and the
fit comes back **byte-identical** because the region was deleted after being read. That is the same
symptom the section below attributes to an unmatched `-to` pattern — so read the log for `140003`
and `292013` before concluding that a pattern missed. This container has no subscription licence.

**What this means for every placement experiment recorded in this file:** the ones that "moved the
PMP bank X25 -> X32" cannot have been LogicLock, because LogicLock does nothing here — the movement
was the fitter's own, and the region was a no-op. Treat any placement claim in a pre-`140003` note
as unproven.

Without placement control, the fitter decides geometry and the only lever left is **RTL**: fewer
levels, fewer comparators, fewer wires. Budget a fit for each and measure.

## `-to` must match, and a silent miss looks exactly like a stubborn design

`PLACE_REGION` (and every `-to`) is a **pattern match**: an unmatched one is accepted, stored, and
does nothing. Four fits came back byte-identical before that was obvious. Wrong forms tried, all
no-ops: `*sp_check_regions_0*`, `...|sp_check_regions_1`, `...|check_regions:sp_check_regions_1`.

**Verify before spending a fit.** Do not infer from a placement change: the fitter moves things on
its own, so a moved cell is not proof the assignment applied. If two fits are identical to the
digit, the assignment did not match — that is settled, stop rephrasing it.

## Placement: check where things already are

Before constraining, look at `ap_core.placement.rpt`: on this design the check's chain already ends
at (29,15) and `bram` is at (30,14) — adjacent. The 1.518 ns into the RAM is the block's own setup,
not a hop that a region constraint could shorten. A logic block next to its memory is LogicLock's
textbook case and it was already true.

## Reading the result

- `soc map timing` prints slack and fmax per clock. **fmax is the honest number**: this design's is
  61.00 MHz, so it is correct at any clock up to that and fails only because the board supplies
  74.25.
- Setup slack must be **≥ 0**; there is no error band. Negative means the tool cannot guarantee the
  register captures its data at the corners analysed.
- If the design is 18% short, the fix is not a nudge: it is four of ten logic levels, or the
  placement (`map die` shows how much is routing), or fewer comparators.
