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
# Generated Verilog goes in one directory of the Quartus project, named for it: `core/` and `spade/`
# then hold only what the carrier ships. A `.qsf` cannot name a path outside the project directory
# — Quartus stops reading its file list at that assignment — so "outside the project" is not an
# option, and "one obviously generated directory inside it" is the honest one.
mkdir -p board/pocket/src/fpga/generated
cp riscv/build/spade.clean.sv board/pocket/src/fpga/generated/spade.sv
echo "ok: riscv/build/spade.sv -> board/pocket/src/fpga/generated/spade.sv"
echo "ok: board/pocket/src/fpga/generated/machine.vh"
