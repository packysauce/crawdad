#!/usr/bin/env bash
# Whole-core simulation with iverilog: boots APF + core_top + the Spade video and SDRAM
# blocks, captures a frame and counts DRAM commands.
#
# Two things have to be worked around, neither of which touches the vendor RTL:
#  1. core_top.v / core_bridge_cmd.v use signals before declaring them. Quartus accepts it,
#     iverilog does not, so `soc hoist` generates patched copies under sim/build/.
#  2. The four megafunctions are behavioural stubs (sim/quartus_stubs.v).
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"

FPGA=pocket/src/fpga
mkdir -p sim/build

cargo run --quiet --manifest-path ../riscv/soc/Cargo.toml -- hoist "$FPGA/apf/apf_top.v" sim/build/apf_top.v
cargo run --quiet --manifest-path ../riscv/soc/Cargo.toml -- hoist "$FPGA/core/core_top.v" sim/build/core_top.v
cargo run --quiet --manifest-path ../riscv/soc/Cargo.toml -- hoist "$FPGA/core/core_bridge_cmd.v" sim/build/core_bridge_cmd.v
cargo run --quiet --manifest-path ../riscv/soc/Cargo.toml -- hoist "$FPGA/apf/io_bridge_peripheral.v" sim/build/io_bridge_peripheral.v
cargo run --quiet --manifest-path ../riscv/soc/Cargo.toml -- hoist "$FPGA/apf/io_pad_controller.v" sim/build/io_pad_controller.v
# iverilog (like the LRM) rejects procedural assignments to an inout reg; the bridge is idle
# in this testbench, so model those three pads as outputs.
cargo run --quiet --manifest-path ../riscv/soc/Cargo.toml -- pads \
  sim/build/io_bridge_peripheral.v sim/build/io_pad_controller.v

iverilog -g2005-sv -o sim/build/pocketsim \
  -y "$FPGA/apf" -y "$FPGA/core" -y "$FPGA/core/mf_pllbase" \
  sim/tb_pocket.v sim/quartus_stubs.v \
  sim/build/apf_top.v "$FPGA/apf/common.v" \
  "$FPGA/apf/mf_datatable.v" "$FPGA/apf/mf_ddio_bidir_12.v" \
  sim/build/io_bridge_peripheral.v sim/build/io_pad_controller.v \
  sim/build/core_top.v sim/build/core_bridge_cmd.v \
  "$FPGA/core/mf_pllbase.v" "$FPGA/core/pin_ddio_clk.v" \
  "$FPGA/core/mf_pllbase/mf_pllbase_0002.v" "$FPGA/generated/spade.sv" 2>&1 | \
  grep -vE "warning:|Pruning|coerced" || true

cd sim && vvp build/pocketsim && cargo run --quiet --manifest-path ../../riscv/soc/Cargo.toml -- ppm2png frame.ppm frame.png
