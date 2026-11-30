#!/usr/bin/env bash
# Build mistral-cv (Cyclone V bitstream decompiler) inside a Linux container.
#
# Why a container: libmistral embeds generated blobs with `ld -r -b binary`, which macOS ld
# reads as something else and fails on ("path=binary").
# Why -j1: the gt150f/gt300f model generators are memory hogs and get OOM-killed (Error 137)
# when several run at once inside Docker's default ~7.7 GB. Serial builds fit.
#
# Result: $MISTRAL_DIR/build/mistral-cv/mistral-cv  (Linux/amd64, ~540 MB)
set -euo pipefail

MISTRAL_DIR="${MISTRAL_DIR:-$HOME/src/mistral}"
IMG="${MISTRAL_IMG:-debian:bookworm-slim}"

[ -d "$MISTRAL_DIR/.git" ] || git clone https://github.com/Ravenslofty/mistral "$MISTRAL_DIR"

docker run --rm -v "$MISTRAL_DIR:/src" -w /src "$IMG" bash -lc '
  set -e
  apt-get update -qq
  apt-get install -y -qq --no-install-recommends build-essential cmake python3 liblzma-dev >/dev/null 2>&1
  cmake -B build -DCMAKE_BUILD_TYPE=Release >/dev/null
  cmake --build build -j1 2>&1 | tail -3
  ls -la build/mistral-cv/mistral-cv
'

cat <<EOF

built: $MISTRAL_DIR/build/mistral-cv/mistral-cv

  ./build/mistral-cv/mistral-cv models
  ./build/mistral-cv/mistral-cv decomp 5CEBA4F23C8 ap_core.rbf ap_core.bt
  python3 $(cd "$(dirname "$0")" && pwd)/parse_routes.py ap_core.bt routes.json
EOF
