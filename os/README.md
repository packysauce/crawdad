# os

The kernel and the programs above it — the L5/L6 planes in [PLAN.md](../docs/PLAN.md).

| path | what |
|---|---|
| `kernel/` | the first kernel: no_std, our own `_start`, `panic`, and the console + exit ports — built by `make kernel` to `riscv/build/kernel.bin`, which the generated RAM starts with |
| `hal/` | the seam between kernel and machine: `Need`, `Hal` (what a machine fills), `Platform` (what the kernel gets) |
| `src/machine.rs` | generated: the one table as constants, for the linker script and boot code |

The kernel never spells an address. A machine implements `Pocket::init`, which fills the HAL
from its own table by name and seals it — `machine::PLATFORM` — so the kernel holds a typed
platform, and a machine that forgets a device fails to compile instead of reading zero.

This is a peer of `riscv/` (the machine) and `platform/` (the Pocket), not a subdirectory of
either, because the kernel talks to the hardware through `hal` and to the board through
nothing at all.
