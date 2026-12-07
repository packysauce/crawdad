#!/usr/bin/env bash
# Build the machine as a C++ model and run it.
#
# Verilator turns the whole SoC — our core, the generated bus, every device — into a class with
# an eval(), so a host program can clock it as fast as the CPU allows. That is the foundation for
# an interactive simulator: a window, a framebuffer, and keys become inputs.
#
# This runner is the headless half: it prints what the machine says and stops when it halts.
set -euo pipefail
cd "$(dirname "$0")/../.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/verilator" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"

# The image the model boots from is generated: `make machine` writes `bram.spade` with whatever
# `kernel.bin` says, so a kernel built after the last `machine` is a machine running the old one.
# Running it here is the difference between a transcript and a stale transcript — the same trap
# `board/quartus.sh` documents, and it cost a run of `make vsim` that printed half a program.
cargo run --quiet --manifest-path riscv/soc/Cargo.toml -- machine >/dev/null
( cd riscv && swim build >/dev/null )
verilator --cc --exe --build -j 4 -Wno-fatal --top-module pocket \
  -Mdir riscv/build/vsim -Iriscv/hdl \
  riscv/build/spade.sv \
  riscv/vsim/main.cpp >/dev/null
./riscv/build/vsim/Vpocket
