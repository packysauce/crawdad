#!/usr/bin/env bash
# Spade -> Verilog -> the Quartus project's source tree.
set -euo pipefail
cd "$(dirname "$0")/.."

# The Spade sources are generated from the machine table; they are not in git, so write them.
cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- machine

(cd riscv && swim build)
# Quartus truncates Spade's escaped identifiers at the '#', so flatten them
cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- sanitize riscv/build/spade.sv riscv/build/spade.clean.sv
mkdir -p board/pocket/src/fpga/spade
cp riscv/build/spade.clean.sv board/pocket/src/fpga/spade/spade.sv
echo "ok: riscv/build/spade.sv -> board/pocket/src/fpga/spade/spade.sv"
