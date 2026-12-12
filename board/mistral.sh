#!/usr/bin/env bash
# Mistral: read, edit and re-emit a Cyclone V bitstream — without Quartus.
#
# The round trip is proven byte-identical on this design (`cycle`), and a hand-edited `.bt` re-emits a
# bitstream that matches Quartus's own fit to **10 bits**, all of them header metadata in bytes 188-295
# (a design identity field, not a CRC: Mistral writes the per-frame `crc16` and the CRAM `crc32` itself).
#
# So the loop is:
#
#   Quartus once  ->  .rbf  --decomp-->  .bt  --edit-->  .bt --comp--> .rbf
#                     ^                                              |
#                     +------------- no Quartus after this point ----+
#
# `make bitstream` still uses Quartus; this is the path for a change that is a *setting* rather than a
# structure — a LUT mask, a register enable, a route. For a new circuit, Quartus bootstraps the first
# template and everything after it is text.
#
#   board/mistral.sh build                                   clone and build (one time, ~5 min)
#   board/mistral.sh decomp <in.rbf> <out.bt>                bitstream -> text
#   board/mistral.sh comp   <in.bt>  <out.rbf>               text -> bitstream
#   board/mistral.sh diff   <a.rbf>  <b.rbf>                 what changed, in block coordinates
#   board/mistral.sh routes <in.rbf>                         every active route
#
# The model is the Analogue Pocket's part. Mistral's die table starts with `{ "e50f", "5CEBA4F23C7" }`,
# and `5CEBA4F23C8` is the same die at a faster speed grade.
set -euo pipefail
cd "$(dirname "$0")/.."
MODEL="${MISTRAL_MODEL:-5CEBA4F23C8}"
HERE="$PWD"
MISTRAL_DIR="${MISTRAL_DIR:-}"
for candidate in "$HOME/mistral" "$HOME/src/mistral"; do
  [ -n "$MISTRAL_DIR" ] && break
  [ -x "$candidate/build/mistral-cv/mistral-cv" ] && MISTRAL_DIR="$candidate"
done
MISTRAL_DIR="${MISTRAL_DIR:-$HOME/mistral}"

bin() { echo "$MISTRAL_DIR/build/mistral-cv/mistral-cv"; }

case "${1:-}" in
  build)
    [ -d "$MISTRAL_DIR" ] || git clone --depth 1 https://github.com/Ravenslofty/mistral.git "$MISTRAL_DIR"
    cmake -B "$MISTRAL_DIR/build" -S "$MISTRAL_DIR" -DCMAKE_BUILD_TYPE=Release -DCOMPRESSION_LEVEL=6 >/dev/null
    cmake --build "$MISTRAL_DIR/build" -j"$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)"
    echo "ok: $(bin)"
    ;;
  decomp)
    "$(bin)" decomp "$MODEL" "${2:?usage: decomp <in.rbf> <out.bt>}" "${3:?usage: decomp <in.rbf> <out.bt>}"
    ;;
  comp)
    "$(bin)" comp "${2:?usage: comp <in.bt> <out.rbf>}" "${3:?usage: comp <in.bt> <out.rbf>}"
    ;;
  diff)
    "$(bin)" diff "$MODEL" "${2:?usage: diff <a.rbf> <b.rbf>}" "${3:?usage: diff <a.rbf> <b.rbf>}"
    ;;
  routes)
    "$(bin)" routesp "$MODEL" "${2:?usage: routes <in.rbf>}"
    ;;
  *)
    sed -n '3,24p' "$0" | sed 's/^# \{0,1\}//'
    exit 1
    ;;
esac
