#!/bin/sh
# Erzeugt assets/icon/myPiano.icns (macOS) und assets/icon/myPiano.ico (Windows, Schritt 19)
# aus assets/icon/myPiano.svg (macOS-Bordmittel: swift/AppKit zum Rendern, iconutil zum
# Packen der .icns, python3 für die .ico). Beide liegen im Repo, damit `rune bundle` ohne
# diesen Schritt auskommt; nach Änderungen am SVG neu erzeugen.
#
#   scripts/make-icon.sh          beide
#   scripts/make-icon.sh --ico    nur die .ico
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
svg="$root/assets/icon/myPiano.svg"
out="$root/assets/icon/myPiano.icns"
ico="$root/assets/icon/myPiano.ico"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Windows: 16, 24, 32, 48, 64 und 256 px als PNG-Einträge.
for size in 16 24 32 48 64 256; do
  swift "$root/scripts/render-svg.swift" "$svg" "$tmp/ico_$size.png" "$size"
done
python3 "$root/scripts/pack-ico.py" "$ico" "$tmp"/ico_16.png "$tmp"/ico_24.png "$tmp"/ico_32.png \
  "$tmp"/ico_48.png "$tmp"/ico_64.png "$tmp"/ico_256.png
echo "$ico"
[ "${1:-}" = "--ico" ] && exit 0

set_dir="$tmp/myPiano.iconset"
mkdir "$set_dir"
for size in 16 32 128 256 512; do
  swift "$root/scripts/render-svg.swift" "$svg" "$set_dir/icon_${size}x${size}.png" "$size"
  swift "$root/scripts/render-svg.swift" "$svg" "$set_dir/icon_${size}x${size}@2x.png" "$((size * 2))"
done
iconutil -c icns -o "$out" "$set_dir"
echo "$out"
