#!/usr/bin/env bash
# Build the Analogue Pocket bitstream.
# Quartus has no macOS build, so it runs in an amd64 Linux container.
# On Apple Silicon: Docker Desktop -> Settings -> General -> enable
#   "Use Virtualization framework" and "Use Rosetta for x86/amd64 emulation".
# Expect ~5-15 min under emulation for this small design.
set -euo pipefail
cd "$(dirname "$0")/.."

# The Verilog this is about to fit comes from Spade, so build it first. Without this `make
# bitstream` fits whatever `generated/spade.sv` happens to be lying there — a stale netlist that
# reports the timing of a design nobody is editing. It cost a session of experiments that came
# back byte-identical before anyone noticed.
./board/build.sh
IMG="${QUARTUS_IMAGE:-didiermalenfant/quartus:22.1-apple-silicon}"

# Native where Quartus exists (Linux), a container everywhere else (macOS). `docker` and
# `podman` are the same command line; QUARTUS_RUNTIME overrides the choice.
if command -v quartus_sh >/dev/null 2>&1; then
  RT=""
else
  RT="${QUARTUS_RUNTIME:-}"
  if [ -z "$RT" ]; then
    for candidate in docker podman; do
      if command -v "$candidate" >/dev/null 2>&1 && "$candidate" info >/dev/null 2>&1; then
        RT="$candidate"
        break
      fi
    done
  fi
  if [ -z "$RT" ]; then
    echo "error: no quartus_sh on PATH and no docker/podman daemon answering" >&2
    echo "       install one, or run this on a Linux box with Quartus. See \`make tools\`" >&2
    exit 1
  fi
  "$RT" image inspect "$IMG" >/dev/null 2>&1 || {
    echo "error: $RT does not have $IMG; run \`make quartus-image\` (about 19 GB)" >&2
    exit 1
  }
fi

./board/build.sh

cd board/pocket/src/fpga
q() {
  if [ -z "$RT" ]; then "$@"; else
    "$RT" run --rm --platform linux/amd64 -e HOME=/tmp -v "$PWD:/work" -w /work "$IMG" "$@"
  fi
}

q quartus_sh --flow compile ap_core
# The worst paths through the netlist that was just fitted, for `soc map path`. Seconds, because
# the netlist already exists — and the only place routing time can be told apart from logic time.
q quartus_sta -t paths.tcl
# Where every register landed, for `soc map occupancy`. Two seconds, and it is the only view of
# the device as a whole that the fitter offers.
q quartus_sta -t placement.tcl
# Where those nets fan out, for `soc map cone` — the file that says whether a change moved the
# path or only moved the problem. Three seconds.
q quartus_sta -t cone.tcl
q quartus_cpf -c -o bitstream_compression=on \
    output_files/ap_core.sof output_files/ap_core.rbf

# The Pocket wants the bitstream bit-reversed, named bitstream.rbf_r.
# pf-dev-tools lives in its own venv here, so don't rely on PATH.
PF_BIN="${PF_BIN:-$(command -v pf || true)}"
[ -n "$PF_BIN" ] || PF_BIN="$HOME/.venvs/pf/bin/pf"
if [ ! -x "$PF_BIN" ]; then
    echo "error: pf-dev-tools not found (pip install pf-dev-tools); tried PATH and ~/.venvs/pf/bin/pf" >&2
    echo "       the .rbf is built at board/pocket/src/fpga/output_files/ap_core.rbf — only the reversal is missing" >&2
    exit 1
fi
"$PF_BIN" reverse output_files/ap_core.rbf ../../output/bitstream.rbf_r
echo "ok: board/pocket/output/bitstream.rbf_r"
