#!/usr/bin/env bash
# The three devices, driven through the bus interface they will share.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build
cd verify
iverilog -g2012 -o sim_devices tb_devices.v ../build/spade.sv ../hdl/picorv32_core.v ../vendor/picorv32/picorv32.v
vvp sim_devices
