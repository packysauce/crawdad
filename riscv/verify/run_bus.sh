#!/usr/bin/env bash
# The generated bus: decode, dispatch, mux, and the two addresses with no device.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build
cd verify
iverilog -g2012 -o sim_bus tb_bus.v ../build/spade.sv
vvp sim_bus
