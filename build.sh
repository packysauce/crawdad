#!/usr/bin/env bash
# Spade -> Verilog -> the Quartus project's source tree.
set -euo pipefail
cd "$(dirname "$0")"
swim build
# Quartus truncates Spade's escaped identifiers at the '#', so flatten them
python3 tools/sanitize_verilog.py build/spade.sv build/spade.clean.sv
mkdir -p pocket/src/fpga/spade
cp build/spade.clean.sv pocket/src/fpga/spade/spade.sv
echo "ok: build/spade.sv -> pocket/src/fpga/spade/spade.sv"
