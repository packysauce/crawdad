#!/usr/bin/env bash
# Whole-core simulation with iverilog: boots APF + core_top + the Spade video and SDRAM
# blocks, captures a frame and counts DRAM commands.
#
# Two things have to be worked around, neither of which touches the vendor RTL:
#  1. core_top.v / core_bridge_cmd.v use signals before declaring them. Quartus accepts it,
#     iverilog does not, so sim/hoist_decls.py generates patched copies under sim/build/.
#  2. The four megafunctions are behavioural stubs (sim/quartus_stubs.v).
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"

FPGA=pocket/src/fpga
mkdir -p sim/build

python3 sim/hoist_decls.py "$FPGA/apf/apf_top.v"             sim/build/apf_top.v
python3 sim/hoist_decls.py "$FPGA/core/core_top.v"           sim/build/core_top.v
python3 sim/hoist_decls.py "$FPGA/core/core_bridge_cmd.v"    sim/build/core_bridge_cmd.v
python3 sim/hoist_decls.py "$FPGA/apf/io_bridge_peripheral.v" sim/build/io_bridge_peripheral.v
python3 sim/hoist_decls.py "$FPGA/apf/io_pad_controller.v"     sim/build/io_pad_controller.v
# iverilog (like the LRM) rejects procedural assignments to an inout reg; the bridge is idle
# in this testbench, so model those three pads as outputs.
python3 - sim/build/io_bridge_peripheral.v sim/build/io_pad_controller.v <<'PY'
import re, sys
for p in sys.argv[1:]:
    t = open(p, newline='').read()
    t = re.sub(r'(?m)^inout(\s+)reg(\s+)(\w+)', r'output\1reg\2\3', t)
    open(p, 'w', newline='').write(t)
PY

iverilog -g2005-sv -o sim/build/pocketsim \
  -y "$FPGA/apf" -y "$FPGA/core" -y "$FPGA/core/mf_pllbase" \
  sim/tb_pocket.v sim/quartus_stubs.v \
  sim/build/apf_top.v "$FPGA/apf/common.v" \
  "$FPGA/apf/mf_datatable.v" "$FPGA/apf/mf_ddio_bidir_12.v" \
  sim/build/io_bridge_peripheral.v sim/build/io_pad_controller.v \
  sim/build/core_top.v sim/build/core_bridge_cmd.v \
  "$FPGA/core/mf_pllbase.v" "$FPGA/core/pin_ddio_clk.v" \
  "$FPGA/core/mf_pllbase/mf_pllbase_0002.v" "$FPGA/spade/spade.sv" 2>&1 | \
  grep -vE "warning:|Pruning|coerced" || true

cd sim && vvp build/pocketsim && python3 ../../tools/ppm2png.py frame.ppm frame.png
