#!/usr/bin/env bash
# Download the instruction definitions this machine implements, from the RISC-V unified database.
#
# The database is the source the toolchains and the formal models read, and it is where an
# instruction's `long_name`, `description` and `assembly` spelling live — the human half that
# `riscv-opcodes` never had. It is not vendored: `riscv/isa/build.rs` reads what this writes, and
# `soc` will not build until it exists, which is the one line of setup this repository needs.
#
# Pinned to a commit, so two machines building today's tree see the same instruction set.
set -euo pipefail

COMMIT=1006b18db0ae9b8aeae59651fc801cd47dbbb71c
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$HERE/udb"
EXTENSIONS="I M Zicsr Zalrsc Zaamo"

if [ -f "$OUT/COMMIT" ] && [ "$(cat "$OUT/COMMIT")" = "$COMMIT" ]; then
    echo "ok: riscv/isa/spec/udb at ${COMMIT:0:12}"
    exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "fetching riscv-unified-db at ${COMMIT:0:12}…"
curl -fsSL -o "$TMP/udb.tgz" \
    "https://codeload.github.com/riscv/riscv-unified-db/tar.gz/$COMMIT"

rm -rf "$OUT"
mkdir -p "$OUT"
for extension in $EXTENSIONS; do
    tar xzf "$TMP/udb.tgz" -C "$OUT" --strip-components=5 \
        "riscv-unified-db-$COMMIT/spec/std/isa/inst/$extension"
done
curl -fsSL -o "$OUT/LICENSE" \
    "https://raw.githubusercontent.com/riscv/riscv-unified-db/$COMMIT/LICENSE-BSD-3-Clause-Clear.txt"
echo "$COMMIT" > "$OUT/COMMIT"

echo "ok: riscv/isa/spec/udb — $(find "$OUT" -name '*.yaml' | wc -l | tr -d ' ') instructions at ${COMMIT:0:12}"
