#!/usr/bin/env bash
# Build the machine as a C++ model and run it.
#
# Verilator turns the whole SoC — picorv32, the generated bus, every device — into a class with
# an eval(), so a host program can clock it as fast as the CPU allows. That is the foundation for
# an interactive simulator: a window, a framebuffer, and keys become inputs.
#
# This runner is the headless half: it prints what the machine says and stops when it halts.
set -euo pipefail
cd "$(dirname "$0")/../.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/verilator" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"

( cd riscv && swim build >/dev/null )
verilator --cc --exe --build -j 4 -Wno-fatal --top-module pocket \
  -Mdir riscv/build/vsim -Iriscv/hdl \
  riscv/build/spade.sv riscv/hdl/picorv32_core.v riscv/vendor/picorv32/picorv32.v \
  riscv/vsim/main.cpp >/dev/null
./riscv/build/vsim/Vpocket
