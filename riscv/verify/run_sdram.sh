#!/usr/bin/env bash
# SDRAM controller test: drives the Spade controller against a behavioural SDRAM model that
# enforces tRCD/tRP/tRAS/tRC/tRFC/tMRD and the refresh deadline. Passes only with zero
# data errors AND zero timing violations.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build
cd verify
iverilog -g2012 -o sim_sdram tb_sdram.v sdram_model.v ../build/spade.sv ../hdl/picorv32_core.v ../vendor/picorv32/picorv32.v
vvp sim_sdram
