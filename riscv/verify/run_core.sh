#!/usr/bin/env bash
# The core against the simulator: one program, one final register file.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build
cd verify
iverilog -g2012 -I ../hdl -o sim_core tb_core.v ../build/spade.sv
vvp sim_core "$@"
iverilog -g2012 -s tb_pmp -I ../hdl -o sim_pmp tb_pmp.v ../build/spade.sv
vvp sim_pmp "$@"
iverilog -g2012 -s tb_pmp_match -I ../hdl -o sim_pmp_match tb_pmp_match.v ../build/spade.sv
vvp sim_pmp_match "$@"
iverilog -g2012 -s tb_pmp_faults -I ../hdl -o sim_pmp_faults tb_pmp_faults.v ../build/spade.sv
vvp sim_pmp_faults "$@"
