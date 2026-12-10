#!/usr/bin/env bash
# Two views of one machine: what QEMU thinks its devices are doing, next to what the kernel thinks.
#
# The kernel can only print what it *reads back*; the emulator can be asked directly. When those two
# disagree, the question is which one is wrong — and this is how that got answered once. The SiFive
# UART's `ip` read back with the receive watermark set (`0x2`) while the PLIC's pending word stayed
# `0x0`, and the conclusion drawn was that QEMU's `sifive_u` does not connect the UART's IRQ line to
# the PLIC. It does: `sifive_u.c` hands UART0's IRQ to `SIFIVE_U_UART0_IRQ`, which is **4**. The
# kernel was enabling source 10 — `virt`'s 16550, and this board's GPIO3 — so the line asserted into
# a source nobody was listening to. Read back what you write: `0x0` in pending is evidence about the
# number you enabled, not only about the wiring.
#
#     os/qemu-smoke/view.sh virt|sifive_u <elf> [seconds] [addr ...]
#
# Default addresses are this repository's: the UART and the four PLIC blocks a driver touches.
set -uo pipefail

machine="${1:?usage: view.sh <machine> <elf> [seconds] [addr ...]}"
elf="${2:?usage: view.sh <machine> <elf> [seconds] [addr ...]}"
seconds="${3:-1.5}"
shift 3 2>/dev/null || shift $#

case "$machine" in
    virt)     emulator=qemu-system-riscv32; uart=0x10000000; plic=0x0c000000 ;;
    sifive_u) emulator=qemu-system-riscv64; uart=0x10010000; plic=0x0c000000 ;;
    *) echo "view.sh: unknown machine '$machine'" >&2; exit 2 ;;
esac

if [ "$#" -eq 0 ]; then
    set -- "$uart" "$((plic + 0x1000))" "$((plic + 0x2000))" "$((plic + 0x200000))"
fi

socket=$(mktemp -u -t qemu-view)
fifo=$(mktemp -u -t qemu-in)
log=$(mktemp -t qemu-out)
mkfifo "$fifo"
trap 'rm -f "$socket" "$fifo" "$log"' EXIT

# The guest is fed nothing here: a view is a snapshot, not a conversation. If you want to see what a
# keystroke does, pipe it in yourself — see the kernel's own `make qemu-kernel`.
( sleep "$seconds" ) > "$fifo" &
"$emulator" -machine "$machine" -bios none -m 128M -nographic \
    -monitor "unix:$socket,server,nowait" -kernel "$elf" < "$fifo" > "$log" 2>&1 &
qemu=$!
sleep "$seconds"

{
    for addr in "$@"; do
        printf 'xp/8wx %s\n' "$addr"
    done
    printf 'quit\n'
} | nc -U "$socket" 2>/dev/null | grep -E '^[0-9a-f]{8}:' 

wait "$qemu" 2>/dev/null
echo "--- the kernel's own output ---"
grep -E 'kernel:|FAIL|PASS' "$log" | head -8
