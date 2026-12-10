#!/usr/bin/env bash
# Download the PLIC specification — the document the interrupt controller's memory map obeys.
#
# This is not the ISA and not a device's manual: the platform-level interrupt controller has its own
# specification, in its own repository, written in AsciiDoc. It is where the four block offsets and
# the two strides in `hal::plic` come from — `base + 0x200000` for context 0's threshold, `0x1000`
# between contexts, `0x80` of enable bits per context — and every one of those was typed by hand
# here before a reader pointed at the source.
#
# Pinned to a commit like the other two, because two machines building today's tree should agree
# about what the controller does.
set -euo pipefail

# `master`, not `main`: this repository predates the rename and kept the old name. This is that
# branch's head at the time of writing, pinned as the other fetches are.
COMMIT="${PLIC_SPEC_COMMIT:-f8ec1b7e9b1a92c34af8e0ab7eb33838813785a3}"
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$HERE/plic"

if [ -f "$OUT/COMMIT" ] && [ "$(cat "$OUT/COMMIT")" = "$COMMIT" ] && [ -f "$OUT/riscv-plic.adoc" ]; then
    echo "ok: riscv/isa/spec/plic at ${COMMIT:0:12}"
    exit 0
fi

mkdir -p "$OUT"
if ! curl -fsSL -o "$OUT/riscv-plic.adoc" \
    "https://raw.githubusercontent.com/riscv/riscv-plic-spec/$COMMIT/riscv-plic.adoc"
then
    echo "plic.sh: could not fetch the PLIC spec at ${COMMIT:0:12}" >&2
    exit 1
fi
curl -fsSL -o "$OUT/LICENSE" "https://raw.githubusercontent.com/riscv/riscv-plic-spec/$COMMIT/LICENSE" || true
echo "$COMMIT" > "$OUT/COMMIT"

echo "ok: riscv/isa/spec/plic — $(wc -l < "$OUT/riscv-plic.adoc" | tr -d ' ') lines of PLIC spec at ${COMMIT:0:12}"
