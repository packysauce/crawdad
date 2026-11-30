#!/usr/bin/env bash
# Assemble the SD card layout and zip it, per Analogue's packaging rules:
#   Cores/<Author>.<Shortname>/{core.json,video.json,...,bitstream.rbf_r,icon.bin}
#   Platforms/<platform_id>.json
#   Platforms/_images/<platform_id>.bin
# Zip name: <Author>.<Shortname>_<Version>_<ReleaseDate>.zip
set -euo pipefail
cd "$(dirname "$0")/.."
CORE=platform/pocket

NAME="Packy.SpadeTest"
VERSION="$(python3 -c "import json;print(json.load(open('$CORE/core.json'))['core']['metadata']['version'])")"
DATE="$(python3 -c "import json;print(json.load(open('$CORE/core.json'))['core']['metadata']['date_release'])")"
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
