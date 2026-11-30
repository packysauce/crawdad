#!/usr/bin/env bash
# The CPU alone, against a memory that answers in the same cycle.
#
# Proves picorv32, the shim and the first program independently of the bus: it prints Hi and
# exits 0. A failure here means the CPU or the ROM; a pass means the bus's handshake.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
cd verify
iverilog -g2012 -I ../hdl -o sim_cpu tb_cpu.v ../hdl/picorv32_core.v ../vendor/picorv32/picorv32.v
vvp sim_cpu | grep -q 'EXIT 0'
echo "RESULT: PASS - the CPU runs the program (console + exit)"
