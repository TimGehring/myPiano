#!/bin/zsh
# shot.sh LABEL RUNS [App-Argumente…]
# Startet die App RUNS-mal, nimmt nach 3 s nur das App-Fenster auf (ohne Inspect-`snap`, der selbst
# einen Frame erzwingen würde) und gibt pro Start Größe, Farbanzahl und Anteil der häufigsten Farbe
# aus. Leer = ~99 % eine Farbe. Umgebungsvariablen (MYPIANO_*, RUNE_*) werden durchgereicht.
# Programm: $APP (Standard ./target/release/mypiano). Bilder: target/shot-LABEL-N.png,
# stderr: target/shot-LABEL-N.err.
cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
label=$1; runs=$2; shift 2
for i in $(seq 1 $runs); do
  img=target/shot-$label-$i.png; rm -f $img
  ( sleep 5 ) | RUNE_INSPECT_SOCKET=stdin ${APP:-./target/release/mypiano} "$@" > /dev/null 2> target/shot-$label-$i.err &
  P=$!
  sleep 3
  ID=$(target/tools/winid $P 2>/dev/null)
  screencapture -x -o -l$ID $img
  kill $P 2>/dev/null; wait $P 2>/dev/null
  echo "$label#$i win=$ID $(target/tools/colors $img)"
done
