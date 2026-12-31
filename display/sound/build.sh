#!/bin/sh
# Builds the sound device: H92Projector.driver in the folder $1, or in display/.build. More arguments go to the compiler.
# Nothing is installed. The signature is ad hoc: it names nobody.
set -e
here=$(cd "$(dirname "$0")" && pwd)
to=${1:-$here/../.build}
[ $# -gt 0 ] && shift
bundle=$to/H92Projector.driver
rm -rf "$bundle"
mkdir -p "$bundle/Contents/MacOS"
cp "$here/Info.plist" "$bundle/Contents/"
clang -bundle -O2 -Wall -Werror -fvisibility=hidden -mmacosx-version-min=14.0 \
    -I "$here/../Sources/SoundDevice/include" "$@" \
    -framework CoreAudio -framework CoreFoundation \
    -o "$bundle/Contents/MacOS/H92Projector" "$here/../Sources/SoundDevice/device.c"
codesign --force --sign - "$bundle"
echo "$bundle"
