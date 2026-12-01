# ROADMAP

The roadmap is **GitHub issues** — one per slice, closed when it lands. Nothing in the tree
restates it, so nothing in the tree can disagree with it:

    gh issue list --state open

What follows is the record of what is built, and what each slice proved when it landed.

## where we are

- Spade video generator, cycle-identical to Analogue's timing; `make verify` passes
- full pipeline: Spade → Verilog → Quartus (container) → `.rbf` → `pf reverse` → SD zip
- 483 / 18,480 ALMs, 785 registers, timing closed with 5.9 ns slack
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

## deliberately not doing (yet)

- MMU, S-mode, user/kernel separation — see the decision above
- FreeRTOS/Zephyr/xv6/Linux ports — they answer someone else's design questions
- caches before the memory system is measured
- a second core before the first one has an OS to share it with

## risks, in the order they will bite

1. **No console until slice 2** — every bug before that is invisible.
2. **The seam with vendor Verilog** — picorv32's memory protocol is ready/valid, our bus is not;
   match one to the other before adding a second master.
3. **SDRAM under real traffic** — refresh plus bank timing under a CPU's access pattern.
4. **The core's traps are not the ISA's traps** — `riscv/hdl/picorv32_core.v` fixes
   `PROGADDR_IRQ` at `0x10` and returns with `retirq` and the Q-register masks
   (`getq`/`setq`/`maskirq`), which are picorv32's own extension rather than Zicsr. There is no
   `mtvec`, no `mstatus`, no `mret` in the core, and `COMPRESSED_ISA(0)` means it does not decode
   `C` either. The table and the ISA simulator model the standard side, so the two disagree below
   the kernel: the trap rung cannot be written as "mtvec and mie in assembly" against the machine
   as built. Either the kernel is written to the vendor's model (and the simulator grows that
   extension as rows), or the core gains a standard trap path, or the translation becomes a few
   lines of our own Spade between the two. Decide before writing the handler, not during.
5. **APF boot** — the framework decides when the core starts; there is no reset vector we own.
6. **Video must never stall** — a CPU spending 200 ms in a memcpy still owes the scaler 60 fps.
