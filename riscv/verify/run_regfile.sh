#!/usr/bin/env bash
# The register file unit: x0, the edge, and the debugger's port.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build
cd verify
iverilog -g2012 -I ../hdl -o sim_regfile tb_regfile.v ../build/spade.sv
vvp sim_regfile "$@"
