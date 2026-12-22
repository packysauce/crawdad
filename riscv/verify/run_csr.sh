#!/usr/bin/env bash
# The CSR file unit against the isa crate's own model.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
swim build
cd verify
iverilog -g2012 -I ../hdl -o sim_csr tb_csr.v ../build/spade.sv
vvp sim_csr "$@"
