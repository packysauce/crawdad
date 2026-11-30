#!/usr/bin/env bash
# The generated bus decode, against riscv/machine.toml at every region boundary.
# No CPU and no bus: this is the bottom layer's harness.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build
cd verify
iverilog -g2012 -o sim_machine tb_machine.v ../build/spade.sv ../hdl/picorv32_core.v ../vendor/picorv32/picorv32.v
vvp sim_machine
