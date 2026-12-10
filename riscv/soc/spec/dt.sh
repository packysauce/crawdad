#!/usr/bin/env bash
# Download the FU540's device tree — the board's own table of what is at which address.
#
# The HiFive Unleashed row in `riscv/soc/src/machine.rs` was typed from the FU540 manual, which is a
# PDF: nothing can check a PDF. SiFive publishes the same board as a device tree and Linux carries it,
# which is what `arch/riscv/boot/dts/sifive/` is, so the row can be checked against the table the
# board actually boots from. It found the first bug the manual could not have: the row said UART0 was
# PLIC source 10 — which is `virt`'s 16550 and the FU540's GPIO3 — where the DTSI says 4.
#
# Two files, because the SoC and the board are two layers: `fu540-c000.dtsi` has the PLIC and UART0,
# and `hifive-unleashed-a00.dts` has the 8 GiB of DDR the SoC does not know about.
#
# Pinned to a commit like the other three fetches, so two machines building today's tree agree about
# what the board is.
set -euo pipefail

# The last commit that touched `arch/riscv/boot/dts/sifive`, which is the newest revision at which
# both files exist as read. A per-file SHA would pin the two to different trees.
COMMIT="${DT_COMMIT:-123b5eb726fd1c93dbc0a7e7fca81680f81a790b}"
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$HERE/fu540"

wanted=(fu540-c000.dtsi hifive-unleashed-a00.dts)

if [ -f "$OUT/COMMIT" ] && [ "$(cat "$OUT/COMMIT")" = "$COMMIT" ]; then
    have=1
    for file in "${wanted[@]}"; do
        [ -f "$OUT/$file" ] || have=0
    done
    if [ "$have" = 1 ]; then
        echo "ok: riscv/soc/spec/fu540 at ${COMMIT:0:12}"
        exit 0
    fi
fi

mkdir -p "$OUT"
for file in "${wanted[@]}"; do
    if ! curl -fsSL -o "$OUT/$file" \
        "https://raw.githubusercontent.com/torvalds/linux/$COMMIT/arch/riscv/boot/dts/sifive/$file"
    then
        echo "dt.sh: could not fetch $file at ${COMMIT:0:12}" >&2
        exit 1
    fi
done
echo "$COMMIT" > "$OUT/COMMIT"

echo "ok: riscv/soc/spec/fu540 — ${#wanted[@]} device tree files at ${COMMIT:0:12}"
