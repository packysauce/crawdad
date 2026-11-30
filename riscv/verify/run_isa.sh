#!/usr/bin/env bash
# The generated decoder against the table it came from: every legal word, then a few illegal.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build
cd verify
iverilog -g2012 -I ../hdl -o sim_isa tb_isa.v ../hdl/picorv32_core.v ../vendor/picorv32/picorv32.v ../build/spade.sv
vvp sim_isa
