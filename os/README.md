# os

The kernel and the programs above it — the L5/L6 planes in [PLAN.md](../docs/PLAN.md).

| path | what |
|---|---|
| `kernel/` | the first kernel: no_std, our own `_start`, `panic`, the screen, timer trap entry and exit port — built by `make kernel` to `riscv/build/kernel.bin`, which the generated RAM starts with. The timer handler counts heartbeats; the foreground prints them after its display lines, so interrupts cannot split the console stream |
| `hal/` | the seam between kernel and machine: `Need`, `Hal` (what a machine fills), `Soc` (what the kernel gets) — the clock, `Clock`/`Domain`/`Executor` for one future, `schedule` for a run queue with deadlines, and `display` for the text layer the kernel draws on |
| `riscv/soc/src/consts.rs` | generated: the one table as constants, for the addresses and rates the kernel boots with |

The kernel never spells an address. A machine implements `Pocket::init`, which fills the HAL
from its own table by name and seals it — `soc::READY` — so the kernel holds a typed
platform, and a machine that forgets a device fails to compile instead of reading zero.

This is a peer of `riscv/` (the SoC) and `board/` (the Pocket), not a subdirectory of
either, because the kernel talks to the hardware through `hal` and to the board through
nothing at all.
