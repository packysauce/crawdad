#!/usr/bin/env bash
# The Cargo runner for the QEMU test target: boot the test image, let it exit, pass the verdict on.
#
# Cargo calls this as `runner <path-to-elf>` and takes the exit status as the result, so the whole
# job is to make QEMU's status mean what the test said. The image reports through the board's own
# devices: the NS16550 for output and the SiFive test finisher at 0x0010_0000 for the verdict. It
# is not semihosting, because QEMU 11.1.4 on `-M virt` turns the semihosting `ebreak` into an
# ordinary breakpoint exception and traps to `mtvec`.
#
# A timeout is not optional: a kernel that spins would otherwise hang `cargo test` for ever, and a
# CI job that never finishes is worse than one that fails.
set -uo pipefail

elf="${1:?the runner needs the test ELF as its first argument}"
seconds="${QEMU_TIMEOUT:-30}"

if command -v timeout >/dev/null 2>&1; then
    limit=(timeout "$seconds")
elif command -v gtimeout >/dev/null 2>&1; then
    limit=(gtimeout "$seconds")
else
    # macOS has no `timeout`; perl is always there and `alarm` is the same idea.
    limit=(perl -e 'alarm shift; exec @ARGV' "$seconds")
fi

"${limit[@]}" qemu-system-riscv32 \
    -machine virt \
    -bios none \
    -m 128M \
    -nographic \
    -kernel "$elf"
status=$?

# 124 is `timeout`'s own code and perl's alarm leaves 142 (SIGALRM); both mean the test hung,
# which is a failure with a different cause and should not be reported as a verdict from the image.
if [ "$status" -eq 124 ] || [ "$status" -eq 142 ]; then
    echo "qemu-runner: the test image did not exit within ${seconds}s" >&2
    exit 124
fi

exit "$status"
