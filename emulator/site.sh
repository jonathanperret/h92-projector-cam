#!/bin/bash
# Puts the page with its apps, the dumps that it loads and the hardware reference in a new folder, for a web server:
# emulator/site.sh FOLDER, after build-web.sh and build-apps.py. Needs mdBook.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
mkdir "$1" "$1/dumps"
cp -R "$here"/web/. "$1/"
test -f "$1/apps/list.json" -a -f "$1/h92.wasm"
cp "$here"/../dumps/{bootrom,flash,flash-identity}.bin "$1/dumps/"
mdbook build "$here/../docs/site" --dest-dir "$(cd "$1" && pwd)/reference"
python3 "$here/../tools/letters/phone/serve.py" build "$1/sound"
