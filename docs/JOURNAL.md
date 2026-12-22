# The journal

What was tried, what it measured, what it cost. The point is that a fit takes nine minutes and a
hypothesis takes none, so the expensive half is worth writing down — including, especially, the
experiments that lost.

**Read this before starting a slice.** Every row below is a fit that has already been spent.

The metric is **clock × features × footprint**, not clock alone. A change that buys 15% CPI and
costs 24% fmax is a loss even though both numbers moved the "right" way in isolation.

## The shape of every result so far

| shape of change | outcome | count |
| --- | --- | --- |
| remove a whole cone or a whole block | **won every time** | 3 of 3 |
| shave a level, add a register, add a pipeline stage | **lost every time** | 8 of 8 |
| fitter setting (fanout, retiming, duplication, region) | **lost or no-op every time** | 5 of 5 |

That is the planning rule. If a proposal removes one cone, a block, or a whole phase, it has a
chance. If it rearranges one, it does not — this design is placement-bound, and any perturbation
of area lets the fitter resettle somewhere worse.

## 2026-12-07 — the session that closed 69% of the gap

Baseline at the start: `-2.653 ns`, 61.00 MHz, 7,725 ALMs, 4,320 registers, CPI 4.37.

### Won

| change | slack | fmax | ALMs | why it worked |
| --- | --- | --- | --- | --- |
| `faulting` no longer includes `access_denied` | −2.653 → −2.549 | 62.03 | 7,725 | `at_act && at_check` is never true, but Spade's `casez` lowering hides that from the fitter, so the whole 16-region compare tree sat in the cone of every write enable in the core |
| fetch check is `hits` alone | −2.549 → −1.394 | 67.29 | 7,725 → 7,176 | every bound and every fetch is 4-aligned, so `pc+4 <= end` follows from `pc < end`; `whole` was a question with one answer, duplicated |
| PMP region table gets one ALU | −1.394 → **−0.849** | **69.85** | 7,176 → **5,891** | `regions_of` is sixteen copies of `region()` rebuilt every cycle into a register bank that only changes on a CSR write; one ALU plus a cursor is the same value for a quarter of the arithmetic |

### Lost, measured, recorded so as not to be tried again

| change | result | what it taught |
| --- | --- | --- |
| `MAX_FANOUT 64` on the 1,100-load `pc` | −2.070 | it *applied* (fanout 1100→852) and still lost: a duplicate register is a duplicate LE, and the wire did not get shorter |
| `PHYSICAL_SYNTHESIS_REGISTER_RETIMING OFF` | −2.138 | retiming is doing good on this design at this shape |
| `REGISTER_DUPLICATION OFF` + `ROUTER_LCELL_INSERTION ON→OFF` | −1.903 | duplication is doing good |
| `PLACE_REGION` | *removed by Quartus* | not supported in this edition — silent, fits come back identical |
| LogicLock `LL_*` | *removed at fit time* | `140003:` no subscription licence. **All placement is unavailable in this container.** |
| decode the arriving word (`op_q`) | −2.453 | correct and level-saving, but hands the clock to the engine's walk, which sharing had made the only copy |
| … plus two-stage engine walk | −1.555 | 73 more registers cost more placement than the split saved |
| prefetch on the shared bus (`next`) | −7.927 | the fetch address entered the datapath's cycle through the same decode |
| prefetch on the shared bus (`pc + 4`) | −7.853 | so the cost was the bus, not the address mux |
| engine with four ALUs | −1.883 | four ways of select is two levels; the arithmetic was not the wall |
| four ALUs + decode early | −1.883 | the pair is no better than either |

### Instruments built

| tool | what it answers |
| --- | --- |
| `soc map rate --fit <dir>` | a wire costs **0.836 ns + 0.061 ns/column** (r² 0.70). Distance is 40% of routing, so placement is a weak lever and one fewer level is worth 1.2–1.4 ns |
| `CRAWDAD_WITHOUT=pmp` | renders `enabled() -> false`; the matcher folds away |
| `soc map typestate` | attributes paths by what a walk *carries*, so a merged launch register does not lose the attribution |
| `fsm::no_conjunction_names_two_phases` | refuses a `let` gated by one phase that reaches another — it caught a bug written by the person who wrote the guard, in the same session |
| `views/core_pmp.rs` | the decision's vocabulary as const fns in `isa::pmp`, rendered into the RTL (`permission_bit`, `code`, `settles`, `decides`, all with tests over 256 configs and 65,536 masks) |
| `views/core_phase.rs`, `core_csr.rs`, `core_cause.rs` | the phase alphabet and transition from `typestate::RULES`, the CSR addresses from `isa::Csr`, the `mcause` codes from `isa::CAUSES` — `core.spade` declares data no more |
| `make vsim` fixes | the budget was 100k cycles against a 222,751-cycle program, and the image was stale because `run.sh` did not regenerate it |

## 2026-12-08 — the dual-port bus

Built end to end and reverted. The finding that sized it: **Spade's `Memory` is already
dual-port capable** — `read_memory` twice on one memory, a `reg` on each, and the Verilog is the
pattern Quartus infers a true dual-port M10K from. No replication, no extern.

| configuration | slack | fmax | CPI | MIPS | ALMs | M10K |
| --- | --- | --- | --- | --- | --- | --- |
| one port (main) | **−0.849** | **69.85** | 4.00 | 17.46 | 5,891 | 29 |
| two ports | −1.630 | 66.23 | 4.00 | 16.56 | 5,815 | 53 |
| two ports + prefetch | −3.239 | 59.86 | **3.40** | 17.6 | 5,554 | 53 |

Two ports cost 0.78 ns on their own (second decode tree, 231 wider reply bits). The prefetch then
buys 15% CPI for 1.6 ns more. Within 1% of the starting MIPS for 2.4 ns of slack and double the
M10Ks — reverted.

Two bugs it caught, both "a level handshake mistaken for an event": `ready_b` re-latched the
instruction just executed (fixed with a `have_word` register), and `instr_pc` still latched on the
data port's `ready`, so `mepc` recorded 4 and the trap handler looped.

## Known before this journal started

- **PMP is the dominant cost, and the toggle exists for that reason.** `CRAWDAD_WITHOUT=pmp` on
  today's design: **+0.015 ns — meets 74.25 MHz**, 2,317 ALMs against 5,891, 1,789 registers
  against 4,756. PMP is ~61% of the footprint and the only measured change that closes the gap
  outright. It is a *feature*, not a bug: the design decision on the table is how many regions to
  implement, not how to make sixteen free.
- A dual-port memory does **not** make PMP saner. The check reads all sixteen regions in one
  cycle, which is why the table is 1,072 flops: a dual-port BRAM returns two rows per cycle, and
  storing the table transposed (sixteen `start` values in one word) exceeds M10K's 40-bit port.
  Dual port buys two independent readers; the matcher needs sixteen simultaneous ones.
- Placement is unavailable in this container (both syntaxes), so every geometry result above is
  the fitter's choice, not a constraint.
- The core is a **sequencer, not a pipeline**: `asking = at_fetch || at_fetched`, so an ALU op
  costs three cycles and a load six. CPI median 4.00. A real pipeline is the only change that
  improves throughput *and* timing at once, and it is stages, not prefetch.

## 2026-12-08 — the honest audit: what this core is, and the three options left

Eleven of fourteen experiments lost. The three that won all removed redundancy, and the wins are
now exhausted — what is left is not a bug but the *shape* of the machine. Written down so it is
not rediscovered at the cost of another week of fits.

### What the core actually is

A seven-phase sequencer that retires **one instruction at a time**, talking to a bus that answers
per word, with decode, control and the CSR write data all in the cycle that has to reach a
register:

| evidence | where |
| --- | --- |
| `asking = at_fetch \|\| at_fetched` — a fetch is a request/response, not a stream | `core.spade` |
| `Check`, `Issue`, `Waited`, `Drain` exist to paper over a bus answer that arrives a cycle late; `Drain` is a settle cycle | `typestate::RULES` |
| `faulting = exception \|\| pending \|\| access_denied` — an AND of two phase bits that can never both be high, costing 1.5 ns | fixed, `1fb0a6aa` |
| `exec` decodes the word *again* (`let op = decode(word)`, `let immediate(word)`) while the core decodes separately | `views/exec.rs` |
| eight `port()`s driven by `set` at the bottom: values that are one enum spread over wires | `core.spade` |

CPI median 4.00. Three cycles for an ALU op, six for a load.

### What the remaining 0.849 ns costs, by option

| option | clock | CPI | MIPS | ALMs | work | gives back |
| --- | --- | --- | --- | --- | --- | --- |
| today | 69.85 | 4.00 | 17.5 | 5,891 | — | — |
| **fewer regions** (16 → 8) | ~74 (est.) | 4.00 | ~18.5 | ~4,700 | a day: the sixteens are literal arrays in `pmp_match`, `pmp_bank`, the engine and five benches | a **feature** |
| **two-stage** (the plan that already exists) | ~70–80 | ~1.1 | **~30** | similar | a week, red in the middle | nothing — it is the fix |
| five-stage | ~80+ | ~1.0 | ~35 | +forwarding | a month | nothing, but three hazards to debug |
| slower core clock (PLL, 61.875 MHz) | 61.875 | 4.00 | 15.5 | 5,891 | an afternoon | the clock goal, at the cost of the clock |

**The two-stage row is not a new proposal — it is what `docs/CPU.tmpl.md` already says**, under
"Microarchitecture", with the five-stage row rejected in it for the same reason this journal would
now: forwarding and a hazard unit are a month for ~2× on a machine with no caches. Reading the
plan first would have saved proposing a five-stage rewrite.

Option three is the one to be suspicious of: it meets "timing" by lowering the target, and it is
the only row where MIPS goes backwards.

### The decision that is not mine

`74.25 MHz` is the carrier's pin, not a requirement — the kernel derives its timing from
`Core::CLOCK.hz()`, which is table data, so a PLL rate is a one-line change plus a fit. If the
product needs PMP *and* 74.25, the choice is between a feature cut (8 regions) and a rewrite
(pipeline). If it needs neither imminently, the pipeline is the only change that improves clock,
features and footprint together, and it should be the next slice instead of the next experiment.

### What a pipeline would actually replace, not add

The eight failed experiments all *added* registers around the sequencer. A pipeline *deletes* it:
`Fetch`/`Fetched` become one stage reading a fetch FIFO; `Act` splits into decode and execute
registers; `Check`/`Issue`/`Waited`/`Drain` collapse into one memory stage; the seven-phase FSM
becomes a two-state stall/flush machine. That is a removal of a block, which is the only shape
this journal has ever recorded as a win — and it is why the failed attempts failed.

## 2026-12-08 — the two-stage core, which the manual said to build

`docs/CPU.tmpl.md`'s microarchitecture table picked **two-stage** before there was a core to
measure, and the multi-cycle machine got built instead. This is the table's answer, finally.

| | before | after |
| --- | --- | --- |
| stages | 7 phases, one instruction at a time | 2: fetch, then execute/memory/writeback |
| CPI (median of 24) | 4.00 | **2.59** |
| `make vsim` halt | 273,690 | **256,288** |
| gate | 22 / 22 | 22 / 22 |

`A` issues the fetch for `pc` and captures the word a cycle later; `B` executes it. `Fetch` and
`Fetched` are one stage; `Act`, `Check`, `Issue`, `Waited` and `Drain` are the other.

**There is no forwarding network, because there is nothing to forward from.** A `port()` in Spade
is a *wire*, not a register: the register file's write is visible the cycle it is decided, so the
next instruction reads it from the array. The first attempt forwarded from the write port and
Verilator called it circular combinational logic — which was the compiler telling me the port was
not what I had assumed.

**Seven bugs, every one found by a bench.** The one worth the entry:

> **`bwait` outlived a trap.** A load issued, the timer interrupt arrived the next cycle, the
> redirect cleared `ivalid` and left `bwait` set — and every later memory access saw a busy bus and
> waited for a reply to a request nobody had issued. The machine ran a bss clear, a fill loop, and
> then sat in a spin loop for 400,000 cycles.

That is exactly the lease the model says cannot exist: a borrow that outlives its holder. `lease`
was written the same day, and `redirect` is its `cancel`. The type would have refused the first
version; the bench found it instead, by symptom, which cost an hour of probing pc and targets.

**The plan-level lesson:** the seven phases were not doing seven phases' worth of work. `Fetched`
waited on the bus, `Check` existed because the PMP cone was too long for `Act`, `Issue`/`Waited`/
`Drain` were a handshake plus a settle cycle. Removing the machine removed four of them.

## 2026-12-08 — the architectural properties, which the differential benches cannot see

Every bench so far compares the RTL to the simulator. That catches a core that disagrees with its
model and *cannot* catch a rule both get wrong, because both were written from the same table —
and the seven bugs above were exactly that shape: the model agreed with the core about a bus that
could stay busy forever.

So the properties are now data. `riscv/soc/src/views/arch.rs` holds one row per invariant — a
guard, a condition, and the bug it would have caught, in the words of a bug that happened — and
`make machine` renders them into `riscv/build/generated/bench/arch_props.vh`. `tb_arch.v` runs a
generated program through the core and calls `arch_check` on **every cycle**.

| | |
| --- | --- |
| properties | 13, over 17 `CoreOut` signals |
| checks per program | 39,999 (one per cycle, 40,000 cycles) |
| programs in the gate | 16 seeds × 32 instructions |
| gate | 23 / 23 |

What the fix cost, measured three ways:

| netlist | fmax | levels | ALMs |
| --- | --- | --- | --- |
| before the arch work | 36.82 MHz | 19 | 5,872 |
| `strb` **and** `wdata` gated | 36.20 MHz | 20 | 5,779 |
| `strb` gated, `wdata` left (shipped) | **36.79 MHz** | 19 | 6,025 |

The `wdata` gate was the 0.6 MHz: it sits on the RAM datain cone, whose start point is
`fwd_addr[3]`. `strb` reaches only `byteena`, which had slack.

**It found a real defect on the first seed.** `strb` was gated on `is_store` alone while `valid`
is `issuing || issue_fetch`, so during a *fetch* — a cycle where the port is carrying a read —
the strobes said a store was writing lanes. Harmless in this machine, because every device gates
on `valid` and `write` was already correctly low, and unfindable by any functional bench: nothing
observable changes. `strb` is gated on `issuing && is_store` now. `wdata` is deliberately left
ungated — gating it too costs 0.6 MHz on the RAM's datain cone, for a signal `strb` already
qualifies.

**It also caught my own spec, twice.** The first lane property asserted that data only occupies
the lanes the strobes select — false by construction, because the core sends `rs2v << lane` and
lets the strobes gate it. The replacement asserted the run starts at the address lane, and its
first form enumerated five strobe shapes and forgot the one-hot cases `sb` produces. Both were
found by the bench on a seed, in seconds, which is what a property is for.

**The proof that it covers different ground:** reporting a misaligned redirect (`pc_wdata:
target_pc + 2`) fails `pc-wdata-aligned` on the first seed and passes all 24 random programs of
the differential bench, which only ever compares final state.

Two ways the framework could lie, both closed:

- **A property about a signal that does not exist** is an always-zero wire and a check that passes
  by doing nothing. Every signal name is resolved against `views::bench::CORE_OUT` at generation
  time, so a typo is a build failure.
- **A property whose guard never opens** is the same lie one level up. Each one counts the cycles
  its guard held, and `run_arch.sh` fails if a property is guarded off in *every* program. That
  check immediately caught `order-increments-by-one`: it compared against the *previous cycle*
  rather than the previous retirement, and `rvfi_valid` is a pulse, so the guard never opened.

## 2026-12-08 — PMP as base and length: a negative result with a mechanism

The idea was the obvious one: `Region { active, start, end }` spends two 33-bit range compares per
region per access, and `(x -. base) < size` is one subtract and one compare. Store a length instead
of an end, drop the `active` bit into `size == 0`, done.

It is correct — 23/23 gates, all 47 PMP spec fixtures, the kernel's own PMP faults — and it is
worse where it counts.

| | `{active, start, end}` | `{base, size}` | |
| --- | --- | --- | --- |
| fmax | **36.79 MHz** | 33.18 MHz | **−3.6** |
| slack | −13.712 ns | −16.667 ns | −2.96 |
| levels | **19** | 21 | +2 |
| ALMs | 6,025 | **5,963** | −62 (−1%) |
| registers | 3,801 | **3,579** | −222 |

**The mechanism is in the path report, so this is not a guess.** The worst path in the restructured
fit runs

    instr_q[31] → decode → sp_wrapping_add_4 (target = rs1v + imm)
                → sp_whole_0|sp_wrapping_sub_1  (end -. base, the subtract this change added)
                → sp_whole_0|LessThan1~5 … ~32  (the compares)
                → ram_block1a0~porta_datain_reg13

Two compares in *parallel* against constants are one carry chain deep each. A subtract feeding a
compare is two adders deep, and eighteen of them sit behind the same address.

**Why PMP reaches the RAM's datain at all:** `data_allowed` gates `issuing`, `issuing` gates
`write`, and `write` is the RAM's own write enable. So the depth of the whole sixteen-region check
is on the store-data path even though a store's data never touches a region. That is the
interesting part of the result, and it means the lever is not a cheaper comparator:

- the check wants to happen **a cycle before** the instruction needs the answer — which is exactly
  what the deleted `Check` phase was doing, and what the two-stage rewrite gave back;
- or the compares want to be narrower, since every region bound is a multiple of four and
  `start < end` is `(start >> 2) < (end >> 2)` when `end` is aligned — 31 bits instead of 33, a wire
  shift and no adder.

Reverted. Sixteen comparators a region were the cheap shape all along; the cost is their *depth
relative to the write enable*, not their area.

**And here is what the block costs in this core**, which the restructure barely dented — one fit
with `CRAWDAD_WITHOUT=pmp`, same source otherwise:

| | with PMP | without PMP | |
| --- | --- | --- | --- |
| fmax | 36.79 MHz | **54.39 MHz** | +17.6 (+48%) |
| slack | −13.712 ns | **−4.919 ns** | +8.79 |
| levels | 19 | **13** | −6 |
| ALMs | 6,025 | **2,482** | **−3,543 (−59%)** |
| registers | 3,801 | 1,807 | −1,994 |

Nine tenths of the distance to 74.25 MHz is this one block. The core is a 2,482-ALM machine that
meets nothing, plus a 3,543-ALM protection unit that is worth 17.6 MHz — so the next PMP move is
not a better formula. It is either fewer regions (the feature cut: 8 instead of 16 halves the
comparator count and the register file), or a check that happens a cycle early instead of in the
cycle that issues.

## 2026-12-08 — three stages: the check gets its own cycle, and the machine gets faster than the sequencer

The two-stage core was 32 MHz slower than the sequencer and the reason was in the path report, not
in the pipeline's depth: `data_allowed` gates `issuing`, `issuing` gates `write`, and `write` is
the RAM's write enable, so all sixteen regions of the protection check were charged to a store
whose operands never touch a region. Splitting execute into **D** (decode, read the registers,
form the address, ask the PMP) and **E** (execute, use the bus, write back) gives the check its
own cycle and puts the store's bytes on a register.

| | sequencer | two-stage | **three-stage** |
| --- | --- | --- | --- |
| fmax | 69.85 MHz | 36.79 | **56.27** |
| levels | 9 | 19 | **14** |
| CPI | 4.00 | 2.59 | 3.08 |
| **MIPS** | 17.5 | 14.2 | **18.3** |
| ALMs | 5,891 | 6,025 | 5,925 |
| registers | 4,756 | 3,801 | 4,303 |
| gate | 22 | 22 | 23 / 23 |

**For the first time a pipeline beats the sequencer on the number the plan is about.** It is not a
rout: 11% more MIPS, and the clock is still 18 MHz short of 74.25. But the two-stage's 14.2 was
worse than not pipelining at all.

The worst path is now `xw_q[3] → decode` at 14 levels — E's decode fanning to fifty loads. Not a
memory access, not the protection file.

**Forwarding disappeared rather than appearing.** D reads the register file and E writes it at the
edge that ends E, so the instruction behind reads the array after the write has landed. The
two-stage core needed `fwd_en`/`fwd_addr`/`fwd_data` *because* the read and the write were the same
cycle. Three flops and two muxes deleted.

Five bugs, all found by benches:

- **A boundary register with no enable.** The D/E registers are `reg(clk) x = value` — so while E
  waited for the bus, D's *next* instruction kept overwriting them. The register file filled with
  instruction words (`x9 = 0x00909423`).
- **A fetch reply taken as a load's answer.** Same as the two-stage's problem, but the extra stage
  removes the invariant that used to prevent it: freeing the boundary used to leave the execution
  stage *empty*, and now it leaves an instruction in it. So a fetch is never issued in the cycle
  before a memory instruction, and `immediate` is left alone.
- **`completes_mem` in the fetch's permission closes a combinational loop through the bus.** The
  bus's `valid` comes from `issue_fetch`, the bus's `ready` comes back into `completes_mem`, and
  verilator says so: `bus[51]`. `d_free` asks only about ALU completion, exactly as the two-stage
  core did, and a memory access gives back the fetch slot that finished with it.
- **The PMP's answer latched during the protection block's walk.** D checked against a half-rebuilt
  region set, so a `pmpcfg0` write followed by a denied load let the load onto the bus. D now holds
  while `pmp_engine.busy`.
- **`xvalid` cleared whenever D had nothing to hand E**, which dropped an access that was waiting
  for its reply. It clears on completion instead.

**Two measurement traps, both of which cost a fit:**

- `CRAWDAD_WITHOUT=pmp ./board/quartus.sh` re-renders `soc/core_pmp.spade` with
  `enabled() -> false`, and nothing puts it back. Every later simulation then runs a core with the
  protection file compiled out — which shows up as *PMP CSRs trapping*, not as "PMP is off". Run
  `make machine` after any `CRAWDAD_WITHOUT` build.
- `swim build` said "spade.sv is up to date" after `core.spade` had been edited twice inside the
  same second. Its mtime check misses that. `touch src/core.spade` first, or check the hash — two
  bench failures were chased against a netlist that did not contain the change.

## 2026-12-08 — the string has a minimum length, and we are below it

packy's hypothesis, and the last three fits are the test: **more pipeline steps is easier to
route**, because each stage gets its own hardware instead of the whole datapath being crumpled
into one span.

| build | levels | fmax | period | ns per level |
| --- | --- | --- | --- | --- |
| two-stage | 19 | 36.79 MHz | 27.18 ns | 1.43 |
| three-stage | 14 | 56.27 MHz | 17.77 ns | 1.27 |
| three-stage, decode registered | 13 | 59.92 MHz | 16.69 ns | 1.28 |
| three-stage, `csr_writing` de-conjoined | 12 | 61.86 MHz | 16.17 ns | 1.35 |
| three-stage, address registered + `pc` split | **12** | **62.88 MHz** | 15.90 ns | 1.33 |

The fourth row is not a pipeline change at all: `csr_writing = writeback && is_csr` became
`completes_alu && is_csr`, which is the same function — a CSR instruction is never a memory op —
but it *states* the exclusion instead of asking the fitter to derive it through a `casez` with
`1'bx` defaults. One line, 1.94 MHz, and the level it removed was the protection answer reaching
the PMP bank's own write enable.

Three points, one variable, and it holds in both directions: **the period is a function of the
longest register-to-register path, and nothing else in this design moves it.** 1.9 → 1.0 ns per
level, and the last level was worth 1.08 ns — so the *marginal* level is still expensive, which is
the hypothesis surviving the test that would have killed it.

Extrapolating at ~1.1 ns/level: 74.25 MHz needs a 13.47 ns period, and we are at 15.90 after two
more fixes that are not pipeline at all:

- **the address is registered.** E was adding `rs1v +. imm` a second time, after D had already
  formed it for the protection check; the adder sat in front of the bus's decode and in front of
  every branch target. D's answer crosses the boundary instead of being recomputed.
- **`pc` has two flops.** Eighteen of twenty worst paths left `pc_q`, and two of its three
  consumers are thirty-two-comparator arrays. A second register with the same next value, used by
  nothing but the fetch check, gives the fitter two nets to place instead of one. That is the
  cheapest level in this journal — 1.02 MHz for two lines and no logic.

**Where the snake ends.** The worst path is now `xok_q → the bus's write enable → the RAM's
datain`, at 72 loads. `xok` reaching `valid`/`write`/`addr` is not a mistake to be removed: there
is one bus port, so the protection answer *must* gate the request. The only remaining structural
fix is registering the request, and the arithmetic says don't:

> a memory access is 2 cycles today (issue, reply); a registered request makes it 3. That is
> +0.33 on a CPI of 3.08, which needs fmax > 69.6 MHz just to break even on MIPS — and the request
> cone leaving the critical path is worth ~3 MHz, not 7.

So the next lever is not a level. It is **eight regions instead of sixteen** (halves the compare
tree and the 1,056-flop table, and the feature cut is already named in the audit), or a seed
sweep, or leaving it here at 20.4 MIPS — 17% over the sequencer.

The increment itself is the cheapest form of the claim: the D/E boundary now carries the *decode*
(`op`, `imm`, `rd`, `rs1`, `rs2`, the CSR field) instead of the instruction word, so E's cone
starts at a flop holding an `Op` rather than at thirty-two raw bits feeding a fifty-load decoder
fanout. Twenty of the twenty worst paths left that one register. `soc/exec.spade` grew a second
entry point over the same body — `run(op, imm, rd, pc, rs1, rs2)` — so nothing is duplicated and
`tb_exec` still tests the word interface.

CPI unchanged at 3.08: a wider boundary is not a longer pipeline, which is what makes this a free
3.65 MHz.

**The next conjunction to break is a synthesis one, not a logic one.** The new worst path runs
`xok_q` → `completes_mem` → `writeback` → `csr_writing` → the PMP bank's own write enable. A CSR
instruction is never a memory op, so the product is dead; but both facts come from the same `Op`,
and Spade lowers an enum to a `priority casez` with `1'bx` defaults, so Quartus cannot prove the
exclusion. Writing `csr_writing = completes_alu && is_csr` states the exclusion instead of asking
synthesis to discover it — the same lesson as `fsm::no_conjunction_names_two_phases`.

## 2026-12-22 — the core rebuilt from benched units

The 843-line monolith became a sequencer over four units — register file, byte lanes, CSR file,
retirement record — each with its own bench and its own oracle: the lanes against the simulator's
own `Ram`, the CSR file against `isa::Csrs` itself, the `mstatus` transitions printed from the model
the simulator's trap entry calls. Same entity signature, same `CoreOut`, so every whole-core bench
ran unchanged, and the gate grew from 23 steps to 27.

| | three-stage (the record above) | **rebuilt from units** |
| --- | --- | --- |
| fmax | 56.27 MHz | **60.77** |
| slack | — | −2.987 ns |
| levels | 14 | **12** |
| CPI (median of 24) | 3.08 | 3.08 |
| MIPS | 18.3 | **19.7** |
| ALMs | 5,925 | 5,858 |
| registers | 4,303 | 4,293 |
| gate | 23 / 23 | 27 / 27 |

The levels dropped by two because the CSR read mux and the lane arithmetic moved behind unit
boundaries; nothing else in the datapath changed, and the CPI did not move. A fit is only about the
source if the source was built — `quartus.sh` compiles first, and the netlist was 26 minutes old
against a 56-second-old fit.

**Two real bugs the unit benches caught, both invisible to the whole-core benches.** The old core
had no write arm for `mcause` or `mtval`, so a `csrw` to either did nothing while the simulator
wrote it — the differential benches agreed with themselves because the programs never read those
registers back. And the first stitch of the CSR file answered zero where the PMP bank answers, so
the bank's write-back of a pure `csrr` erased the register it read — a contract the monolith could
not even express, because its combine saw the PMP value inline. The unit takes the protection file
as an input now, and the bench drives PMP rows through the model to check it.

The random sweep at 48 ops fails seeds 22 and 50 **identically on the monolith** — `tb_random`
samples when the fetch pc passes the end, before the tail's writeback lands (#140). Inherited, not
introduced; the gate's 24×32 sweep passes on both.

The typestate table still describes the seven-phase machine both cores abandoned (#141). The
rebuild's plan said "extend `RULES` to the new phase alphabet"; the finding is that a two-stage
machine has no phase alphabet, and the honest options are to render the bus protocol it does have
or retire the machinery.

## Ideas, not results — 2026-12-09

Everything above this line is a fit. **Nothing in this section has been measured**, and the rule
for this file is one row per experiment with the number, so ideas live here in their own section
and are written as questions with what would falsify them. The distinction is the point: the
fifteen losses above are worth more than any of this, because they were paid for.

### Batshit architectures are single-variable ablations

Each of these violates exactly one assumption of the standard model. Read as experiments rather
than as products, they are the same move as a fit — hold everything else fixed, remove the thing
you think is free, see what happens to the number.

| machine | the assumption it violates | who it worked for |
| --- | --- | --- |
| Mill | the register file's read ports are the cost; results ride a rotating *belt* | nobody — no silicon |
| Itanium / EPIC | dynamic latency can be statically scheduled | nobody — the cautionary tale |
| VLIW DSPs (C6x, SHARC) | the same, where the latency really is static and the compiler owns the program | **yes** — the premise held |
| GPUs / SIMT | latency is hidden by prediction → hide it with thousands of threads | **yes, overwhelmingly** |
| TTA (transport-triggered) | the *move* is the opcode; the interconnect is the architecture | research only |
| Stack machines (Forth, picoJava) | naming operands is overhead | niche |
| Transputer | the network is the machine | niche; the idea became the NoC |

The pattern worth keeping: **a wild idea wins where its premise is forced, not where it is
elegant.** GPUs are the most successful architecture on earth because graphics and ML supply the
parallelism they assume. VLIW won in DSPs because a real-time audio schedule is genuinely static.
Where the premise was merely plausible, it died — and that is a statement about premises, not
about ambition.

### Itanium's rule, and where our line is

EPIC failed for one specific reason, and it is worth stating precisely because the smug version
teaches nothing: it bet the **ISA** on statically-knowable latency while memory's latency is
dynamic. The compiler had to predict cache misses; the hardware had to recover semantics when the
prediction broke — NaT bits, `check` instructions, recovery state. Both halves paid, and the
bundle encoding then locked the design in place for back-compatibility.

> **Never put a statically-scheduled bet in the ISA when the thing being scheduled has dynamic
> latency.**

The interesting part is that this machine is already on the safe side of that line and does not
spend it: `machine.rs` declares every device's latency (BRAM 1, MMIO 0), the validator enforces
it, and nothing reads it. That is the Mill's *premise* — deterministic, declared, no cache —
arrived at by accident.

Where it stops being safe is `sdram.spade`: latency that depends on bank state and refresh. Any
scheme that lets software assume a fixed SDRAM latency is the same mistake at pocket scale.

### The clock is a choice, and the board only offers two of them

Read out of the fit's own clock table (`ap_core.sta.rpt`), not from a comment:

| clock | period | frequency | drives |
| --- | --- | --- | --- |
| `clk_74a` | 13.468 ns | 74.25 MHz | **the whole machine** — core, bus, BRAM |
| `clk_74b` | 13.468 ns | 74.25 MHz | nothing yet; already its own async group |
| PLL out 0 | 81.359 ns | **12.29 MHz** | the video generator (`clk_core_12288`) |
| PLL out 1 | 81.359 ns | 12.29 MHz, 90° | the video generator |

The name `clk_core_12288` is *12.288*, not 122.88 — and the arithmetic agrees with the comment in
`core_top.v`: 400 clocks per line × 512 lines = 204,800 per frame, × 60 Hz = 12.288 MHz. It is a
320×240 pixel clock.

**So the only clock pressure in this design is the CPU.** The video has 81 ns to play with and the
PLL's outputs 2 and 3 are unconfigured — the constraint file lists async groups for clocks that
nothing drives.

That makes "move the CPU off 74.25" a real lever and a smaller one than it first looks:

- **±2 from what exists is useless**: 12.288 ÷ 2 = 6.144 MHz, 74.25 ÷ 2 = 37.125 MHz (12 MIPS,
  worse than the sequencer we replaced).
- **The PLL can multiply.** Its VCO is 602.41 MHz = 49 × 12.288, so 61.44 MHz is 5 × 12.288 and
  is a natural output for this PLL — where 74.25 is not, which is *why* the PLL is not already
  feeding the machine. Regenerating `mf_pllbase` with an output at 61.44 MHz is the change; it is
  a Megawizard edit, not a line of Verilog.
- 61.44 MHz is a 16.276 ns period against a 15.90 ns path: **+0.38 ns**, i.e. the machine closes
  and the 74.25 requirement evaporates without another fit.
- What it costs first: the console. `SocOut.tx` is `Option<uint<8>>`, packed with `halt` into 19
  bits and sampled by the APF bridge on `clk_74a` every cycle. A one-cycle `Some(byte)` is safe
  today only because both sides share a clock; across domains it tears. The crossing needs a
  handshake (hold `tx` until acknowledged, or a small FIFO) — a protocol change in `machine.spade`
  and `core_top.v`, and the ARM side is not simulated here, so it is the part to be careful about.

Two things this rules out, cheaply:

- **`clk_74b`** is the same 74.25 MHz. Splitting the bridge onto it buys isolation, not clock.
- **A ÷2 toggle flop** looks like one line and is a trap: `create_generated_clock` on a hand-made
  divider silently constrains nothing if the pin name is wrong, and the fit then reports a success
  that means nothing. If it is ever done, check `report_clocks` for the new clock at the frequency
  you asked for before believing any number that follows.

### The Mill's claim, which our own path reports make for it

The belt is not an aesthetic; it is a **naming cost** argument. A register file needs a wide read
mux per operand and a five-bit name fanned to a decoder; a short ordered queue read by position
is a shift, not a mux tree. Our fits spent the whole session finding the same thing from the other
end:

> 18 of 20 worst paths left one flop whose consumers are thirty-two-comparator arrays; `xok_q`
> drives 72 loads; the decoder drove 50.

**This core is fanout-bound, which is exactly the cost the Mill was built to remove.** Its cure is
not available to us — a belt shifts every value every cycle, and our binding constraint is
distance, not read ports. The transferable form is much narrower.

### What to steal

- **Spend flops to split nets.** Measured this session: two registers with the same next value,
  used by different consumers, bought 1.02 MHz for no logic. Worth trying as a *policy*: any net
  over ~40 loads gets a duplicate, in the source, not just in the fitter's retry.
  *Falsified if* a second split buys less than the fit noise (~0.3 MHz).
- **Spend the declared latency.** The core has no forwarding, so a load-use pair stalls; the
  table already says a BRAM answers in 1 cycle and MMIO in 0. Codegen that knew those numbers
  could space the pair and remove the stall without touching the hardware.
  *Falsified by* instrumenting the random programs: if load-use stalls are not a measurable share
  of CPI 3.08, there is nothing to win. That count is cheap and should be taken **before** any
  work.
  *Blocked by*: rustc will not emit it; this is assembly-side, so it helps the kernel's hand-
  written paths and nothing else. That is a much smaller prize than it first looks.

### What not to steal

- **The belt.** Wrong cost for this machine: it trades read-port muxes for a shift on every value
  every cycle, and we are not short of read ports.
- **Moving work from the hardware to the compiler.** Both Itanium and the Mill agree on the
  condition — it pays only when the compiler can see what the hardware knows — and the Mill's
  compiler *is* the product, which is why there is still no silicon.
- **Anything that hides latency with parallelism.** One in-order core, no threads, no caches: the
  premise is not merely absent, it is denied.

### The one sentence to keep

These architectures are worth reading as ablations — *what if this one thing were the bottleneck?*
— and our own fits are the same experiment with a number attached. We found the bottleneck is a
net with 72 loads on it. The Mill would recognise that instantly, and then offer a cure this
machine cannot afford.

## Ideas, not results — 2026-12-09, the second machine

Porting the kernel to the HiFive was expected to need a machine table entry and a linker script.
It needs two changes to the **seam**, and both were found by running rather than reading.

**The console's contract is a 16550's.** `hal::Console` is "write one byte at offset zero", which is
what a 16550's THR is. The FU540's UART wants a *word* write to `txdata`, and it has no `lsr`: the
"fifo full" bit is bit 31 of the same register. A byte-wide store to `0x1001_0000` — the exact
write the HAL specifies — **prints nothing at all**, which was measured on `sifive_u` rather than
assumed. So `Hifive::Uart` cannot be keyed `console` without the abstraction lying.

**The timer's contract is the Pocket's.** `hal::TimerPort` documents a fixed register layout. The
CLINT has `mtimecmp` at +0x4000 and `mtime` at +0xBFF8; the Pocket's timer has its own. One port
type cannot describe both, and the difference is not a rename.

**And there is no exit device.** That one is now fixed: `Soc::exit` is an `Option`, `seal` no longer
insists on a halt register, and a kernel that has none halts where it would have exited. A board
with no way to stop should not be forced to invent one — that was the abstraction, not the board,
being parochial.

The pattern is worth naming, because it is the one this journal keeps finding: **an abstraction is
only as general as the second machine makes it, and the second machine finds the leak in the layer
below the one you were porting.** The table generalised fine — regions, addresses, IRQs, latency,
all of it. What did not generalise is the *device contract* sitting on top of the table, which the
Pocket and the 16550 happened to agree about.

Both remaining changes are small and both are decisions about the seam rather than about either
board:

- `Console` becomes "write a byte" with the driver knowing the width, or the port grows a width.
- `Timer` becomes a trait over "read the counter" / "set the compare", with one implementation per
  layout.

Neither is a rewrite. Both are the kind of change that should happen while there are exactly two
machines to satisfy, not five.

## How to add to this journal

One row per experiment, in the table it belongs to, with the number and one sentence of why. A
loss is worth more than a win because a win you would try again anyway.

An idea with no number yet goes in **Ideas, not results**, with what would falsify it. A row in
one of the tables above is a claim that something was fitted; a paragraph in the ideas section is
a claim that something is worth a fit. Mixing them is how a journal stops being evidence.
