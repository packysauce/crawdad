#!/usr/bin/env bash
# The generated core against the simulator, instruction for instruction.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build
cd verify
iverilog -g2012 -I ../hdl -o sim_exec tb_exec.v ../build/spade.sv
vvp sim_exec "$@"
