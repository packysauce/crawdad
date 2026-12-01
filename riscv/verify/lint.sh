#!/usr/bin/env bash
# The two static checks a synthesis tool forgives and a reviewer does not.
#
# verilator lints the generated Verilog; yosys builds the synthesis view and asserts the things
# that are silently wrong in simulation — multiple drivers, inferred latches, combinational loops.
# Spade's own temporaries are unused by construction, so that class is off; everything else is a
# failure.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/yosys" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build

echo "--- verilator lint"
lint=$(verilator --lint-only -Wall -Wno-fatal \
    -Wno-UNUSEDSIGNAL -Wno-VARHIDDEN -Wno-DECLFILENAME -Wno-EOFNEWLINE \
    --top-module pocket -Ihdl build/spade.sv 2>&1 | grep -E "^%(Warning|Error)" || true)
if [ -n "$lint" ]; then
  echo "$lint" | head -40
  echo "FAIL: verilator lint"
  exit 1
fi
echo "RESULT: PASS - verilator lint is clean"

echo "--- yosys synthesis view"
if yosys -q -p "read_verilog -sv build/spade.sv; hierarchy -top pocket; proc; check -assert" 2>&1 | grep -q .; then
  echo "FAIL: yosys check"
  exit 1
fi
echo "RESULT: PASS - yosys finds no multiple drivers, latches or loops"
