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

## The instruction table

`riscv/isa/src/lib.rs` is the whole ISA: families of enums, one mnemonic per member, written once.

Both of the things below are spliced in from `riscv/isa/src/lib.rs` at build time, so this
chapter cannot describe an older version of the code than the one that exists.

```rust
// Instruction families.
//
// The ISA is a small number of families with a handful of members each, and the RISC-V manual is
// organised that way: `Branch::{Eq, Ne, Lt, Ge, Ltu, Geu}` is one paragraph. Keeping that shape
// means a `match` mirrors the manual, and a new member is a compile error at every place that
// has to handle it.
//
// Every family knows the spelling its members have. Those literals are written once, inside the
// family, in Rust's own case — and the table never repeats them.

/// `lui`, `auipc`: the U-format family, immediate in the top twenty bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Upper {
    Lui,
    Auipc,
}

/// `jal`, `jalr`: the two ways to write the program counter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Jump {
    Jal,
    Jalr,
}

/// The six conditional branches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Branch {
    Eq,
    Ne,
    Lt,
    Ge,
    Ltu,
    Geu,
}

/// The five integer loads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Load {
    B,
    H,
    W,
    Bu,
    Hu,
    /// `ld`: eight bytes. RV64 only — a thirty-two-bit register cannot hold the answer.
    D,
    /// `lwu`: four bytes, zero-extended to the word. RV64 only.
    Wu,
}

/// The three integer stores.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Store {
    B,
    H,
    W,
    /// `sd`: eight bytes. RV64 only.
    D,
}

/// Register-immediate arithmetic.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AluImm {
    Add,
    Slt,
    Sltu,
    Xor,
    Or,
    And,
    /// `addiw`: an add at thirty-two bits, sign-extended back to the word. RV64 only.
    Addw,
}

/// The three register-immediate shifts, whose immediate is a 5-bit amount rather than a
/// sign-extended value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shift {
    Sll,
    Srl,
    Sra,
    /// The word forms: a five-bit amount, and a thirty-two-bit result sign-extended. RV64 only.
    Sllw,
    Srlw,
    Sraw,
}

/// Register-register arithmetic, including the three shifts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alu {
    Add,
    Sub,
    Sll,
    Slt,
    Sltu,
    Xor,
    Srl,
    Sra,
    Or,
    And,
    /// The word forms, whose operation happens at thirty-two bits and whose answer is
    /// sign-extended to the word. RV64 only.
    Addw,
    Subw,
    Sllw,
    Srlw,
    Sraw,
}

/// The A extension: load-reserved, store-conditional, and the atomics.
///
/// A family because these are the only instructions that read *and* write memory, and because
/// `lr`/`sc` are a pair: a reservation is state, and `sc` succeeds only on the address it was
/// taken for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Amo {
    Lr,
    Sc,
    Swap,
    Add,
    Xor,
    And,
    Or,
    Min,
    Max,
    Minu,
    Maxu,
    /// The doubleword forms: the same operations on eight bytes. RV64 only.
    LrD,
    ScD,
    SwapD,
    AddD,
    XorD,
    AndD,
    OrD,
    MinD,
    MaxD,
    MinuD,
    MaxuD,
}

/// The M extension: multiply and divide.
///
/// A family of its own because the operands are the point — every member reads two registers and
/// writes one — and because the encodings are one funct7 with eight funct3 values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mul {
    Mul,
    Mulh,
    Mulhsu,
    Mulhu,
    Div,
    Divu,
    Rem,
    Remu,
    /// The word forms of the M extension, at thirty-two bits and sign-extended. RV64 only.
    Mulw,
    Divw,
    Divuw,
    Remw,
    Remuw,
}

/// The six CSR instructions. `i` on the end means the source is a five-bit immediate rather than
/// a register — the one place in RV32I where an operand can be either.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CsrOp {
    Rw,
    Rs,
    Rc,
    Rwi,
    Rsi,
    Rci,
}

/// What remains: a hint, the two environment calls, and the return from a trap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Misc {
    Fence,
    Ecall,
    Ebreak,
    Mret,
}

impl Upper {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Upper::Lui => "lui",
            Upper::Auipc => "auipc",
        }
    }
}

impl Jump {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Jump::Jal => "jal",
            Jump::Jalr => "jalr",
        }
    }
}

impl Branch {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Branch::Eq => "beq",
            Branch::Ne => "bne",
            Branch::Lt => "blt",
            Branch::Ge => "bge",
            Branch::Ltu => "bltu",
            Branch::Geu => "bgeu",
        }
    }
}

impl Load {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Load::B => "lb",
            Load::H => "lh",
            Load::W => "lw",
            Load::Bu => "lbu",
            Load::Hu => "lhu",
            Load::D => "ld",
            Load::Wu => "lwu",
        }
    }
}

impl Store {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Store::B => "sb",
            Store::H => "sh",
            Store::W => "sw",
            Store::D => "sd",
        }
    }
}

impl AluImm {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            AluImm::Add => "addi",
            AluImm::Slt => "slti",
            AluImm::Sltu => "sltiu",
            AluImm::Xor => "xori",
            AluImm::Or => "ori",
            AluImm::And => "andi",
            AluImm::Addw => "addiw",
        }
    }
}

impl Shift {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Shift::Sll => "slli",
            Shift::Srl => "srli",
            Shift::Sra => "srai",
            Shift::Sllw => "slliw",
            Shift::Srlw => "srliw",
            Shift::Sraw => "sraiw",
        }
    }
}

impl Alu {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Alu::Add => "add",
            Alu::Sub => "sub",
            Alu::Sll => "sll",
            Alu::Slt => "slt",
            Alu::Sltu => "sltu",
            Alu::Xor => "xor",
            Alu::Srl => "srl",
            Alu::Sra => "sra",
            Alu::Or => "or",
            Alu::And => "and",
            Alu::Addw => "addw",
            Alu::Subw => "subw",
            Alu::Sllw => "sllw",
            Alu::Srlw => "srlw",
            Alu::Sraw => "sraw",
        }
    }
}

impl Mul {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Mul::Mul => "mul",
            Mul::Mulh => "mulh",
            Mul::Mulhsu => "mulhsu",
            Mul::Mulhu => "mulhu",
            Mul::Div => "div",
            Mul::Divu => "divu",
            Mul::Rem => "rem",
            Mul::Remu => "remu",
            Mul::Mulw => "mulw",
            Mul::Divw => "divw",
            Mul::Divuw => "divuw",
            Mul::Remw => "remw",
            Mul::Remuw => "remuw",
        }
    }
}

impl CsrOp {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            CsrOp::Rw => "csrrw",
            CsrOp::Rs => "csrrs",
            CsrOp::Rc => "csrrc",
            CsrOp::Rwi => "csrrwi",
            CsrOp::Rsi => "csrrsi",
            CsrOp::Rci => "csrrci",
        }
    }

    /// The `i` forms take a `zimm` where the others take a register.
    pub const fn immediate(self) -> bool {
        matches!(self, CsrOp::Rwi | CsrOp::Rsi | CsrOp::Rci)
    }
}

/// A control and status register, by the address the encoding carries.
///
/// The set is the one this machine has. An address outside it is an illegal instruction, which is
/// how the missing CSRs stay missing instead of silently reading zero.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Csr {
    Mstatus,
    Mie,
    Mtvec,
    Mscratch,
    Mepc,
    Mcause,
    Mtval,
    Mip,
}

impl Csr {
    pub const fn address(self) -> Word {
        match self {
            Csr::Mstatus => 0x300,
            Csr::Mie => 0x304,
            Csr::Mtvec => 0x305,
            Csr::Mscratch => 0x340,
            Csr::Mepc => 0x341,
            Csr::Mcause => 0x342,
            Csr::Mtval => 0x343,
            Csr::Mip => 0x344,
        }
    }

    pub const fn from_address(address: Word) -> Option<Csr> {
        match address {
            0x300 => Some(Csr::Mstatus),
            0x304 => Some(Csr::Mie),
            0x305 => Some(Csr::Mtvec),
            0x340 => Some(Csr::Mscratch),
            0x341 => Some(Csr::Mepc),
            0x342 => Some(Csr::Mcause),
            0x343 => Some(Csr::Mtval),
            0x344 => Some(Csr::Mip),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Csr::Mstatus => "mstatus",
            Csr::Mie => "mie",
            Csr::Mtvec => "mtvec",
            Csr::Mscratch => "mscratch",
            Csr::Mepc => "mepc",
            Csr::Mcause => "mcause",
            Csr::Mtval => "mtval",
            Csr::Mip => "mip",
        }
    }
}

/// An interrupt cause, and the bit of `mie`/`mip` a device drives to ask for it.
///
/// The cause codes and the bit positions are both written here, once, so a device model and a
/// handler cannot disagree about which bit is the timer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Interrupt {
    MachineExternal,
    MachineSoftware,
    MachineTimer,
}

impl Interrupt {
    /// Highest priority first, the order the spec ranks them. The first enabled one is taken, so
    /// the list order *is* the arbitration rule.
    pub const ALL: [Interrupt; 3] = [
        Interrupt::MachineExternal,
        Interrupt::MachineSoftware,
        Interrupt::MachineTimer,
    ];

    /// The bit of `mie` and `mip`.
    pub const fn bit(self) -> Word {
        match self {
            Interrupt::MachineSoftware => 1 << 3,
            Interrupt::MachineTimer => 1 << 7,
            Interrupt::MachineExternal => 1 << 11,
        }
    }

    /// `mcause` with the interrupt bit set — the only place bit 31 is written.
    pub const fn cause(self) -> Word {
        1 << 31
            | match self {
                Interrupt::MachineSoftware => 3,
                Interrupt::MachineTimer => 7,
                Interrupt::MachineExternal => 11,
            }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Interrupt::MachineSoftware => "machine software",
            Interrupt::MachineTimer => "machine timer",
            Interrupt::MachineExternal => "machine external",
        }
    }
}

/// The bits of `mstatus` this core implements.
///
/// A raw `Word` with `1 << 3` spelled at each call site is how a core ends up handling one
/// interrupt and then ignoring every later one: `mret` has to put back exactly what trap entry
/// took away, and the two transitions are the only code that touches these bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mstatus(pub Word);

impl Mstatus {
    /// Global interrupt enable.
    const MIE: Word = 1 << 3;
    /// The enable `mret` restores.
    const MPIE: Word = 1 << 7;
    /// The mode `mret` returns to. Machine, because there is no other mode yet.
    const MPP: Word = 0b11 << 11;

    /// Every bit software may write. The rest read as zero rather than as a claim this core
    /// cannot honour.
    pub const IMPLEMENTED: Word = Self::MIE | Self::MPIE | Self::MPP;

    /// The state a boot program reaches just before it takes its first interrupt: everything
    /// implemented turned off except the global enable.
    pub const fn enabled() -> Self {
        Mstatus(Self::MIE)
    }

    pub const fn interrupts_enabled(self) -> bool {
        self.0 & Self::MIE != 0
    }

    /// Trap entry: remember the enable, close the door, and leave a mode for `mret` to read.
    pub const fn enter_trap(self) -> Self {
        let saved = if self.0 & Self::MIE != 0 { Self::MPIE } else { 0 };
        Mstatus((self.0 & !Self::IMPLEMENTED) | saved | Self::MPP)
    }

    /// `mret`: the exact inverse of `enter_trap`, except that the saved enable is left set, which
    /// is what makes the second interrupt behave like the first.
    pub const fn leave_trap(self) -> Self {
        let restored = if self.0 & Self::MPIE != 0 { Self::MIE } else { 0 };
        Mstatus((self.0 & !Self::IMPLEMENTED) | restored | Self::MPIE | Self::MPP)
    }
}

/// The M-mode CSRs, as one value.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Csrs {
    pub mstatus: Mstatus,
    pub mie: Word,
    pub mtvec: Word,
    pub mscratch: Word,
    pub mepc: Word,
    pub mcause: Word,
    pub mtval: Word,
    pub mip: Word,
}

impl Csrs {
    pub const fn read(&self, csr: Csr) -> Word {
        match csr {
            Csr::Mstatus => self.mstatus.0,
            Csr::Mie => self.mie,
            Csr::Mtvec => self.mtvec,
            Csr::Mscratch => self.mscratch,
            Csr::Mepc => self.mepc,
            Csr::Mcause => self.mcause,
            Csr::Mtval => self.mtval,
            Csr::Mip => self.mip,
        }
    }

    pub const fn write(&mut self, csr: Csr, value: Word) {
        match csr {
            Csr::Mstatus => self.mstatus = Mstatus(value & Mstatus::IMPLEMENTED),
            Csr::Mie => self.mie = value,
            Csr::Mtvec => self.mtvec = value,
            Csr::Mscratch => self.mscratch = value,
            // With four-byte instructions, `mepc[1:0]` read as zero: a program that writes an
            // unaligned address there gets an aligned one back, and a return cannot land
            // mid-instruction by accident.
            Csr::Mepc => self.mepc = value & !3,
            Csr::Mcause => self.mcause = value,
            Csr::Mtval => self.mtval = value,
            Csr::Mip => self.mip = value,
        }
    }

    /// The highest-priority interrupt that is both pending and enabled, if any.
    ///
    /// `mip` is what a device asserts and `mie` is what software allows; the global enable in
    /// `mstatus` gates the pair. Three conditions, three sources, no bit maths outside this fn.
    pub const fn taken(&self) -> Option<Interrupt> {
        if !self.mstatus.interrupts_enabled() {
            return None;
        }
        let ready = self.mip & self.mie;
        let mut i = 0;
        while i < Interrupt::ALL.len() {
            let irq = Interrupt::ALL[i];
            if ready & irq.bit() != 0 {
                return Some(irq);
            }
            i += 1;
        }
        None
    }
}

impl Amo {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Amo::Lr => "lr.w",
            Amo::Sc => "sc.w",
            Amo::Swap => "amoswap.w",
            Amo::Add => "amoadd.w",
            Amo::Xor => "amoxor.w",
            Amo::And => "amoand.w",
            Amo::Or => "amoor.w",
            Amo::Min => "amomin.w",
            Amo::Max => "amomax.w",
            Amo::Minu => "amominu.w",
            Amo::Maxu => "amomaxu.w",
            Amo::LrD => "lr.d",
            Amo::ScD => "sc.d",
            Amo::SwapD => "amoswap.d",
            Amo::AddD => "amoadd.d",
            Amo::XorD => "amoxor.d",
            Amo::AndD => "amoand.d",
            Amo::OrD => "amoor.d",
            Amo::MinD => "amomin.d",
            Amo::MaxD => "amomax.d",
            Amo::MinuD => "amominu.d",
            Amo::MaxuD => "amomaxu.d",
        }
    }

    /// The five-bit operation code, which is what the encoding splits on.
    pub const fn funct5(self) -> Word {
        match self {
            Amo::Add => 0b00000,
            Amo::Swap => 0b00001,
            Amo::Lr => 0b00010,
            Amo::Sc => 0b00011,
            Amo::Xor => 0b00100,
            Amo::Or => 0b01000,
            Amo::And => 0b01100,
            Amo::Min => 0b10000,
            Amo::Max => 0b10100,
            Amo::Minu => 0b11000,
            Amo::Maxu => 0b11100,
            Amo::LrD => 0b00010,
            Amo::ScD => 0b00011,
            Amo::SwapD => 0b00001,
            Amo::AddD => 0b00000,
            Amo::XorD => 0b00100,
            Amo::OrD => 0b01000,
            Amo::AndD => 0b01100,
            Amo::MinD => 0b10000,
            Amo::MaxD => 0b10100,
            Amo::MinuD => 0b11000,
            Amo::MaxuD => 0b11100,
        }
    }

    /// True for the doubleword forms, whose answer does not fit a thirty-two-bit register file.
    pub const fn wide(self) -> bool {
        matches!(
            self,
            Amo::LrD
                | Amo::ScD
                | Amo::SwapD
                | Amo::AddD
                | Amo::XorD
                | Amo::AndD
                | Amo::OrD
                | Amo::MinD
                | Amo::MaxD
                | Amo::MinuD
                | Amo::MaxuD
        )
    }
}

impl Misc {
    /// The mnemonic the ISA gives this member.
    pub const fn name(self) -> &'static str {
        match self {
            Misc::Fence => "fence",
            Misc::Ecall => "ecall",
            Misc::Ebreak => "ebreak",
            Misc::Mret => "mret",
        }
    }
}

/// Any instruction: the row tag, so a table stays one const array of one type.
///
/// The wrapper is the price of that const array, and it earns it: `Op::Branch(Branch::Eq)` says
/// which family the instruction belongs to at every call site that names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Upper(Upper),
    Jump(Jump),
    Branch(Branch),
    Load(Load),
    Store(Store),
    AluImm(AluImm),
    Shift(Shift),
    Alu(Alu),
    Mul(Mul),
    Amo(Amo),
    Csr(CsrOp),
    Misc(Misc),
}

impl Op {
    /// The mnemonic, as a `const fn` so a compile-time check can name an instruction. Each family
    /// supplies its own members' spellings, so nothing is written twice.
    pub const fn name(self) -> &'static str {
        match self {
            Op::Upper(k) => k.name(),
            Op::Jump(k) => k.name(),
            Op::Branch(k) => k.name(),
            Op::Load(k) => k.name(),
            Op::Store(k) => k.name(),
            Op::AluImm(k) => k.name(),
            Op::Shift(k) => k.name(),
            Op::Alu(k) => k.name(),
            Op::Mul(k) => k.name(),
            Op::Amo(k) => k.name(),
            Op::Csr(k) => k.name(),
            Op::Misc(k) => k.name(),
        }
    }
}

impl core::fmt::Display for Op {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.name())
    }
}

```

```rust

const CLASS_LUI: Class = Class::new(0b0110111, Format::U, &[plain(Op::Upper(Upper::Lui))]);
const CLASS_AUIPC: Class = Class::new(0b0010111, Format::U, &[plain(Op::Upper(Upper::Auipc))]);
const CLASS_JAL: Class = Class::new(0b1101111, Format::J, &[plain(Op::Jump(Jump::Jal))]);
const CLASS_JALR: Class = Class::new(0b1100111, Format::I, &[f3(Op::Jump(Jump::Jalr), 0)]);
const CLASS_BRANCH: Class = Class::new(
    0b1100011,
    Format::B,
    &[
        f3(Op::Branch(Branch::Eq), 0),
        f3(Op::Branch(Branch::Ne), 1),
        f3(Op::Branch(Branch::Lt), 4),
        f3(Op::Branch(Branch::Ge), 5),
        f3(Op::Branch(Branch::Ltu), 6),
        f3(Op::Branch(Branch::Geu), 7),
    ],
);

/// The five loads a thirty-two-bit word has. `dle`/`lwu` are one value away, and the class is
/// repeated rather than merged because an opcode's rows are a slice, not a concatenation.
const CLASS_LOAD32: Class = Class::new(
    0b0000011,
    Format::I,
    &[
        f3(Op::Load(Load::B), 0),
        f3(Op::Load(Load::H), 1),
        f3(Op::Load(Load::W), 2),
        f3(Op::Load(Load::Bu), 4),
        f3(Op::Load(Load::Hu), 5),
    ],
);

/// The same class with the two loads only a sixty-four-bit word has.
const CLASS_LOAD64: Class = Class::new(
    0b0000011,
    Format::I,
    &[
        f3(Op::Load(Load::B), 0),
        f3(Op::Load(Load::H), 1),
        f3(Op::Load(Load::W), 2),
        f3(Op::Load(Load::D), 3),
        f3(Op::Load(Load::Bu), 4),
        f3(Op::Load(Load::Hu), 5),
        f3(Op::Load(Load::Wu), 6),
    ],
);

const CLASS_STORE32: Class = Class::new(
    0b0100011,
    Format::S,
    &[
        f3(Op::Store(Store::B), 0),
        f3(Op::Store(Store::H), 1),
        f3(Op::Store(Store::W), 2),
    ],
);

const CLASS_STORE64: Class = Class::new(
    0b0100011,
    Format::S,
    &[
        f3(Op::Store(Store::B), 0),
        f3(Op::Store(Store::H), 1),
        f3(Op::Store(Store::W), 2),
        f3(Op::Store(Store::D), 3),
    ],
);

const CLASS_ALU_IMM: Class = Class::new(
    0b0010011,
    Format::I,
    &[
        f3(Op::AluImm(AluImm::Add), 0),
        f3(Op::AluImm(AluImm::Slt), 2),
        f3(Op::AluImm(AluImm::Sltu), 3),
        f3(Op::AluImm(AluImm::Xor), 4),
        f3(Op::AluImm(AluImm::Or), 6),
        f3(Op::AluImm(AluImm::And), 7),
        f7(Op::Shift(Shift::Sll), 1, 0b0000000),
        f7(Op::Shift(Shift::Srl), 5, 0b0000000),
        f7(Op::Shift(Shift::Sra), 5, 0b0100000),
    ],
);

/// OP-IMM-32: the immediate forms whose answer is thirty-two bits sign-extended.
const CLASS_ALU_IMM_W: Class = Class::new(
    0b0011011,
    Format::I,
    &[
        f3(Op::AluImm(AluImm::Addw), 0),
        f7(Op::Shift(Shift::Sllw), 1, 0b0000000),
        f7(Op::Shift(Shift::Srlw), 5, 0b0000000),
        f7(Op::Shift(Shift::Sraw), 5, 0b0100000),
    ],
);

const CLASS_ALU: Class = Class::new(
    0b0110011,
    Format::R,
    &[
        f7(Op::Alu(Alu::Add), 0, 0b0000000),
        f7(Op::Alu(Alu::Sub), 0, 0b0100000),
        f7(Op::Alu(Alu::Sll), 1, 0b0000000),
        f7(Op::Alu(Alu::Slt), 2, 0b0000000),
        f7(Op::Alu(Alu::Sltu), 3, 0b0000000),
        f7(Op::Alu(Alu::Xor), 4, 0b0000000),
        f7(Op::Alu(Alu::Srl), 5, 0b0000000),
        f7(Op::Alu(Alu::Sra), 5, 0b0100000),
        f7(Op::Alu(Alu::Or), 6, 0b0000000),
        f7(Op::Alu(Alu::And), 7, 0b0000000),
        // The M extension shares the R-type opcode: one funct7, eight funct3 values.
        f7(Op::Mul(Mul::Mul), 0, 0b0000001),
        f7(Op::Mul(Mul::Mulh), 1, 0b0000001),
        f7(Op::Mul(Mul::Mulhsu), 2, 0b0000001),
        f7(Op::Mul(Mul::Mulhu), 3, 0b0000001),
        f7(Op::Mul(Mul::Div), 4, 0b0000001),
        f7(Op::Mul(Mul::Divu), 5, 0b0000001),
        f7(Op::Mul(Mul::Rem), 6, 0b0000001),
        f7(Op::Mul(Mul::Remu), 7, 0b0000001),
    ],
);

/// OP-32: the register forms whose answer is thirty-two bits sign-extended.
const CLASS_ALU_W: Class = Class::new(
    0b0111011,
    Format::R,
    &[
        f7(Op::Alu(Alu::Addw), 0, 0b0000000),
        f7(Op::Alu(Alu::Subw), 0, 0b0100000),
        f7(Op::Alu(Alu::Sllw), 1, 0b0000000),
        f7(Op::Alu(Alu::Srlw), 5, 0b0000000),
        f7(Op::Alu(Alu::Sraw), 5, 0b0100000),
        f7(Op::Mul(Mul::Mulw), 0, 0b0000001),
        f7(Op::Mul(Mul::Divw), 4, 0b0000001),
        f7(Op::Mul(Mul::Divuw), 5, 0b0000001),
        f7(Op::Mul(Mul::Remw), 6, 0b0000001),
        f7(Op::Mul(Mul::Remuw), 7, 0b0000001),
    ],
);

/// The A extension: funct3 010 selects word-sized atomics; funct5 names the operation.
const CLASS_AMO32: Class = Class::new(
    0b0101111,
    Format::R,
    &[
        f5(Op::Amo(Amo::Lr), 2, 0b00010),
        f5(Op::Amo(Amo::Sc), 2, 0b00011),
        f5(Op::Amo(Amo::Swap), 2, 0b00001),
        f5(Op::Amo(Amo::Add), 2, 0b00000),
        f5(Op::Amo(Amo::Xor), 2, 0b00100),
        f5(Op::Amo(Amo::And), 2, 0b01100),
        f5(Op::Amo(Amo::Or), 2, 0b01000),
        f5(Op::Amo(Amo::Min), 2, 0b10000),
        f5(Op::Amo(Amo::Max), 2, 0b10100),
        f5(Op::Amo(Amo::Minu), 2, 0b11000),
        f5(Op::Amo(Amo::Maxu), 2, 0b11100),
    ],
);

/// The same operations on eight bytes: funct3 011 is the doubleword form of every one of them.
const CLASS_AMO64: Class = Class::new(
    0b0101111,
    Format::R,
    &[
        f5(Op::Amo(Amo::LrD), 3, 0b00010),
        f5(Op::Amo(Amo::ScD), 3, 0b00011),
        f5(Op::Amo(Amo::SwapD), 3, 0b00001),
        f5(Op::Amo(Amo::AddD), 3, 0b00000),
        f5(Op::Amo(Amo::XorD), 3, 0b00100),
        f5(Op::Amo(Amo::AndD), 3, 0b01100),
        f5(Op::Amo(Amo::OrD), 3, 0b01000),
        f5(Op::Amo(Amo::MinD), 3, 0b10000),
        f5(Op::Amo(Amo::MaxD), 3, 0b10100),
        f5(Op::Amo(Amo::MinuD), 3, 0b11000),
        f5(Op::Amo(Amo::MaxuD), 3, 0b11100),
    ],
);

const CLASS_FENCE: Class = Class::new(0b0001111, Format::I, &[f3(Op::Misc(Misc::Fence), 0)]);

/// The privileged opcode. Zicsr joins this class in M1:
///   f3(Op::csrrw, 1), f3(Op::csrrws, 2), ...
const CLASS_SYSTEM: Class = Class::new(
    0b1110011,
    Format::I,
    &[
        imm(Op::Misc(Misc::Ecall), 0, 0b0000000, 0),
        imm(Op::Misc(Misc::Ebreak), 0, 0b0000000, 1),
        imm(Op::Misc(Misc::Mret), 0, 0b0011000, 2),
        // Zicsr: funct3 alone decides — funct7 is part of the CSR address, so these rows
        // must not constrain it.
        f3(Op::Csr(CsrOp::Rw), 1),
        f3(Op::Csr(CsrOp::Rs), 2),
        f3(Op::Csr(CsrOp::Rc), 3),
        f3(Op::Csr(CsrOp::Rwi), 5),
        f3(Op::Csr(CsrOp::Rsi), 6),
        f3(Op::Csr(CsrOp::Rci), 7),
    ],
);

/// Every instruction this machine decodes: RV32I, then the M extension sharing the R-type
/// opcode, then Zicsr and the privileged returns in the class the ISA gives them.
///
/// Reading it: one line per class, one line per instruction inside the class. Adding an
/// extension is a row here — the decoder is a search over this data and never changes.
pub const RV32IM: &[Class] = &[
    CLASS_LUI,
    CLASS_AUIPC,
    CLASS_JAL,
    CLASS_JALR,
    CLASS_BRANCH,
    CLASS_LOAD32,
    CLASS_STORE32,
    CLASS_ALU_IMM,
    CLASS_ALU,
    CLASS_AMO32,
    CLASS_FENCE,
    CLASS_SYSTEM,
];

/// `RV64IM`: the same machine with a sixty-four-bit word.
///
/// Twelve rows are new — `ld`, `sd`, `lwu`, `addiw`, `slliw`, `srliw`, `sraiw`, `mulw`, `divw`,
/// `divuw`, `remw`, `remuw` — plus the ten OP-32 arithmetic forms and the eleven `.d` atomics
/// that a table without them could not call RV64IM. Nothing above this line is new code: the
/// rows are data, and the classes that did not change are the same consts.
pub const RV64IM: &[Class] = &[
    CLASS_LUI,
    CLASS_AUIPC,
    CLASS_JAL,
    CLASS_JALR,
    CLASS_BRANCH,
    CLASS_LOAD64,
    CLASS_STORE64,
    CLASS_ALU_IMM,
    CLASS_ALU_IMM_W,
    CLASS_ALU,
    CLASS_ALU_W,
    CLASS_AMO32,
    CLASS_AMO64,
    CLASS_FENCE,
    CLASS_SYSTEM,
];

```

- One line per opcode class (opcode, format), one line per instruction.
- Instruction families are enums in Rust's own case — `Branch::{Eq, Ne, Lt, Ge, Ltu, Geu}` — and each
  family's `const fn name` is the only place its members' mnemonics are spelled. `Op` wraps the
  families so the table stays one const array of one type, and `Op::name` delegates: `Op::Branch(Branch::Eq)`
  is `beq`, and nobody writes `"beq"` a second time.
- Four row shapes, one per discriminator: `plain` (opcode alone), `f3`, `f7`, `imm`. The "no such
  field here" case is `None`, not a sentinel, so the data never lies about which bits exist.
- The decoder is `decode_in(table, word)` — a search over whatever table it is given — and
  `decode(word)` is that call against `RV32I`. Adding an extension never touches the decoder.
- Both are `const fn`, so a table can be decoded where it is written and a generated file can name
  an instruction at build time.
- `Decoded` carries `op`, and `disassemble` renders it through `Op::name()`; the mnemonic has no
  second home to drift to.

Extending it, concretely:

| extension | what it costs |
|---|---|
| **Zicsr** | six `f3` rows in the `0b1110011` class — the same opcode as `ecall` |
| **privileged** (`mret`, `wfi`, `sret`) | one `imm` row each; they differ by funct7 **and** the immediate field |
| **M** | ten `f7` rows in the existing `0b0110011` class |
| **A** | a new class: its own opcode, its `funct5` discriminator |
| **C** | a second decoder over 16-bit words; the 32-bit table is unaffected |
| **S-mode CSRs** | not instructions at all — a separate CSR table |

The last row is the point: S mode adds *one* instruction class and *one* data table, not a new
decoder.

## How to add an instruction

The chapter, in the order that makes the compiler your to-do list.

1. **The row.** One line in the class that already has the opcode: `f7(Op::mul, 0, 0b0000001)`.
   If the family has no such member, add the variant — the exhaustive matches then name every place
   that has to learn about it.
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
