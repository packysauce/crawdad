#!/usr/bin/env bash
# The printed ALU against the netlist it replaced — over every input, not the vectors' cases.
#
# `run_alu.sh` asks "does it agree on the cases we thought of". This asks "is it the same
# function", and answers by mitering the two netlists and proving the difference output
# unsatisfiable. It is the only check here that says something the corner list cannot: a
# one-in-2^64 disagreement is still a disagreement.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/yosys" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"

swim build >/dev/null
cd verify

# Both tops are flattened before stashing: the printed ALU is built out of `wrapping_add` and
# friends, and a miter over a module whose submodules were left behind has cells the solver has
# no model for.
yosys -q -p "
    read_verilog -sv alu_reference.v
    prep -top alu -flatten
    rename alu gold
    design -stash gold

    read_verilog -sv ../build/spade.sv
    prep -top alu -flatten
    rename alu gate
    design -stash gate

    design -copy-from gold -as gold gold
    design -copy-from gate -as gate gate

    miter -equiv -flatten -make_assert gold gate miter
    sat -verify -prove-asserts miter
" > ../build/equiv.log 2>&1 || {
    echo "RESULT: FAIL - the printed ALU is not the netlist it replaced"
    tail -20 ../build/equiv.log
    exit 1
}

echo "RESULT: PASS - the printed ALU is the netlist it replaced, for every input"
