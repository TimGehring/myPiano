#!/bin/sh
# Headless-Snapshots aller Scenes, für Refactorings: vorher und nachher rendern, bitgenau vergleichen.
# Jede Scene zweimal: deutsch (NAME.png) und englisch (NAME-en.png, `MYPIANO_LANG=en`).
#
#   scripts/snapshots.sh target/r-before          rendert alle Scenes nach target/r-before/
#   scripts/snapshots.sh --compare A B            vergleicht zwei Ordner (cmp), Exit 1 bei Abweichung
#
# Headless gibt es nie Audio und nie die echte Bibliothek (siehe CLAUDE.md).
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)

if [ "${1:-}" = "--compare" ]; then
  a=$2 b=$3 bad=0 n=0
  for f in "$a"/*.png; do
    name=$(basename "$f")
    n=$((n + 1))
    if [ ! -f "$b/$name" ]; then
      echo "fehlt in $b: $name"; bad=1
    elif ! cmp -s "$f" "$b/$name"; then
      echo "anders: $name"; bad=1
    fi
  done
  [ "$bad" = 0 ] && echo "ok: $n Snapshots bitgleich"
  exit "$bad"
fi

out=${1:?Zielordner angeben, z. B. target/r-before}
mkdir -p "$out"
(cd "$root" && cargo build --quiet)
bin="$root/target/debug/mypiano"
boh="$root/assets/midi/Queen - Bohemian Rhapsody.mid"
solo="$root/assets/midi/bohemian rhapsody piano solo.mid"
dyn="$root/assets/midi/test-dynamics.mid"

# name | Argumente
while IFS='|' read -r name args; do
  [ -z "$name" ] && continue
  # shellcheck disable=SC2086
  eval "set -- $args"
  for lang in de en; do
    file=$name.png
    [ "$lang" = en ] && file=$name-en.png
    MYPIANO_LANG=$lang RUNE_PERF_WARN=0 "$bin" --snap "$out/$file" "$@" >/dev/null 2>&1 ||
      { echo "fehlgeschlagen: $name ($lang)"; exit 1; }
  done
done <<EOF
start|--scene start
start-narrow|--scene start --size 720x560
later|--scene later
chords|--scene chords
no-audio|--scene no-audio
playing|--scene playing --at 2
slow|--scene slow --at 2
loop|--scene loop
keyboard|--scene keyboard
keyboard-narrow|--scene keyboard --size 720x560
sync|--scene sync
format0|--scene later --song "$root/assets/midi/test-format0.mid"
review|--scene review --song "$boh"
review-narrow|--scene review --song "$boh" --size 960x640
welcome|--scene welcome
shortcuts|--scene shortcuts
hint|--scene hint
chip-presskey|--scene chip-presskey
chip-loading|--scene chip-loading
chip-lost|--scene chip-lost
count-in|--scene count-in
aids|--scene aids
aids-noloop|--scene aids-noloop
hands|--scene hands --song "$solo"
info|--scene info --song "$solo"
marks|--scene marks --song "$solo"
no-marks|--scene no-marks --song "$solo"
volume-hover|--scene volume-hover --song "$solo" --size 960x640
playing-boh|--scene playing --at 30 --song "$boh" --size 1440x900
dynamics|--scene dynamics --song "$dyn"
dynamics-off|--scene dynamics-off --song "$dyn"
dynamics-late|--scene dynamics-late --song "$dyn"
ipad|--scene ipad --size 1194x834
ipad-portrait|--scene ipad --size 834x1194
ipad-panel|--scene ipad-panel --size 1194x834
ipad-tempo|--scene ipad-tempo --size 1194x834
ipad-split|--scene ipad --size 590x834
ipad-slim|--scene ipad-panel --size 375x834
ipad-start|--scene ipad-start --size 1194x834
ipad-welcome|--scene ipad-welcome --size 834x1194
EOF
echo "ok: $(ls "$out"/*.png | wc -l | tr -d ' ') Snapshots in $out"
