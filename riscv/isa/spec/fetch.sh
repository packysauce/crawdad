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
# One extraction, then a move: the database files an instruction under `inst/<ext>/` and a code under
# `exception_code/`, and extracting each with its own `--strip-components` merges them — two different
# `M/` directories, one from the M extension and one from M-mode CSRs. So the whole `isa` directory
# comes out once and what is wanted is moved into place.
tar xzf "$TMP/udb.tgz" -C "$TMP" --strip-components=4 \
    "riscv-unified-db-$COMMIT/spec/std/isa"
mv "$TMP/inst"/* "$OUT"/
for beside in exception_code interrupt_code csr; do
    mv "$TMP/$beside" "$OUT/$beside"
done
curl -fsSL -o "$OUT/LICENSE" \
    "https://raw.githubusercontent.com/riscv/riscv-unified-db/$COMMIT/LICENSE-BSD-3-Clause-Clear.txt"
echo "$COMMIT" > "$OUT/COMMIT"

echo "ok: riscv/isa/spec/udb — $(find "$OUT" -mindepth 2 -maxdepth 2 -name '*.yaml' | wc -l | tr -d ' ') instructions, $(ls "$OUT/csr" | wc -l | tr -d ' ') CSRs, at ${COMMIT:0:12}"
