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

The machine table gives the kernel an 8 KiB code RAM at `0x0000–0x1fff` and a separate 8 KiB
data/stack RAM at `0x4000–0x5fff`; the framebuffer remains between them. The linker takes its
bounds from that table, puts reset, trap entry, code and read-only data in the first RAM, and
initialized data and BSS in the second. The image preloads both RAMs; startup clears BSS and
checks initialized data, BSS and a stack write before running the scheduler. The linker reserves
at least 2 KiB for stack, but there is no runtime stack-overflow guard.

The requested code rights are RX and the data/stack rights are RW. They are separately encodable
in Pocket PMP, but neither the RAM devices nor reset PMP state enforce these rights. The kernel
does not install a boot policy, so this layout is **not enforced W^X**. Exact whole-machine PMP
policy is still blocked by the table's write-only framebuffer, console and exit requests, which
base PMP cannot represent; see #71.

This is a peer of `riscv/` (the SoC) and `board/` (the Pocket), not a subdirectory of
either, because the kernel talks to the hardware through `hal` and to the board through
nothing at all.

The protection contract reports requested and effective rights separately and rejects unsupported
or unrepresentable policy rather than widening it. Its host recording test exercises the seam;
it does not establish a hosted OS port. The PMP backend is not installed at boot; see
[PMP.md](../docs/PMP.md) for locking, readback and gap-coverage limitations.
Candidate x86-64 and AArch64 mappings and the current contract's limits are in
[the protection design notes](../docs/protection.md).
