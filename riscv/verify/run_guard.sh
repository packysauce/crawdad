#!/usr/bin/env bash
# The guard seam against the matcher it was cut from: same vectors, one answer.
#
# `matcher` is what the core calls today; `guard` is the seam the bus will call. Both are driven
# from the same inputs over every access kind, both privileges and every region boundary, plus the
# widths `check_regions` declines -- so this is the check that the packaging changed nothing, and it
# stays meaningful after the core stops calling `matcher`.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build >/dev/null
cd verify
iverilog -g2012 -s tb_guard -o sim_guard tb_guard.v ../build/spade.sv
vvp sim_guard
