# os

The kernel and the programs above it — the L5/L6 planes in [PLAN.md](../docs/PLAN.md).

Empty on purpose: the machine has to exist before anything can run on it. This is a peer of
`riscv/` (the machine) and `platform/` (the Pocket), not a subdirectory of either, because the
kernel talks to the hardware through the generated register table and to the board through
nothing at all.
