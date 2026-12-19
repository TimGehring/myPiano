#!/bin/sh
# Erzeugt assets/icon/myPiano.icns aus assets/icon/myPiano.svg (nur macOS-Bordmittel:
# swift/AppKit zum Rendern, iconutil zum Packen). Die .icns liegt im Repo, damit `rune bundle`
# ohne diesen Schritt auskommt; nach Änderungen am SVG neu erzeugen.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
svg="$root/assets/icon/myPiano.svg"
out="$root/assets/icon/myPiano.icns"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
set_dir="$tmp/myPiano.iconset"
mkdir "$set_dir"
for size in 16 32 128 256 512; do
  swift "$root/scripts/render-svg.swift" "$svg" "$set_dir/icon_${size}x${size}.png" "$size"
  swift "$root/scripts/render-svg.swift" "$svg" "$set_dir/icon_${size}x${size}@2x.png" "$((size * 2))"
done
iconutil -c icns -o "$out" "$set_dir"
echo "$out"
