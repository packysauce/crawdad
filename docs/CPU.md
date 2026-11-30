# CPU — our own RISC-V, in Rust

The SoC runs on picorv32 today. It is a black box we cannot see into, its parameters cost us
twice already (no `M`, no `C`, no `A`; a 25-bit address on a 26-bit part), and every fault inside
it looks like a fault in our logic. This is the plan to replace it with a core we describe
ourselves.

The shape is the one that has worked all session: **one table, several views**.

## Why

- ✋ **ISA control.** rv32i + Zicsr + M now; A when async needs it; C only if BRAM pressure is real.
- 🧬 **One description.** The decoder is generated for the RTL and the emulator from the same table,
  so they cannot disagree about what an instruction means.
- ⚡ **A fast oracle.** The instruction-set simulator runs the kernel on the host in microseconds —
  no Verilator, no bitstream — and doubles as the reference the hardware is diffed against.
- 🐞 **Debug we design.** PC and retirement exposed on the SoC output; later the trace ring.
- 🔌 **No shim.** No hand-matched port list, no `_i`/`_o` guessing, no vendor parameters.

## Shape

| layer | lives in | generated? |
|---|---|---|
| ISA table (encodings, formats, semantics) | `riscv/isa/src/lib.rs` | hand-written, const data |
| Decoder | `riscv/isa` (Rust), `riscv/src/cpu/decode.spade` | yes, from the table |
| ISS (register file, memory, one `step`) | `riscv/isa` | partly |
| Assembler / disassembler | `riscv/isa` | yes |
| Datapath (ALU, regfile, LSU, shifter) | `riscv/src/cpu/*.spade` | no |
| Pipeline control | `riscv/src/cpu/*.spade` | no |
| Docs page, test vectors | `docs/`, benches | yes |

Generated decode, hand-written machines — the same split that worked for the bus.

## Scope ladder

### M0 — RV32I

- 40 instructions, single issue, no traps beyond illegal/misaligned.
- Acceptance: the ISS passes `riscv-tests rv32ui-p-*`; the RTL passes the same binaries; our kernel
  prints `Hi` on both.

### M1 — Zicsr and traps

- `mtvec`, `mepc`, `mcause`, `mtval`, `mie`, `mstatus`; a timer interrupt from the existing device.
- Acceptance: the timer-heartbeat slice runs on our core.

### M2 — M

- `mul`, `mulh`, `mulhsu`, `mulhu`, `div`, `divu`, `rem`, `remu`. Three cycles through a multiplier,
  or a DSP block if it earns its place.
- Acceptance: arithmetic tests; nothing in the kernel falls back to software multiply.

### M3 — A

- `lr.w`, `sc.w`, `amo*.w` — what `AtomicBool`, `critical-section` and a real `Mutex` need.
- Acceptance: the async executor's waker works on hardware.

### M4 — C

- Compressed encodings, 16-bit.
- Deferred: it doubles the decode surface. Do it when 16 KiB of BRAM is the binding constraint.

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
- **Debug.** PC and a retire counter on the SoC output struct, as the picorv32 bring-up already
  proved useful.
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

`riscv/isa/src/lib.rs` is the whole ISA, and the identifier is the mnemonic — written once:

Both of the things below are spliced in from `riscv/isa/src/lib.rs` at build time, so this
chapter cannot describe an older version of the code than the one that exists.

```rust
instructions! {
    lui, auipc, jal, jalr,
    beq, bne, blt, bge, bltu, bgeu,
    lb, lh, lw, lbu, lhu,
    sb, sh, sw,
    addi, slti, sltiu, xori, ori, andi, slli, srli, srai,
    add, sub, sll, slt, sltu, xor, srl, sra, or, and,
    fence, ecall, ebreak,
}

```

```rust
pub const RV32I: &[Class] = &[
    Class::new(0b0110111, Format::U, &[plain(Op::lui)]),
    Class::new(0b0010111, Format::U, &[plain(Op::auipc)]),
    Class::new(0b1101111, Format::J, &[plain(Op::jal)]),
    Class::new(0b1100111, Format::I, &[f3(Op::jalr, 0)]),
    Class::new(
        0b1100011,
        Format::B,
        &[
            f3(Op::beq, 0),
            f3(Op::bne, 1),
            f3(Op::blt, 4),
            f3(Op::bge, 5),
            f3(Op::bltu, 6),
            f3(Op::bgeu, 7),
        ],
    ),
    Class::new(
        0b0000011,
        Format::I,
        &[
            f3(Op::lb, 0),
            f3(Op::lh, 1),
            f3(Op::lw, 2),
            f3(Op::lbu, 4),
            f3(Op::lhu, 5),
        ],
    ),
    Class::new(
        0b0100011,
        Format::S,
        &[f3(Op::sb, 0), f3(Op::sh, 1), f3(Op::sw, 2)],
    ),
    Class::new(
        0b0010011,
        Format::I,
        &[
            f3(Op::addi, 0),
            f3(Op::slti, 2),
            f3(Op::sltiu, 3),
            f3(Op::xori, 4),
            f3(Op::ori, 6),
            f3(Op::andi, 7),
            f7(Op::slli, 1, 0b0000000),
            f7(Op::srli, 5, 0b0000000),
            f7(Op::srai, 5, 0b0100000),
        ],
    ),
    Class::new(
        0b0110011,
        Format::R,
        &[
            f7(Op::add, 0, 0b0000000),
            f7(Op::sub, 0, 0b0100000),
            f7(Op::sll, 1, 0b0000000),
            f7(Op::slt, 2, 0b0000000),
            f7(Op::sltu, 3, 0b0000000),
            f7(Op::xor, 4, 0b0000000),
            f7(Op::srl, 5, 0b0000000),
            f7(Op::sra, 5, 0b0100000),
            f7(Op::or, 6, 0b0000000),
            f7(Op::and, 7, 0b0000000),
        ],
    ),
    Class::new(0b0001111, Format::I, &[f3(Op::fence, 0)]),
    // The privileged opcode. Zicsr joins this class in M1:
    //   f3(Op::csrrw, 1), f3(Op::csrrs, 2), f3(Op::csrrc, 3),
    //   f3(Op::csrrwi, 5), f3(Op::csrrsi, 6), f3(Op::csrrci, 7),
    //   imm(Op::mret, 0, 0b0011000, 2), imm(Op::wfi, 0, 0b0001000, 5),
    Class::new(
        0b1110011,
        Format::I,
        &[
            imm(Op::ecall, 0, 0b0000000, 0),
            imm(Op::ebreak, 0, 0b0000000, 1),
        ],
    ),
];

```

- One line per opcode class (opcode, format), one line per instruction.
- `instructions!` emits a unit struct per instruction (the type), an `Op` variant (the row tag, so
  the table stays one const array) and `Display`, all derived from `stringify!`. Lowercase is
  deliberate: an ISA mnemonic *is* `beq`, and `Beq` plus a string would be the same fact twice.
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
   Add the identifier to `instructions!` if it is new — that is where the type comes from.
2. **The arm.** `Cpu::step`'s `match` is exhaustive, so the compiler names the semantics you owe:
   `error[E0004]: non-exhaustive patterns: Op::mul not covered`. One arm, and the manual decides
   the corner cases (`wrapping_mul`, not `*`).
3. **The case.** The table test — *every row decodes to itself* — already covers the encoding. What
   you add is behaviour: `mul 6 * 7 == 42`, and the sign cases.
4. **The RTL.** Decode is generated; the multiplier and its timing are the one genuinely new thing.
5. **The diff.** Simulator and hardware run the same program; neither is trusted alone.

**Decode is generated, semantics are hand-written.** Decoding is field extraction and comparison —
mechanical, and where typos hide. Execution is a decision about what the machine does. That line is
where the leverage lives; if your change touches the *decoder*, you are not adding an instruction,
you are adding a class.

What the framework cannot catch: **timing** (a three-cycle `mul` changes the pipeline and no table
knows it), **traps** (semantics, not encoding — the simulator is the spec until the hardware
disagrees), and **corner cases the manual argues about**. The row is cheap. The datapath is not.
