#!/bin/sh
# Builds the sound device with another port, and tests the bundle without installing it. In the folder $1, or display/.build
set -e
here=$(cd "$(dirname "$0")" && pwd)
to=${1:-$here/../.build}/sound-test
"$here/build.sh" "$to" -DH92_SOUND_PORT=18579 2>/dev/null
clang -O2 -Wall -Werror -DH92_SOUND_PORT=18579 -I "$here/../Sources/SoundDevice/include" \
    -framework CoreAudio -framework CoreFoundation -o "$to/test" "$here/test.c"
"$to/test" "$to/H92Projector.driver"
