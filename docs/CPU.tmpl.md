# CPU — our own RISC-V, in Rust

The SoC ran on picorv32 until this change. It was a black box we could not see into, its
parameters cost us twice already (no `M`, no `C`, no `A`; a 25-bit address on a 26-bit part, and a
trap model that halts instead of vectoring), and every fault inside it looked like a fault in our
logic. The machine now runs on `riscv/src/core.spade` — a core we describe ourselves, and the
document you are reading is that core's.

The shape is the one that has worked all session: **one table, several views**.

## Why

- ✋ **ISA control.** {{isa}} now; M and A decode and trap until the multiplier and the
  read-modify-write bus land; C only if BRAM pressure is real.
- 🧬 **One description.** The decoder is generated for the RTL and the emulator from the same table,
  so they cannot disagree about what an instruction means.
- ⚡ **A fast oracle.** The instruction-set simulator runs the kernel on the host in microseconds —
  no Verilator, no bitstream — and doubles as the reference the hardware is diffed against.
- 🐞 **Debug we design.** PC and retirement exposed on the SoC output; later the trace ring.
- 🔌 **No shim.** No hand-matched port list, no `_i`/`_o` guessing, no vendor parameters.

## Shape

| layer | lives in | generated? |
|---|---|---|
| ISA table (families, encodings, discriminators) | `riscv/isa/src/lib.rs` | hand-written, const data |
| Decoder, encoder, disassembler | `riscv/isa` | read the table |
| ISS (register file, CSRs, reservation, `step`) | `riscv/isa` | semantics hand-written per family |
| Compressed decompressor | `riscv/isa` (`expand`) | hand-written shuffles, one arm per encoding |
| Hardware decoder (tag + immediate) | `riscv/src/soc/decode.spade` | yes, from the table |
| Test vectors | `riscv/bench/isa_vectors.vh` | yes, from the table |
| ALU | `riscv/src/soc/alu.spade` | yes — it is printed from `isa::alu` itself |
| Execute (one instruction) | `riscv/src/soc/exec.spade` | yes, and diffed against the simulator |
| Register file, memory, CSRs, traps, control | `riscv/src/core.spade` | hand-written, and diffed against the simulator |
| Pipeline control | not written | — |

**Status.** The ISS has M0, M1, M2, M3 and M4, and the hardware has all of it except the two
extensions it decodes and traps on: `core.spade` is a five-phase multicycle RV32I with Zicsr and the
standard trap model. `M` and `A` are rows in the table and illegal instructions on the silicon,
which is the honest arrangement — a retired-by-accident `div` is what the random bench found, and a
wrong answer is worse than a trap.

Three checks hold it up, and they are the ones a hardware team would ask for first:

- **Differential, directed.** `tb_core` runs one program through the core and through the
  simulator, comparing all thirty-two registers and the words the program stored.
- **Differential, random.** `soc random <seed>` generates a program from the families the machine
  implements, and `make random` runs hundreds of them against the simulator. It found the `div`
  and the `mtvec` bug in its first three seeds.
- **Static.** `make lint` runs verilator and yosys: no width mismatches, no inferred latches, no
  multiple drivers, no combinational loops.
- **Architectural.** `tb_arch` runs random programs and checks `riscv/soc/src/views/arch.rs`'s
  properties on every cycle: nothing traps and retires, `x0` reads zero, redirects are aligned,
  one retirement per step, the bus port is well-formed. This is the one check that does not need
  the simulator, so it is the only one that can catch a rule the core and the model both get
  wrong. A property names the bug it would have caught; a signal it names that `CoreOut` does not
  have is a build failure, and a property whose guard never opens fails the run.

The kernel boots on it in the SoC bench. The Cyclone V fit is not measured in this tree yet: the
carrier's top does not instantiate the machine.

The ALU is the first piece of the datapath, and it is the shape the rest will take — but the
Spade is no longer *generated from* `isa::alu`, it **is** `isa::alu`. The operators are written
once, over a word type (`riscv/isa/src/word.rs`), and that one body is everything the ALU has to
be at once: `Val` makes it the arithmetic the simulator executes, `Sym` makes each operator append
a node to a graph that `riscv/soc/src/expr.rs` prints as Spade, and the width is part of the word,
so `rv32` and `rv64` are two names for it rather than two copies of it. The word forms are the
proof: `addw` is thirty-two bits of arithmetic sign-extended back, which is one line at either
width because `half` and `widen` are the identity at thirty-two. A per-operator Spade string
cannot drift from the function, because there is no per-operator Spade string.

Two costs were paid for that, and they are the discipline the rest of the datapath inherits. A
symbolic word has no value to branch on, so a data-dependent `if` becomes `mux` — which is the
difference between code that describes a computation and code that describes a circuit. And
because `Word` is a trait, `isa::alu` is no longer a `const fn`, so its answers are checked by
`cargo test` rather than by the compiler; the immediate half of the table is still a build
failure.

Signedness never crosses into the hardware — `slt` flips the sign bit, `sra` fills with ones —
because the compiler would have to synthesise that anyway and this way the vectors can see it.

Two checks say it, and they say different things. The vectors come from `ALU_SPEC` and the corner
pairs and ask whether the netlist agrees on the cases we thought of. `riscv/verify/run_equiv.sh`
miters the printed ALU against the netlist it replaced, `riscv/verify/alu_reference.v`, and proves
the difference unsatisfiable — so a one-in-2<sup>64</sup> disagreement is still a disagreement. It
is the same trick as `orig.v`, applied to the piece this repository rewrote itself.

`exec` is one instruction, executed: the tag from the decode, the immediate from the format, the
answer from the ALU, and where to go next. It is a pure function, so the register file is still
the harness's — but a twelve-instruction program now runs through the generated core and through
the simulator, and the two end with the same register file. That is the differential harness the
plan promised, at its smallest size.

Arms exist for every row, so adding an instruction to the table extends the match; what it does
not do yet is say so. Loads, stores, branches and the CSR forms retire without effect, and the
program the bench runs is checked to contain none of them.

The decoder answers two questions today: which instruction a word is, and what its immediate
field means once sign-extended — the second rendered from the table's format column, and checked
for every format with the field full of ones, because that is where a sign copy goes wrong. The
register fields are not extracted: the datapath slices those, and `Instr::operands` pins what it
will find there.

Generated decode, hand-written machines — the same split that worked for the bus.

## Scope ladder

### M0 — RV32I

- **ISS: done.** 40 instructions, traps for illegal and misaligned, a round-trip property over
  every row.
- 40 instructions, single issue, no traps beyond illegal/misaligned.
- Acceptance: the ISS passes `riscv-tests rv32ui-p-*`; the RTL passes the same binaries; our kernel
  prints `Hi` on both.

### M1 — Zicsr and traps

- **ISS: done, with one known limit.** CSR instructions, `mret`, trap entry into `mtvec`, and
  interrupts: a device calls `raise`, and a pending bit that is both enabled in `mie` and in
  `mstatus.MIE` is taken between instructions, highest priority first. `mret` restores the saved
  enable, so the second interrupt behaves like the first.
- **The limit:** one privilege mode means one `MPP` and one `MPIE`, so a trap taken inside a
  handler clobbers the outer handler's saved state. That is true of any M-only core, and it is
  why software saves `mstatus` on entry.
- `mtvec`, `mepc`, `mcause`, `mtval`, `mie`, `mstatus`; a timer interrupt from the existing device.
- Acceptance: the timer-heartbeat slice runs on our core.

### M2 — M

- **ISS: done.** The corner cases are four `const fn`s: division by zero, and `MIN / -1`.
- `mul`, `mulh`, `mulhsu`, `mulhu`, `div`, `divu`, `rem`, `remu`. Three cycles through a multiplier,
  or a DSP block if it earns its place.
- Acceptance: arithmetic tests; nothing in the kernel falls back to software multiply.

### M3 — A

- **ISS: done.** One reservation word on the `Cpu`; `sc` succeeds only for the address `lr` took.
- `lr.w`, `sc.w`, `amo*.w` — what `AtomicBool`, `critical-section` and a real `Mutex` need.
- Acceptance: the async executor's waker works on hardware.

### M4 — C

- **ISS: done.** All thirty-two-bit encodings are reachable; the floating-point ones and the
  reserved holes are rejected.
- Compressed encodings, 16-bit.
- Acceptance: the kernel links smaller than the trap handler it replaces.

RVC is not a second ISA, and the table says so: every halfword is a bit-shuffle of the arguments
of a 32-bit instruction, so `expand` builds an `Instr` and the *existing* `encode` does the
packing. Nothing in the decompressor knows an opcode. The consequence is that the simulator has
one path through the semantics rather than two, and `decode`/`step`/`Display` never learn that
sixteen-bit instructions exist.

What is worth reading is the shuffles, because they are where the errors are — two of the fields
below were wrong when first written, and the exhaustive test found them:

{{include riscv/isa/src/lib.rs#rvc-fields}}

The shared rule: an immediate whose low bits are part of the field is *already* scaled, and one
whose encoding drops the high bits is narrower than its bit count suggests. C.ADDI4SPN is the
first — 1020, byte-scaled in place. C.ADDI16SP is the second: ten bits, but the thirty-two-bit
`addi` it expands to keeps only six, so its range is -512..496, not ±8 KiB.

### Never (per the M-mode decision)

S-mode, MMU, caches, a floating-point unit.

## Microarchitecture

| option | CPI measured | fmax measured | verdict |
|---|---|---|---|
| multi-cycle, seven phases | 4.00 | 69.85 MHz | built first; 17.5 MIPS |
| two-stage (fetch ∥ execute/mem/wb) | 2.59 | 36.79 MHz | built; 14.2 MIPS — **slower than the sequencer** |
| **three-stage** (fetch ∥ decode+address+check ∥ execute/bus/wb) | 3.08 | 56.27 MHz | **built; 18.3 MIPS — the fastest so far** |
| five-stage | — | — | a month of debugging for ~2× on a machine with no caches |

- 74 MHz core clock. (The original note here said "slack is ~5.9 ns today"; it is −0.849 ns now, and
  `make numbers` is the only number worth quoting.)
- Area is not the constraint: 18,480 ALMs, and the whole machine with the protection file is 5,891.

That table was written before there was a core to measure, and the *ordering* in it was wrong:
fewer stages is not faster here. The seven-phase sequencer came first, the two-stage rewrite was
expected to win on CPI (it did, 4.00 → 2.59) and lost 32 MHz doing it, and the three-stage split
— which the table did not list — is the only shape so far that beats the sequencer on the product.

**The two-stage lesson is a path, not a pipeline depth:** with one execution stage, the sixteen-
region protection check sat in the store-data cone, because `data_allowed` gates `issuing` and
`issuing` is the RAM's write enable. A check that does not count its own cycle is a check on
everybody else's critical path. `JOURNAL.md` has every fit with its numbers, the eleven losses
included.

The current core is three stages in `riscv/src/core.spade`: A issues the fetch, D decodes and
forms and checks the address, E executes and uses the bus. There is **no forwarding network** —
D reads the register file and E writes it at the edge that ends E, so the instruction behind reads
the array after the write has landed.

### How that compares (gathered 2025-12, sources in the links)

| core | CPI | fmax | area | notes |
|---|---|---|---|---|
| **this one** | 4.37 (3.12–4.54 over 24 programs) | 62.03 MHz | 7,725 ALMs whole SoC | Cyclone V E A4 (`5CEBA4F23C8`), slowest grade |
| picorv32 | ~4 (5.23 without the look-ahead interface) | — | 761–2,019 LUTs | the core this replaced |
| VexRiscv small, RV32I | ~1 | 174 MHz | 352 ALMs | Cyclone V, no bypass, no interrupt |
| VexiiRiscv | ~1 | 99–131 MHz | 2,477–2,612 ALMs | Cyclone V |
| Ibex | — | — | 16.85–32.48 kGE | CoreMark/MHz 0.904 (2-stage) to 3.13 (3-stage) |

Two things fall out of that table, and they are not the same thing:

- 🎯 **The CPI is not the surprise.** picorv32 — the core this replaced — averages about four
  cycles per instruction, and ours is 4.37. The machine performs like what it succeeded, which is
  what replacing a black box is supposed to cost. Nothing here is off-plan.
- 🧨 **The clock is.** VexRiscv in 352 ALMs reaches 174 MHz on the same Cyclone V family. 62 MHz is
  not what the fabric does; it is what a 48-wide compare cone inside one cycle does, spread over
  most of the die. Even the much larger VexiiRiscv holds 99–131 MHz.

Caveats worth keeping attached: those cores are bare, with no PMP, no bus bridge and no
framebuffer sharing the fit; their benchmark device and speed grade are not stated; and a
different memory interface moves the numbers. The comparison is a direction, not a score.

The lesson for this design is narrow and useful: **the fabric has the room, the microarchitecture
does not.** Either the protection check gets its own cycle, or the region count comes down, or the
cone gets confined — and `make numbers` is how you find out which one worked.

## Interfaces

- **Bus master.** The `valid/write/addr/wdata/strb → ready/rdata` handshake we already generate for.
  A stalled bus must never wedge the core: a bus-error path exists from day one.
- **Clock.** One domain, `core`, from the table. No CDC in the CPU.
- **Debug.** `pc`, `trap` and a register-read port on the core's output struct, which is what
  `tb_core` uses and what the debugger will read.
- **Halt.** The `exit` device stays the way a program says "done, with this code". No halt instruction.

## Verification

- 🔁 **Differential co-simulation** is the main event: random programs, ISS against RTL, architectural
  state compared every N instructions.
- 📚 **riscv-tests** `rv32ui-p-*`, one binary each, run in both models.
- 🧱 **A harness per layer:** ALU in iverilog, decoder table in Rust, ISS unit tests per instruction,
  memory model tests.
- ⚡ **Verilator** for the sweep: ~100k cycles/ms means a million-cycle diff is a CI job, not a break.
- ✅ "Done" is behavioural: the same program reaches the same final state in both models, over
  millions of cycles.

## Risks, in the order they will bite

1. **Hazards, CSR side effects and trap timing** — where the bugs actually live. The decode is easy.
2. **Two implementations drifting** — the ISS is built first and the diff harness runs from M0.
3. **Compressed ISA** — scope creep with a decoder that doubles in size.
4. **Timing** — the trap mux is the classic critical path; measure at M1, not M4.

## Order of work

1. `riscv/isa`: RV32I table, decoder, disassembler, ISS, unit tests. No hardware.
2. Point the existing CPU benches at the ISS: same interface, same ROM, same assertions.
3. Generate the Spade decoder; hand-write the datapath; `Hi` out of our own core.
4. Differential harness, then riscv-tests, then M1 traps, then M2 multiply.

The milestone worth naming: **the kernel running on the ISS on a laptop**, unbounded by simulation
speed. That is when kernel work stops being slow.

## The instruction layer

None of it is written by hand. `riscv/isa/build.rs` reads the [RISC-V unified
database](https://github.com/riscv/riscv-unified-db)'s instruction definitions — the same source the
toolchains and the formal models read, and the one place an instruction's prose lives — and emits:

- a **struct per instruction**, carrying the operands the encoding has, and one `Instruction`
  trait with an `exec` each of them implements;
- an **`Instr`** enum, one variant per instruction, with those same operands;
- the decode, the encode, the disassembly, the mnemonic table, and the one dispatcher.

```rust
{{include riscv/isa/build.rs#families}}
```

What is left in `riscv/isa/src` is the part no specification file states: the microcode, one
`impl Instruction` per instruction in `microcode/{i,a,zicsr,system,value}.rs`, written against a
`Core` that grants registers, CSRs and the bus and nothing else.

A body is a sentence about the machine, and the verbs are `Core`'s — `effective`, `word`, `half`,
`byte`, `store`, `put`, `jump`, `link`, `csr_update`, `recycle`. Each carries a rule that would
otherwise be repeated at every call site, so the rule is written once:

```rust
impl Instruction for Lw {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, _: Addr) -> Outcome {
        let at = core.effective(self.rs1, self.imm);
        let word = core.word(at)?;   // misaligned is the trap this machine raises
        core.put(self.rd, word)
    }
}

impl Instruction for Beq {
    fn exec<B: Bus>(self, core: &mut Core<'_, B>, _: Addr) -> Outcome {
        core.jump(core.reg(self.rs1) == core.reg(self.rs2), self.target)
    }
}
```

- **Nothing here awaits.** A bus transaction is a thing a device does over a number of cycles, so
  it answers with a value and the edges it cost: `Reply::after(word, 3)`. What a timeline wants
  from a wait state is its length, not a suspension, and the only layer that genuinely suspends is
  the kernel's executor — above this one. The FPGA and the instruction itself do the waiting.

The value operations are one body for twenty-seven instructions, because the operands are type
parameters: `AluOp<Xreg, Xreg>` is `add`, `AluOp<Xreg, Simm>` is `addi`, `AluOp<Xreg, Shamt>` is
`slli`.

- **The compiler is the checklist.** Adding an instruction to the spec regenerates the trait, and
  the impl stops compiling until the body exists.
- **The dispatch is generated too**, so `Cpu::step` fetches, calls one method, and applies the
  answer — `Flow::Fall`, `Flow::To`, or a trap.
- **A traced run is the documentation**: each dispatch arm is a span named by the mnemonic, with
  the disassembly as its detail, and the bus transactions nested underneath.

Instruction families are enums in Rust's own case — `Branch::{Eq, Ne, Lt, Ge, Ltu, Geu}` — and
each family's `const fn name` is the only place its members' mnemonics are spelled.

## How to add an instruction

The chapter, in the order that makes the compiler your to-do list.

1. **The database and the family.** `make spec` downloads the instruction definitions (pinned to a
   commit, ignored by git); a `Group` names the opcode class and its format, and `FAMILIES` gains
   the member. The trait, the `Instr` variant, the decode, the encode, the disassembly and the
   documentation all follow from the database's own `long_name`, `description` and `assembly`.
2. **The arm.** `Cpu::step`'s `match` is exhaustive, so the compiler names the semantics you owe:
   `error[E0004]: non-exhaustive patterns: Op::mul not covered`. One arm, and the manual decides
   the corner cases (`wrapping_mul`, not `*`).
3. **The case.** The table test — *every row decodes to itself* — already covers the encoding. What
   you add is behaviour: `mul 6 * 7 == 42`, and the sign cases.
4. **The RTL.** Decode is generated; the multiplier and its timing are the one genuinely new thing.
5. **The diff.** Simulator and hardware run the same program; neither is trusted alone.

**A compressed instruction is step zero, not step five.** If the halfword does not exist, you add
an arm to `expand` and stop: it produces an `Instr`, so the semantics, the disassembly and the
encoder are already done. The only question the arm answers is which bits of the sixteen are which
argument — and the exhaustive test over all 65536 halfwords answers it for you, because the
expansion has to survive the round trip through the thirty-two-bit encoder.

**Decode is generated, semantics are hand-written.** Decoding is field extraction and comparison —
mechanical, and where typos hide. Execution is a decision about what the machine does. That line is
where the leverage lives; if your change touches the *decoder*, you are not adding an instruction,
you are adding a class.

What the framework cannot catch: **timing** (a three-cycle `mul` changes the pipeline and no table
knows it), **traps** (semantics, not encoding — the simulator is the spec until the hardware
disagrees), and **corner cases the manual argues about**. The row is cheap. The datapath is not.

## What is missing, computed

The database is downloaded whole — every extension, not only the ones this core has — because the
difference between what it defines and what the machine executes *is* the roadmap. `build.rs`
sorts every row into "this crate implements it" or "it is missing", and a word the decoder cannot
place is a trap that names the instruction rather than calling it illegal:

```
trap: NotImplemented(0x0000200f, "cbo.zero")
```

The count below is generated from the same table, so a new extension makes it smaller by existing
rather than by anyone editing a list:

{{roadmap}}

**All assembly compiles.** `isa::assemble` answers for every mnemonic the database spells — 1321 of
them, since the compressed ones assemble through `expand` — and the test
`every_instruction_the_database_spells_assembles` requires that each one produces a word this crate
can place: either an instruction the machine runs, or a trap that names it. That is the compile-time
half of validation, and it needs no toolchain. The runtime half is other people's binaries:
`riscv-tests` and `riscv-arch-test` decide whether the executed half does the right thing, and they
are the reason to prefer a named trap over a silent zero.
