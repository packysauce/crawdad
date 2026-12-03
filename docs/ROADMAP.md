# ROADMAP

The roadmap is **GitHub issues** — one per slice, closed when it lands. Nothing in the tree
restates it, so nothing in the tree can disagree with it:

    gh issue list --state open

One exception, and it is a measurement rather than a plan: `make roadmap` prints the gap between
the instruction database and what this core executes — 213 of 1397 rows, by extension. That is not
a promise about which gap closes next; it is the size of the gap now, generated from the download.

What follows is the record of what is built, and what each slice proved when it landed.

## where we are

- Spade video generator, cycle-identical to Analogue's timing; `make verify` passes
- full pipeline: Spade → Verilog → Quartus (container) → `.rbf` → `pf reverse` → SD zip
- fit numbers: not in this tree. The Quartus report is the source, and the carrier's top does not instantiate the machine yet
- placed core, nets and real routed wires visible in `docs/`
- devcontainer: rust + riscv target, spade, oss-cad-suite, qemu, pf — `make build|verify|sim`

## the decision that shapes everything above

**M-mode only, cooperative scheduling.** No S-mode, no MMU, no page tables. Tasks are stacks and
registers swapped by the kernel on request; the kernel trusts the programs it runs. That buys a
working machine in weeks instead of months, and it keeps the per-core cost at the CPU alone —
protection is the one thing that would multiply across every core we add.

The kernel is ours, written from first principles in Rust against the machine we are building. No
HAL crates, no RTOS, no Linux. What the kernel needs from the hardware is written down in one table
that also generates the RTL and the docs.

## built, in order

| # | change | proves |
|---|---|---|
| 1 | soc: one table defines the machine | an address is written once, not three times |
| 2 | soc: bus, BRAM and console in Spade | vendor Verilog and our HDL share a bus |
| 3 | soc: SDRAM window and a stack in DRAM | 64 MB of real memory behind an arbiter |
| 4 | kernel: rust skeleton, linker script, hello | rustc output runs on our machine |
| 5 | kernel: trap entry and a timer heartbeat | the kernel can take control back |
| 6 | kernel: cooperative scheduler and yield | more than one task exists |
| 7 | kernel: ecall surface and a first program | it is a platform, not an experiment |
| 8 | soc: second core and a mailbox | what the crossbar and DRAM actually charge |

## the run queue (landed, and not a rung)

`hal`'s executor drove one future. It now also drives a queue — `os/hal/src/schedule.rs`: a task
list, a waker per task, and a deadline, which are the two things the executor's own doc said a
real runtime wants first. `os/kernel` runs two tasks on the core clock, and prints what the run
cost: 222,751 edges for 8 polls, which is the deadline doing its job rather than a task being
asked a quarter of a million times whether it is awake.

It is not rung 13. Rung 13 switches stacks in assembly; this switches futures in Rust, and it is
what a task has to be able to *ask* for a switch before rung 13 has anything to switch to.

## deliberately not doing (yet)

- MMU, S-mode, user/kernel separation — see the decision above
- FreeRTOS/Zephyr/xv6/Linux ports — they answer someone else's design questions
- caches before the memory system is measured
- a second core before the first one has an OS to share it with

## risks, in the order they will bite

1. **No console until slice 2** — every bug before that is invisible.
2. ~~**The seam with vendor Verilog**~~ — closed: the vendor core is gone, and the seam it taught
   us is now the core's own `valid/ready` request.
3. **SDRAM under real traffic** — refresh plus bank timing under a CPU's access pattern.
4. ~~**The core's traps are not the ISA's traps**~~ — closed by replacing the core. The old one
   fixed `PROGADDR_IRQ` at `0x10`, returned with `retirq`, had no Zicsr and no `mret`; ours has
   `mtvec`, `mstatus`, `mie`, `mepc`, `mcause`, `mtval` and `mret`, and traps the way the table
   says. A trap rung can now be written as "mtvec and mie in assembly" and be true.
5. **APF boot** — the framework decides when the core starts; there is no reset vector we own.
6. **Video must never stall** — a CPU spending 200 ms in a memcpy still owes the scaler 60 fps.
