#!/usr/bin/env bash
# Random programs, checked against the core's architectural properties instead of the simulator.
#
# The differential run (`run_random.sh`) catches a core that disagrees with its model. This one
# catches the other failure: a rule both the core and the model get wrong, because both were
# written from the same table. Nothing here needs a second implementation — every property is a
# condition on the RVFI port and the bus request, on every cycle of every program.
#
# One compile, one run per seed. `SEEDS` and `OPS` size the run; four is the "did I break the
# harness" count and thirty-two is the "did I break the core" count.
set -euo pipefail
cd "$(dirname "$0")/.."
[ -x "$HOME/.local/share/swim/bin/oss-cad-suite/bin/iverilog" ] && \
  export PATH="$HOME/.local/share/swim/bin/oss-cad-suite/bin:$PATH"
seeds="${SEEDS:-32}"
ops="${OPS:-48}"
swim build >/dev/null
mkdir -p build/arch
: >build/arch/dead.txt

cd verify
iverilog -g2012 -I ../hdl -o sim_arch tb_arch.v ../build/spade.sv

pass=0
for seed in $(seq 1 "$seeds"); do
  words=$(cargo run --quiet --manifest-path ../soc/Cargo.toml -- \
            random "$seed" "$ops" ../build/arch/program.hex ../build/arch/want.hex)
  if ! vvp sim_arch +PROGRAM=../build/arch/program.hex +CYCLES=40000 \
                     >"../build/arch/$seed.log" 2>&1; then
    echo "FAIL - seed $seed ($ops instructions, $words words)"
    grep -E "ARCH|RESULT" "../build/arch/$seed.log" | head -8
    exit 1
  fi
  pass=$((pass + 1))
  # A guard that never opened in this program means the property checked nothing here. That is
  # legitimate for one seed; a property dead in *every* program is a check passing by doing
  # nothing, and that is what the count below catches.
  grep -o "ARCH DEAD [a-z0-9-]*" "../build/arch/$seed.log" | awk '{print $3}' \
    >>../build/arch/dead.txt || true
done

dead=""
for tag in $(sort -u ../build/arch/dead.txt); do
  if [ "$(grep -c "^$tag$" ../build/arch/dead.txt)" -eq "$pass" ]; then dead="$dead $tag"; fi
done
if [ -n "$dead" ]; then
  echo "FAIL - guarded off in all $pass programs:$dead"
  exit 1
fi

echo "--- $pass programs of $ops instructions"
echo "RESULT: PASS - $pass random programs violate none of the architectural properties"
