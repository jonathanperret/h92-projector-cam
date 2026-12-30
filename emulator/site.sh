#!/bin/bash
# Puts the page and the dumps that it loads in a new folder, for a web server: emulator/site.sh FOLDER
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
mkdir "$1" "$1/dumps"
cp "$here"/web/* "$1/"
cp "$here"/../dumps/{bootrom,flash,flash-identity}.bin "$1/dumps/"
