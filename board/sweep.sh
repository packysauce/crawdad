#!/usr/bin/env bash
# Fit the design with several placement seeds and report the worst slack each one got.
#
# A seed changes where the fitter puts things and nothing else, so a sweep is the cheapest honest
# lever left when the logic is already as short as it is going to get: N fits, keep the best. It is
# not a substitute for shortening a path — 18% short will not be found in a seed — but it costs only
# time, and the answer is a number rather than an opinion.
set -euo pipefail
cd "$(dirname "$0")/.."
IMG="${QUARTUS_IMAGE:-didiermalenfant/quartus:22.1-apple-silicon}"
SEEDS="${SEEDS:-1 2 3 4 5}"

./board/build.sh >/dev/null

cd board/pocket/src/fpga
cp ap_core.qsf ap_core.qsf.sweep-backup
trap 'mv -f ap_core.qsf.sweep-backup ap_core.qsf' EXIT

for seed in $SEEDS; do
    # The host edits the project; the container cannot write the mount's root, so `sed -i` inside
    # it fails with a permission error on its own temporary file.
    grep -v '^set_global_assignment -name SEED ' ap_core.qsf > ap_core.qsf.next
    echo "set_global_assignment -name SEED $seed" >> ap_core.qsf.next
    mv ap_core.qsf.next ap_core.qsf

    if ! docker run --rm --platform linux/amd64 -e HOME=/tmp -v "$PWD:/work" -w /work "$IMG" \
            quartus_sh --flow compile ap_core >/dev/null 2>&1; then
        echo "seed $seed  did not fit"
        continue
    fi
    # `set -e` plus a grep that finds nothing is an exit; ask for the number and say when it is missing.
    slack=$(awk -F';' '/Worst-case Slack/ {gsub(/ /, "", $3); print $3; exit}' output_files/ap_core.sta.rpt)
    echo "seed $seed  slack ${slack:-?}"
    cp output_files/ap_core.sta.rpt "output_files/seed-$seed.sta.rpt"
done
