#!/bin/sh
# Performance-Messung (Schritt 17), wiederholbar. Baut Release mit `rune/tooling` (Inspect-Socket),
# misst mit eigenem Bibliotheksordner (nie die echte library.json) und schreibt
# target/perf/LABEL/{results.json,table.md}. Ablauf, Budgets, Ergebnisse: docs/performance.md.
#
#   scripts/perf.sh LABEL [--runs N] [--start-runs N] [--opens N] [--play S] [--rest S]
#   scripts/perf.sh --table VORHER [NACHHER]       Tabelle (Vorher/Nachher) aus gespeicherten Läufen
#
# Andere Binary statt neu zu bauen (z. B. vor einem Rune-Bump gesichert):
#   MYPIANO_PERF_BIN=target/perf-bin/mypiano-4434ae9 MYPIANO_PERF_RUNE=4434ae9 scripts/perf.sh vorher
#
# Der Bildschirm muss entsperrt sein (sonst zeichnet das Fenster nicht); `caffeinate` hält das
# Display während der Messung wach. Während der Messung Maus und Tastatur nicht anfassen und kein
# anderes Fenster nach vorn holen: Verdeckt zeichnet macOS nicht, Fokuswechsel und Hover zeichnen
# Bilder in die Ruhephase. perf.py meldet beides (Fenster vorn, Bilder in der Ruhe, Abstände > 50 ms). Die Wiedergabe ist hörbar (Bohemian Rhapsody, 2 × PLAY s pro
# Lauf). Standard: 3 Läufe, ~13 min.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

if [ "${1:-}" = "--table" ]; then
  shift
  exec python3 scripts/perf.py table "$@"
fi

label=${1:?Label angeben, z. B. vorher-4434ae9}
shift
if [ -z "${MYPIANO_PERF_BIN:-}" ]; then
  cargo build --release --features rune/tooling --quiet
fi
exec caffeinate -dims python3 scripts/perf.py run "$label" "$@"
