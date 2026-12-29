#!/bin/bash
# Usage: add.sh <photo> <short-description>. Writes photos/<short-description>.jpg. See SKILL.md.
set -euo pipefail
[ $# = 2 ] || { sed -n 2p "$0" >&2; exit 2; }
out="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)/photos/$2.jpg"
[ ! -e "$out" ] || { echo "$out exists already" >&2; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
size=$(sips -g pixelWidth -g pixelHeight "$1" | awk '/pixel/ && $2 > m { m = $2 } END { print m }')
sips -Z "$((size < 2400 ? size : 2400))" -s format jpeg -s formatOptions 85 "$1" \
  --out "$tmp/photo.jpg" >/dev/null
exiftool -q -overwrite_original '-gps:all=' '-xmp-exif:gps*=' "$tmp/photo.jpg"
left=$(exiftool -s3 -GPSPosition -GPSLatitude -GPSLongitude "$tmp/photo.jpg")
[ -z "$left" ] || { echo "the GPS position is still there, not added" >&2; exit 1; }
mv -n "$tmp/photo.jpg" "$out"
exiftool -DateTimeOriginal -ImageSize "$out"
echo "$out"
