#!/usr/bin/env bash
# Cycle-accurate diff of the Spade video generator against the template's
# original Verilog timing (verify/orig.v), plus pattern checks.
# Needs iverilog: `swim install-tools` puts it in ~/.local/share/swim/bin/oss-cad-suite/bin
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build
cd verify
iverilog -g2012 -o sim tb.v orig.v ../build/spade.sv ../hdl/picorv32_core.v ../vendor/picorv32/picorv32.v
vvp sim
