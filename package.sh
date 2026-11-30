#!/usr/bin/env bash
# Assemble the SD card layout and zip it, per Analogue's packaging rules:
#   Cores/<Author>.<Shortname>/{core.json,video.json,...,bitstream.rbf_r,icon.bin}
#   Platforms/<platform_id>.json
#   Platforms/_images/<platform_id>.bin
# Zip name: <Author>.<Shortname>_<Version>_<ReleaseDate>.zip
set -euo pipefail
cd "$(dirname "$0")"

NAME="Packy.SpadeTest"
VERSION="$(python3 -c 'import json;print(json.load(open("pocket/core.json"))["core"]["metadata"]["version"])')"
DATE="$(python3 -c 'import json;print(json.load(open("pocket/core.json"))["core"]["metadata"]["date_release"])')"
ZIP="${NAME}_${VERSION}_${DATE}.zip"

rm -rf pkg && mkdir -p "pkg/Cores/$NAME" "pkg/Cores/$NAME/assets" pkg/Platforms/_images

# core
cp pocket/core.json pocket/data.json pocket/audio.json pocket/input.json \
   pocket/interact.json pocket/video.json pocket/variants.json pocket/info.txt \
   "pkg/Cores/$NAME/"
cp pocket/dist/icon.bin "pkg/Cores/$NAME/"
cp pocket/output/bitstream.rbf_r "pkg/Cores/$NAME/"

# platform
cp pocket/dist/platforms/ex_platform.json pkg/Platforms/ex_platform.json
cp pocket/dist/platforms/_images/ex_platform.bin pkg/Platforms/_images/ex_platform.bin

rm -f "$ZIP"
(cd pkg && zip -qr "../$ZIP" Cores Platforms)
echo "ok: $ZIP"
