#!/bin/zsh
# heal.sh LABEL RUNS METHODE [PARAMS-JSON]
# Wie shot.sh, aber mit zwei Aufnahmen: A nach 2,3 s, dann eine Inspect-Methode (z. B. snap,
# window.resize, tree), B nach 4,5 s. Zeigt, ob etwas ein leeres Fenster „heilt“, und gibt
# `frame` vorher/nachher sowie den Anfang der Antwort aus.
cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
label=$1; runs=$2; method=$3; params=${4:-"{}"}
for i in $(seq 1 $runs); do
  out=target/heal-$label-$i
  ( sleep 2.5; echo '{"jsonrpc":"2.0","id":1,"method":"windows","params":{}}'; sleep 0.5
    echo "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"$method\",\"params\":$params}"; sleep 1.5
    echo '{"jsonrpc":"2.0","id":3,"method":"windows","params":{}}'; sleep 1.5 ) \
    | RUNE_INSPECT_SOCKET=stdin ${APP:-./target/release/mypiano} > $out.out 2> $out.err &
  P=$!
  sleep 2.3; ID=$(target/tools/winid $P 2>/dev/null); screencapture -x -o -l$ID $out-a.png
  sleep 2.2; screencapture -x -o -l$ID $out-b.png
  kill $P 2>/dev/null; wait $P 2>/dev/null
  f1=$(grep '"id":1' $out.out | grep -o '"frame":[0-9]*' | head -1)
  f3=$(grep '"id":3' $out.out | grep -o '"frame":[0-9]*' | head -1)
  r2=$(grep '"id":2' $out.out | head -c 120)
  echo "$label#$i A=$(target/tools/colors $out-a.png | awk '{print $4}') B=$(target/tools/colors $out-b.png | awk '{print $4}') $f1 -> $f3 | $r2"
done
