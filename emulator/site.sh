#!/bin/bash
# Puts the page, the dumps that it loads and the hardware reference in a new folder, for a web server:
# emulator/site.sh FOLDER. Needs mdBook.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
mkdir "$1" "$1/dumps"
cp "$here"/web/* "$1/"
cp "$here"/../dumps/{bootrom,flash,flash-identity}.bin "$1/dumps/"
mdbook build "$here/../docs/site" --dest-dir "$(cd "$1" && pwd)/reference"
