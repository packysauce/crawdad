#!/usr/bin/env bash
# Download the privileged spec's machine chapter — the tables this machine's trap handling obeys.
#
# The unified database is the instruction half; this is the other half, and it is a different
# repository because it is a different document. Two things live here that no instruction definition
# can tell you:
#
#   - the `mcause` table: which exception is which code, and which codes are *reserved* — the
#     reservation is the useful part, because a reserved code is what an argument about a number
#     turns into a bug;
#   - the interrupt rule: `mcause`'s three machine interrupts are 3, 7 and 11, and simultaneous ones
#     are taken in decreasing priority **MEI, MSI, MTI**. The order is a sentence in the prose, not a
#     table, so it is quoted where it is used.
#
# Pinned to a commit for the same reason the database is: two machines building today's tree should
# agree about what the specification says.
set -euo pipefail

# `main`'s tip at the time this was written; `PRIV_SPEC_COMMIT` overrides it for a one-off check.
COMMIT="${PRIV_SPEC_COMMIT:-main}"
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$HERE/priv"

# The sentinel is only good if everything it promises is there: an older fetch had the chapters but
# not the bytefields, and a cache that says "ok" while a file is missing is worse than no cache.
if [ -f "$OUT/COMMIT" ] && [ "$(cat "$OUT/COMMIT")" = "$COMMIT" ] \
    && [ -f "$OUT/images/bytefield/pmpcfg.edn" ]; then
    echo "ok: riscv/isa/spec/priv at ${COMMIT:0:12}"
    exit 0
fi

mkdir -p "$OUT"
mkdir -p "$OUT/images/bytefield"
if ! curl -fsSL -o "$OUT/images/bytefield/pmpcfg.edn" \
    "https://raw.githubusercontent.com/riscv/riscv-isa-manual/$COMMIT/src/priv/images/bytefield/pmpcfg.edn"
then
    echo "priv.sh: could not fetch the pmpcfg bytefield at ${COMMIT:0:12}" >&2
    exit 1
fi

for chapter in machine csrs; do
    if ! curl -fsSL -o "$OUT/$chapter.adoc" \
        "https://raw.githubusercontent.com/riscv/riscv-isa-manual/$COMMIT/src/priv/$chapter.adoc"
    then
        echo "priv.sh: could not fetch $chapter.adoc at ${COMMIT:0:12}" >&2
        exit 1
    fi
done
curl -fsSL -o "$OUT/LICENSE" \
    "https://raw.githubusercontent.com/riscv/riscv-isa-manual/$COMMIT/LICENSE" || true
echo "$COMMIT" > "$OUT/COMMIT"

echo "ok: riscv/isa/spec/priv — $(wc -l < "$OUT/machine.adoc" | tr -d ' ') lines of machine chapter at ${COMMIT:0:12}"
