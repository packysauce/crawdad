#!/usr/bin/env bash
# Fit the test core.
#
# The picture *is* the counters: red ramps across the line, green down the frame, blue is one bit
# that flips about once a second. No machine, no SDRAM, no bridge — forty-odd LEs of nothing,
# on the same carrier and the same pins as the real core.
#
# That is the point. Forty-odd LEs means the bitstream can be read (`board/mistral.sh decomp`, then
# `soc bitnet`), which means an edit to it has a prediction attached before it is flashed. The full
# core cannot offer that: 6,669 LUTs and no names.
#
#   board/testcore.sh        fit it — leaves board/pocket/src/fpga/output_files/ap_core_test.rbf
#
# The project is `ap_core_test.qsf`, a copy of the real one whose only differences are the file list
# (`test/core_top.v` instead of the Spade build and the bridge) and nothing else: same device, same
# pins, same constraints. So a result here is a result about the real board.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# A path on the command line is relative to where it was typed, not to the repo.
invoked_from="$PWD"

cd "$ROOT/board/pocket/src/fpga"
. "$ROOT/board/runtime.sh"

PROJECT="${1:-ap_core_test}"
q quartus_sh --flow compile "$PROJECT" >/dev/null
q quartus_cpf -c "output_files/$PROJECT.sof" "output_files/$PROJECT.rbf" >/dev/null
echo "ok: $PWD/output_files/$PROJECT.rbf"
echo "    $invoked_from"
