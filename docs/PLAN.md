# PLAN — a kernel from first principles on our own RISC-V

Working rule: **every layer is a control plane for the layer below.** You should be able to use a
layer without knowing how the one underneath works, and every layer gets a test harness that does
not require the layer above it. If a layer can only be tested on hardware, it is not finished.

## the stack

| # | plane | what you touch | harness | status |
|---|---|---|---|---|
| L6 | programs | Rust, syscalls, shell | emulator | — |
| L5 | kernel | traps, paging, drivers, scheduler | QEMU virt | run queue in `hal` (host tests + RTL sim); no traps yet |
| L4 | SoC | bus, UART, timer, video scanout, DMA | RTL sim | — |
| L3 | platform seam | APF clocks, bridges, pins (Verilog, vendor) | RTL sim | working |
| L2 | RTL | Spade video + SDRAM | iverilog + models | working |
| L1 | toolchain | swim, Quartus, Mistral, openOCD | CI | working |
| L0 | silicon | Cyclone V 5CEBA4F23C8 | — | fixed |

Two of the three harnesses already exist: `riscv/verify/` (unit) and `platform/sim/` (whole core). QEMU is the
missing one, and it is the cheapest — which is the point of the ladder.

## what "first principles" buys us

We are not porting a kernel to a board. We design the machine and the kernel together, so choices
that are usually inherited become decisions:

- **ISA**: RV32IMAC + Zicsr is the floor. Everything above it is optional and costs fabric.
- **Privilege**: M-mode only (simple, no isolation) or M+S with Sv32 paging (xv6/Linux-class).
  Paging costs ~200 ALMs in the core plus page tables in RAM; it buys processes.
- **Memory map**: ours to define. Nothing inherited from another board — UART, timer, video,
  block device at addresses we pick, generated from one table used by RTL, kernel and docs.
- **Boot**: the APF framework releases the core and hands it clocks and a byte-oriented file API.
  The kernel can be baked into the bitstream (fast, tiny) or loaded from SD through that API
  (proper, larger). Start baked, move to loaded once the file path exists.
- **Console**: no UART pin on this handheld. The console is the framebuffer, optionally the APF
  file API as a serial-ish channel for host logging.

## why Rust, and where it hurts

- `no_std`, `panic = "abort"`, our own linker script and `_start`. No HAL crates.
- Unsafe lives at exactly two boundaries: MMIO and the trap entry.
- The bits the kernel needs from the hardware (CSRs, page-table layout, device registers) are
  generated from one source of truth — the same table that drives the RTL.
- Embassy/RTOS are *not* the plan; the plan is to find out what they were hiding.

## order of work

1. SoC skeleton: bus + BRAM + timer + console, driven by a test ROM. Proves the seam.
2. Kernel hello: `_start`, trap handler, `panic` to console. Runs in QEMU first, then on RTL.
3. Memory: SDRAM as RAM, linker scripts that span BRAM → SDRAM.
4. Interrupts, then a cooperative scheduler, then preemption.
5. Paging + user mode, if we decide privilege separation is worth the ALMs.
6. Storage through the APF file API; then the kernel loads from SD.
7. Programs, shell, whatever the kernel wants to expose.

## slow ideas parking lot

- a hardware task switch in the core (bake the scheduler into the CPU)
- console that is *also* the debugger: watch points in hardware, rendered on the framebuffer
- the 3D wire view as a live kernel profiler
- audio DSP on the 66 unused multipliers
