#!/bin/sh
# Rendert die README-Bilder headless aus assets/midi/test.mid (keine Bildschirmaufnahme, keine
# echten Eingaben), auf Englisch (`MYPIANO_LANG=en`):
# - docs/media/demo.gif: Runes Bildfolge (`--snap … --frames N --fps F --out DIR`, Scene
#   `playing`) und gifski. Voraussetzung: `brew install gifski`.
# - docs/media/screenshot.png: Scene `keyboard` (Warte-Modus, Keyboard verbunden), 1280×800 @1.25x.
#
#   scripts/demo-gif.sh            GIF 10 s ab 0:00, 15 fps, 1200×750; dazu der Screenshot
set -eu
cd "$(dirname "$0")/.."
command -v gifski >/dev/null || { echo "gifski fehlt (brew install gifski)" >&2; exit 1; }
SECONDS_LEN=10 FPS=15
out=target/demo-gif
rm -rf "$out" && mkdir -p "$out"
cargo build -q --bin mypiano
# Nie die echte library.json (CLAUDE.md): eigener Ordner.
export MYPIANO_LANG=en
MYPIANO_LIBRARY_DIR="$PWD/$out/lib" RUNE_PERF_WARN=0 target/debug/mypiano \
  --snap docs/media/screenshot.png --scene keyboard --size 1280x800 --scale 1.25 >/dev/null
MYPIANO_LIBRARY_DIR="$PWD/$out/lib" RUNE_PERF_WARN=0 target/debug/mypiano \
  --snap "$out/first.png" --scene playing --size 1200x750 --scale 1 \
  --fps "$FPS" --start 0 --frames $((SECONDS_LEN * FPS)) --out "$out/frames" >/dev/null
gifski --quiet --fps "$FPS" --width 1200 --quality 100 -o docs/media/demo.gif "$out"/frames/frame_*.png
echo "docs/media/demo.gif: $(du -h docs/media/demo.gif | cut -f1)"
