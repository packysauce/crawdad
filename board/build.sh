#!/usr/bin/env bash
# Spade -> Verilog -> the Quartus project's source tree.
set -euo pipefail
cd "$(dirname "$0")/.."

(cd riscv && swim build)
# The instantiation of what was just built: widths from the table, so a port that changes in
# Spade is a build failure here rather than a truncation in Quartus.
cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- machine >/dev/null
# Quartus truncates Spade's escaped identifiers at the '#', so flatten them
cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- sanitize riscv/build/spade.sv riscv/build/spade.clean.sv
mkdir -p board/pocket/src/fpga/spade
cp riscv/build/spade.clean.sv board/pocket/src/fpga/spade/spade.sv
echo "ok: riscv/build/spade.sv -> board/pocket/src/fpga/spade/spade.sv"
echo "ok: board/pocket/src/fpga/core/machine.vh"
