#!/usr/bin/env bash
# Constrained-random programs, each against the simulator.
#
# One compile, one run per seed: the program and the expected state are files, so the expensive
# part (elaborating the SoC) happens once. `SEEDS` and `OPS` size the run; twelve is the "did I
# break the harness" count and two hundred is the "did I break the core" count.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
seeds="${SEEDS:-64}"
ops="${OPS:-48}"
swim build >/dev/null
mkdir -p build/random

cd verify
iverilog -g2012 -I ../hdl -o sim_random tb_random.v ../build/spade.sv

pass=0
for seed in $(seq 1 "$seeds"); do
  words=$(cargo run --quiet --manifest-path ../soc/Cargo.toml -- \
            random "$seed" "$ops" ../build/random/program.hex ../build/random/want.hex)
  if ! vvp sim_random +PROGRAM=../build/random/program.hex \
                      +WANT=../build/random/want.hex +WORDS="$words" >"../build/random/$seed.log" 2>&1; then
    echo "FAIL - seed $seed ($ops instructions)"
    grep -E "FAIL|disagreed" "../build/random/$seed.log" | head -5
    exit 1
  fi
  pass=$((pass + 1))
done
echo "--- $pass programs of $ops instructions"
echo "RESULT: PASS - $pass random programs end where the simulator says"
