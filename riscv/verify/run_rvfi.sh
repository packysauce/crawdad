#!/usr/bin/env bash
# The RVFI unit: the retirement record and the order that counts it.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build
cd verify
iverilog -g2012 -I ../hdl -o sim_rvfi tb_rvfi.v ../build/spade.sv
vvp sim_rvfi "$@"
