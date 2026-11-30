#!/usr/bin/env bash
# Build the Analogue Pocket bitstream.
# Quartus has no macOS build, so it runs in an amd64 Linux container.
# On Apple Silicon: Docker Desktop -> Settings -> General -> enable
#   "Use Virtualization framework" and "Use Rosetta for x86/amd64 emulation".
# Expect ~5-15 min under emulation for this small design.
set -euo pipefail
cd "$(dirname "$0")/.."
IMG="${QUARTUS_IMAGE:-didiermalenfant/quartus:22.1-apple-silicon}"

./platform/build.sh

cd platform/pocket/src/fpga
q() { docker run --rm --platform linux/amd64 -e HOME=/tmp -v "$PWD:/work" -w /work "$IMG" "$@"; }

q quartus_sh --flow compile ap_core
q quartus_cpf -c -o bitstream_compression=on \
    output_files/ap_core.sof output_files/ap_core.rbf

# The Pocket wants the bitstream bit-reversed, named bitstream.rbf_r.
# pf-dev-tools lives in its own venv here, so don't rely on PATH.
PF_BIN="${PF_BIN:-$(command -v pf || true)}"
[ -n "$PF_BIN" ] || PF_BIN="$HOME/.venvs/pf/bin/pf"
if [ ! -x "$PF_BIN" ]; then
    echo "error: pf-dev-tools not found (pip install pf-dev-tools); tried PATH and ~/.venvs/pf/bin/pf" >&2
    echo "       the .rbf is built at platform/pocket/src/fpga/output_files/ap_core.rbf — only the reversal is missing" >&2
    exit 1
fi
"$PF_BIN" reverse output_files/ap_core.rbf ../../output/bitstream.rbf_r
echo "ok: platform/pocket/output/bitstream.rbf_r"
