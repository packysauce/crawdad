#!/usr/bin/env bash
# Download the instruction definitions this machine implements, from the RISC-V unified database.
#
# The database is the source the toolchains and the formal models read, and it is where an
# instruction's `long_name`, `description` and `assembly` spelling live — the human half that
# `riscv-opcodes` never had. It is not vendored: `riscv/isa/build.rs` reads what this writes, and
# `soc` will not build until it exists, which is the one line of setup this repository needs.
#
# The whole instruction directory is fetched, not just the extensions this core implements: the
# difference between the two sets is the roadmap, and a roadmap is cheaper to compute than to
# maintain. `build.rs` sorts every row into "implemented" or "missing", so an extension this
# machine lacks still has a name here.
#
# Pinned to a commit, so two machines building today's tree see the same instruction set.
set -euo pipefail

COMMIT=1006b18db0ae9b8aeae59651fc801cd47dbbb71c
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$HERE/udb"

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
# The instructions land in the root; the two code directories the manual's `mcause` table is
# *rendered from* keep their names, because `implemented_exception_codes` and
# `implemented_interrupt_codes` in `csr/mcause.yaml` are loops over exactly these files. This is the
# machine-readable form of the numbers, not a transcription of a table somebody formatted.
tar xzf "$TMP/udb.tgz" -C "$OUT" --strip-components=5 \
    "riscv-unified-db-$COMMIT/spec/std/isa/inst"
for codes in exception_code interrupt_code; do
    mkdir -p "$OUT/$codes"
    tar xzf "$TMP/udb.tgz" -C "$OUT/$codes" --strip-components=5 \
        "riscv-unified-db-$COMMIT/spec/std/isa/$codes"
done
curl -fsSL -o "$OUT/LICENSE" \
    "https://raw.githubusercontent.com/riscv/riscv-unified-db/$COMMIT/LICENSE-BSD-3-Clause-Clear.txt"
echo "$COMMIT" > "$OUT/COMMIT"

echo "ok: riscv/isa/spec/udb — $(find "$OUT" -name '*.yaml' | wc -l | tr -d ' ') instructions at ${COMMIT:0:12}"
