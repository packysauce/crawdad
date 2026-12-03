# isa — the instruction set, as data and as Rust types

Nothing here is transcribed. `build.rs` reads the [RISC-V unified database](https://github.com/riscv/riscv-unified-db)
— downloaded by `spec/fetch.sh`, pinned, and ignored by git — and writes `$OUT_DIR/decoder.rs`: the
`Instr` enum, one struct per instruction carrying its own operands, the decode, the encode, the
disassembly, the mnemonics, and the prose a hover shows.

What is left in `src/` is the part no specification states.

| file | what |
|---|---|
| `microcode/` | what an instruction *does*: one `impl Instruction` each, three lines over `Core`'s verbs |
| `execution.rs` | the verbs — `effective`, `word`, `put`, `store`, `jump`, `link`, `csr_update`, `recycle` — and `Instruction` itself |
| `lib.rs` | the architecture: `Trap`, `Csrs`, `Cpu`, the compressed expansion, `Bus`, and the generated table |
| `pmp.rs` | the protection file: the matcher, the CSRs, and the decisions a load, store and fetch ask for |
| `asm.rs` | building a program: pseudo-instructions and a body that knows its address |
| `word.rs` | the ALU as a word graph, so the same function runs at any width and prints as Spade |
| `operand.rs` | the `Operand` trait, which is why `add` and `addi` are one body |

## The two gates

- **Compile-time**: `isa::assemble` answers for every mnemonic the database spells (1,321 of them);
  a name the machine lacks still assembles, and traps by name at runtime.
- **Runtime**: the simulator is the oracle for the RTL — `make verify` diffs them instruction by
  instruction and over random programs.

`soc roadmap` prints what is defined and what is executed; the difference is the roadmap.
