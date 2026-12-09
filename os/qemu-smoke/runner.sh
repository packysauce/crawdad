#!/usr/bin/env bash
# The Cargo runner for the QEMU test targets: boot the test image, read its verdict, pass it on.
#
# Cargo calls this as `runner <machine> <path-to-elf>` — the machine comes from the `runner` line
# in `.cargo/config.toml`, one per target triple — and takes the exit status as the result.
#
# The verdict is a line of text, not an exit code, because neither board has a device that exits
# QEMU: `sifive_u` models no test finisher at all (its map goes mrom 0x1000, then UARTs at
# 0x1001_0000), and a bare `-M virt` image that loops is indistinguishable from one that passed if
# the only signal is "QEMU stopped". Reading a marker also works on the physical HiFive, so the
# same image can be flashed later without changing how it reports.
#
# A timeout is not optional: an image that faults on its first load spins on a fetch at 0x0 for
# ever, and a CI job that never finishes is worse than one that fails.
set -uo pipefail

machine="${1:?the runner needs a machine name: virt or sifive_u}"
elf="${2:?the runner needs the test ELF as its second argument}"
seconds="${QEMU_TIMEOUT:-30}"

case "$machine" in
    virt)     emulator=qemu-system-riscv32 ;;
    sifive_u) emulator=qemu-system-riscv64 ;;
    *) echo "qemu-runner: unknown machine '$machine'" >&2; exit 2 ;;
esac

# `perl -e 'alarm'` is not a timeout here: QEMU traps SIGALRM and carries on, which is how the
# first version of this script hung for three minutes instead of three seconds.
if ! command -v gtimeout >/dev/null 2>&1; then
    echo "qemu-runner: needs gtimeout (brew install coreutils)" >&2
    exit 2
fi

# The verdict markers, so one runner boots a test image and a kernel. A kernel has no business
# printing a test harness's word.
pass_marker="${QEMU_PASS:-qemu-smoke: PASS}"
fail_marker="${QEMU_FAIL:-qemu-smoke: FAIL}"

log=$(mktemp -t qemu-smoke)
trap 'rm -f "$log"' EXIT

# `-serial mon:stdio` is what lets a *character* reach the guest: QEMU's default `-nographic`
# wiring already routes stdin to the serial port, and `QEMU_INPUT` puts one there before the image
# gets far enough to poll. Without it the image reports "no key waiting", which is true and dull.
if [ -n "${QEMU_INPUT:-}" ]; then
    # Delayed, and that is a device fact rather than a test hack: the SiFive UART's receiver is
    # **off** until the image enables it, and a byte arriving while it is off is *dropped* — while a
    # 16550's fifo keeps it. `-T` would hide that difference.
    #
    # Half a second, not fifty milliseconds: at 0.05 the byte sometimes arrived before the guest had
    # brought the receiver up and the kernel reported `0 keys`, which is a race in the harness
    # masquerading as a bug in the driver. It reproduced about one run in three.
    ( sleep "${QEMU_INPUT_DELAY:-0.5}"; printf '%s' "$QEMU_INPUT" ) | \
        "$emulator" -machine "$machine" -bios none -m 128M -nographic -kernel "$elf" >"$log" 2>&1 &
else
    "$emulator" -machine "$machine" -bios none -m 128M -nographic -kernel "$elf" >"$log" 2>&1 &
fi
qemu=$!

status=124
for _ in $(seq 1 $((seconds * 10))); do
    if grep -qF "$pass_marker" "$log" 2>/dev/null; then status=0; break; fi
    if grep -qF "$fail_marker" "$log" 2>/dev/null; then status=1; break; fi
    if ! kill -0 "$qemu" 2>/dev/null; then
        # QEMU stopped on its own, which on these machines means it died, not that the test passed.
        status=1
        break
    fi
    sleep 0.1
done

kill "$qemu" 2>/dev/null
wait "$qemu" 2>/dev/null

cat "$log"
if [ "$status" -eq 124 ]; then
    echo "qemu-runner: no verdict within ${seconds}s on $machine" >&2
fi
exit "$status"
