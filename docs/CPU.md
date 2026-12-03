# CPU — our own RISC-V, in Rust

The SoC ran on picorv32 until this change. It was a black box we could not see into, its
parameters cost us twice already (no `M`, no `C`, no `A`; a 25-bit address on a 26-bit part, and a
trap model that halts instead of vectoring), and every fault inside it looked like a fault in our
logic. The machine now runs on `riscv/src/core.spade` — a core we describe ourselves, and the
document you are reading is that core's.

The shape is the one that has worked all session: **one table, several views**.

## Why

- ✋ **ISA control.** rv32i + zicsr now; M and A decode and trap until the multiplier and the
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

It fits the Cyclone V at 507 ALMs with 5.85 ns of slack, and the kernel boots on it.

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

/// The sixteen bits, under the names the encoding's rows give them.
#[derive(Clone, Copy)]
pub struct Half(pub u16);

impl Half {
    const fn quadrant(self) -> u16 {
        self.0 & 0b11
    }

    const fn funct3(self) -> u16 {
        (self.0 >> 13) & 0b111
    }

    /// `rd` / `rs1`, the five-bit register.
    const fn reg(self) -> u8 {
        ((self.0 >> 7) & 0b1_1111) as u8
    }

    /// `rd'` / `rs1'` / `rs2'`: three bits naming x8 through x15.
    const fn prime(self) -> u8 {
        8 + ((self.0 >> 2) & 0b111) as u8
    }

    const fn prime_high(self) -> u8 {
        8 + ((self.0 >> 7) & 0b111) as u8
    }

    /// `rs2`, the five-bit source.
    const fn reg2(self) -> u8 {
        ((self.0 >> 2) & 0b1_1111) as u8
    }

    const fn bit(self, n: Word) -> Word {
        ((self.0 as Word) >> n) & 1
    }

    /// CI's six-bit immediate: `inst[12]` and `inst[6:2]`, sign-extended.
    const fn imm6(self) -> i32 {
        let v = (self.bit(12) << 5) | ((self.0 as Word >> 2) & 0b1_1111);
        sign_shift_extend(v, 5)
    }

    /// The shared LW/SW offset in quadrant zero: `inst[5], inst[12:10], inst[6], 00`.
    const fn lw_offset(self) -> i32 {
        let word = (self.bit(5) << 4)
            | (self.bit(12) << 3)
            | (((self.0 as Word >> 10) & 0b11) << 1)
            | self.bit(6);
        (word << 2) as i32
    }

    /// C.ADDI4SPN's immediate: `inst[10:7], inst[12:11], inst[5], inst[6], 00`. The two low zeros
    /// are part of the field, so this is already a byte offset and 1020 is the top of its range.
    const fn addi4spn(self) -> Word {
        (((self.0 as Word >> 7) & 0b1111) << 6)
            | (((self.0 as Word >> 11) & 0b11) << 4)
            | (self.bit(5) << 3)
            | (self.bit(6) << 2)
    }

    /// The CJ displacement, whose bits are deliberately scrambled: `inst[12], inst[8],
    /// inst[10:9], inst[6], inst[7], inst[2], inst[11], inst[5:3], 0`.
    const fn cj_offset(self) -> i32 {
        let v = (self.bit(12) << 11)
            | (self.bit(11) << 4)
            | (((self.0 as Word >> 9) & 0b11) << 8)
            | (self.bit(8) << 10)
            | (self.bit(7) << 6)
            | (self.bit(6) << 7)
            | (((self.0 as Word >> 3) & 0b111) << 1)
            | (self.bit(2) << 5);
        sign_shift_extend(v, 11)
    }

    /// The CB displacement: `inst[12], inst[6:5], inst[2], inst[11:10], inst[4:3], 0`.
    const fn cb_offset(self) -> i32 {
        let v = (self.bit(12) << 8)
            | (((self.0 as Word >> 10) & 0b11) << 3)
            | (((self.0 as Word >> 5) & 0b11) << 6)
            | (((self.0 as Word >> 3) & 0b11) << 1)
            | (self.bit(2) << 5);
        sign_shift_extend(v, 8)
    }

    /// The stack-relative LWSP offset: `inst[3:2], inst[12], inst[6:4], 00`.
    const fn lwsp_offset(self) -> i32 {
        (((((self.0 as Word >> 2) & 0b11) << 4) | (self.bit(12) << 3)
            | ((self.0 as Word >> 4) & 0b111))
            << 2) as i32
    }

    /// The stack-relative SWSP offset: `inst[8:7], inst[12:9], 00`.
    const fn swsp_offset(self) -> i32 {
        let word = (self.bit(8) << 5)
            | (self.bit(7) << 4)
            | ((self.0 as Word >> 9) & 0b1111);
        (word << 2) as i32
    }
}


The shared rule: an immediate whose low bits are part of the field is *already* scaled, and one
whose encoding drops the high bits is narrower than its bit count suggests. C.ADDI4SPN is the
first — 1020, byte-scaled in place. C.ADDI16SP is the second: ten bits, but the thirty-two-bit
`addi` it expands to keeps only six, so its range is -512..496, not ±8 KiB.

### Never (per the M-mode decision)

S-mode, MMU, caches, a floating-point unit.

## Microarchitecture

| option | CPI | cost | verdict |
|---|---|---|---|
| multi-cycle | 3–5 | one ALU, no hazards | good for M0 only |
| **two-stage** (fetch/decode ∥ execute/mem/wb) | 1, loads 2–3 | small hazard set | **the plan** |
| five-stage | 1 | forwarding, hazard unit, branch penalty | a month of debugging for ~2× on a machine with no caches |

- 74 MHz core clock; timing slack is ~5.9 ns today, so a two-stage core has room for the CSR/trap
  mux that always grows.
- Area is not the constraint: 18,480 ALMs, we use ~500, a two-stage RV32I+M is well under 3,000.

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
/// One instruction family: the members, and the mnemonic the specification gives each.
///
/// This is the one list that is ours rather than the spec's. What an instruction *means* is a
/// Rust variant; which bits encode it is `riscv-opcodes`. Everything else here is derived from
/// this list: the enums in the generated file, the decoder rows, and the `FromStr` that reads a
/// mnemonic back.
struct Family {
    name: &'static str,
    doc: &'static str,
    members: &'static [(&'static str, &'static str)],
}

const FAMILIES: &[Family] = &[
    Family {
        name: "Upper",
        doc: "`lui`, `auipc`: the U format, the immediate in the top twenty bits.",
        members: &[("Lui", "lui"), ("Auipc", "auipc")],
    },
    Family {
        name: "Jump",
        doc: "`jal`, `jalr`: the two ways to write the program counter.",
        members: &[("Jal", "jal"), ("Jalr", "jalr")],
    },
    Family {
        name: "Branch",
        doc: "The six conditional branches.",
        members: &[("Eq", "beq"), ("Ne", "bne"), ("Lt", "blt"), ("Ge", "bge"), ("Ltu", "bltu"), ("Geu", "bgeu")],
    },
    Family {
        name: "Load",
        doc: "The integer loads.",
        members: &[("B", "lb"), ("H", "lh"), ("W", "lw"), ("Bu", "lbu"), ("Hu", "lhu"), ("D", "ld"), ("Wu", "lwu")],
    },
    Family {
        name: "Store",
        doc: "The integer stores.",
        members: &[("B", "sb"), ("H", "sh"), ("W", "sw"), ("D", "sd")],
    },
    Family {
        name: "AluImm",
        doc: "Register-immediate arithmetic.",
        members: &[("Add", "addi"), ("Slt", "slti"), ("Sltu", "sltiu"), ("Xor", "xori"), ("Or", "ori"), ("And", "andi"), ("Addw", "addiw")],
    },
    Family {
        name: "Shift",
        doc: "The register-immediate shifts, whose immediate is an amount rather than a value.",
        members: &[("Sll", "slli"), ("Srl", "srli"), ("Sra", "srai"), ("Sllw", "slliw"), ("Srlw", "srliw"), ("Sraw", "sraiw")],
    },
    Family {
        name: "Alu",
        doc: "Register-register arithmetic, including the shifts.",
        members: &[("Add", "add"), ("Sub", "sub"), ("Sll", "sll"), ("Slt", "slt"), ("Sltu", "sltu"), ("Xor", "xor"), ("Srl", "srl"), ("Sra", "sra"), ("Or", "or"), ("And", "and"), ("Addw", "addw"), ("Subw", "subw"), ("Sllw", "sllw"), ("Srlw", "srlw"), ("Sraw", "sraw")],
    },
    Family {
        name: "MulDiv",
        doc: "The M extension: multiply and divide.",
        members: &[("Mul", "mul"), ("Mulh", "mulh"), ("Mulhsu", "mulhsu"), ("Mulhu", "mulhu"), ("Div", "div"), ("Divu", "divu"), ("Rem", "rem"), ("Remu", "remu"), ("Mulw", "mulw"), ("Divw", "divw"), ("Divuw", "divuw"), ("Remw", "remw"), ("Remuw", "remuw")],
    },
    Family {
        name: "Amo",
        doc: "The A extension: load-reserved, store-conditional, and the atomics.",
        members: &[("Lr", "lr.w"), ("Sc", "sc.w"), ("Swap", "amoswap.w"), ("Add", "amoadd.w"), ("Xor", "amoxor.w"), ("And", "amoand.w"), ("Or", "amoor.w"), ("Min", "amomin.w"), ("Max", "amomax.w"), ("Minu", "amominu.w"), ("Maxu", "amomaxu.w"), ("LrD", "lr.d"), ("ScD", "sc.d"), ("SwapD", "amoswap.d"), ("AddD", "amoadd.d"), ("XorD", "amoxor.d"), ("AndD", "amoand.d"), ("OrD", "amoor.d"), ("MinD", "amomin.d"), ("MaxD", "amomax.d"), ("MinuD", "amominu.d"), ("MaxuD", "amomaxu.d")],
    },
    Family {
        name: "CsrOp",
        doc: "The six CSR instructions.",
        members: &[("Rw", "csrrw"), ("Rs", "csrrs"), ("Rc", "csrrc"), ("Rwi", "csrrwi"), ("Rsi", "csrrsi"), ("Rci", "csrrci")],
    },
    Family {
        name: "Misc",
        doc: "A hint, the two environment calls, and the return from a trap.",
        members: &[("Fence", "fence"), ("Ecall", "ecall"), ("Ebreak", "ebreak"), ("Mret", "mret")],
    },
];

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
