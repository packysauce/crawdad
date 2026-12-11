#!/usr/bin/env bash
# Assemble the SD card layout and zip it, per Analogue's packaging rules:
#   Cores/<Author>.<Shortname>/{core.json,video.json,...,bitstream.rbf_r,icon.bin}
#   Platforms/<platform_id>.json
#   Platforms/_images/<platform_id>.bin
# Zip name: <Author>.<Shortname>_<Version>_<ReleaseDate>.zip
set -euo pipefail
cd "$(dirname "$0")/.."
CORE=board/pocket

SOC="cargo run --quiet --manifest-path riscv/soc/Cargo.toml --"
# The carrier's files are rendered from the machine, not checked in: `core.json`'s version and
# `video.json`'s scaler mode are facts the table already states.
$SOC board >/dev/null
# The APF folder name is `<author>.<shortname>` and the Pocket compares it with `core.json`, so
# deriving it from `core.json` is what makes the two unable to disagree. A hand-typed `NAME` beside a
# rendered `shortname` is how a core ships with a space in one and not the other, and the Pocket
# reports "error in core setup" while showing the template's platform name.
AUTHOR="$($SOC field "$CORE/core.json" author)"
SHORTNAME="$($SOC field "$CORE/core.json" shortname)"
NAME="$AUTHOR.$SHORTNAME"
VERSION="$($SOC field "$CORE/core.json" version)"
DATE="$($SOC field "$CORE/core.json" date_release)"
ZIP="${NAME}_${VERSION}_${DATE}.zip"

rm -rf pkg && mkdir -p "pkg/Cores/$NAME" "pkg/Cores/$NAME/assets" pkg/Platforms/_images

# core
cp "$CORE"/core.json "$CORE"/data.json "$CORE"/audio.json "$CORE"/input.json \
   "$CORE"/interact.json "$CORE"/video.json "$CORE"/variants.json "$CORE"/info.txt \
   "pkg/Cores/$NAME/"
cp "$CORE"/dist/icon.bin "pkg/Cores/$NAME/"
cp "$CORE"/output/bitstream.rbf_r "pkg/Cores/$NAME/"

# platform
cp "$CORE"/dist/platforms/ex_platform.json pkg/Platforms/ex_platform.json
cp "$CORE"/dist/platforms/_images/ex_platform.bin pkg/Platforms/_images/ex_platform.bin

rm -f "$ZIP"
(cd pkg && zip -qr "../$ZIP" Cores Platforms)
echo "ok: $ZIP"
