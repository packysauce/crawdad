# os

The kernel and the programs above it — the L5/L6 planes in [PLAN.md](../docs/PLAN.md).

| path | what |
|---|---|
| `kernel/` | the first kernel: no_std, our own `_start`, `panic`, the screen, timer trap entry and exit port — built by `make kernel` to `riscv/build/kernel.bin`, which the generated RAM starts with. It zeroes `.bss`, sets `sp`, and runs two tasks on the core clock. The timer handler counts heartbeats; the foreground prints them between scheduler passes, after tasks finish their console lines. A task that never yields cannot reach a safe point |
| `hal/` | the seam between kernel and machine: `Need`, `Hal` (what a machine fills), `Soc` (what the kernel gets) — the clock, `Clock`/`Domain`/`Executor` for one future, `schedule` for a run queue with deadlines, `display` for the text layer, and an injectable protection contract with an opt-in Pocket PMP backend |
| `riscv/soc/src/consts.rs` | generated: the one table as constants, for the addresses and rates the kernel boots with |

The kernel never spells an address. A machine implements `Pocket::init`, which fills the HAL
from its own table by name and seals it — `soc::READY` — so the kernel holds a typed
platform, and a machine that forgets a device fails to compile instead of reading zero.

This is a peer of `riscv/` (the SoC) and `board/` (the Pocket), not a subdirectory of
either, because the kernel talks to the hardware through `hal` and to the board through
nothing at all.

The protection contract reports requested and effective rights separately and rejects unsupported
or unrepresentable policy rather than widening it. Its host recording test exercises the seam;
it does not establish a hosted OS port. The PMP backend is not installed at boot; see
[PMP.md](../docs/PMP.md) for locking, readback and gap-coverage limitations.
Candidate x86-64 and AArch64 mappings and the current contract's limits are in
[the protection design notes](../docs/protection.md).
