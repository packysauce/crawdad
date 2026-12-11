#!/usr/bin/env bash
# The phasor's eight states, in order, and the negation on its own.
#
# The period check in `run.sh` cannot see a wrong negation -- `3 - a` is as much a bijection as `2 - a` and
# has the same period -- so this asserts the orbit: which coefficient is plus one at each turn, and that
# `-(+1)` is `-1` rather than zero.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build >/dev/null
cd verify
iverilog -g2012 -s tb_phasor -o sim_phasor tb_phasor.v ../build/spade.sv
vvp sim_phasor
