#!/bin/sh
# nextpnr-mistral flow, the Quartus-free one.
#
# Runs on the machine that has the toolchain (puter): yosys 0.66 + a
# nextpnr-mistral built against mistral@ebfc0dd, the revision nextpnr's CI pins
# (.github/workflows/arch_ci.yml). The public mistral HEAD is years newer and
# will not compile the backend -- see docs/BITSTREAM.md.
#
#   board/nextpnr.sh [design]      default: np/blinky
#
# Produces <design>.json, <design>.rbf in the directory you run it from.
set -eu

SRC=${1:-np/blinky}
DEVICE=${DEVICE:-5CEBA4F23C8}
OUT=${OUT:-$(basename "$SRC")}

yosys -p "read_verilog $SRC.v; synth_intel_alm -family cyclonev -top $OUT; write_json $OUT.json"

nextpnr-mistral --device "$DEVICE" \
    --qsf "$SRC.qsf" \
    --json "$OUT.json" \
    --rbf "$OUT.rbf" \
    --freq 74.25 \
    --timing-allow-fail \
    ${SEED:+--seed "$SEED"}

echo "wrote $OUT.rbf"
