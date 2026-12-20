#!/bin/sh
# Baut myPiano als Release-App-Bundle (`rune bundle`, Konfiguration in Cargo.toml unter
# [package.metadata.rune.bundle]) und installiert es nach ~/Applications/myPiano.app.
#
#   scripts/install.sh          fragt, bevor etwas außerhalb des Repos geändert wird
#   scripts/install.sh -y       fragt nicht (vorhandene App ersetzen, Standard-App setzen)
#
# Schritte: bauen → laufende myPiano beenden (Frage) → vorhandene App ersetzen (Frage) →
# bei LaunchServices registrieren → optional Standard-App für .mid/.midi (Frage, für den
# Doppelklick im Finder; „Öffnen mit“ geht auch ohne).
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
# Einzige Quelle der Rune-rev: die `rune`-Abhängigkeit in Cargo.toml (beim Bump nichts hier ändern).
RUNE_REV=$(sed -n 's/^rune = {.*rev = "\([0-9a-f]\{40\}\)".*/\1/p' "$root/Cargo.toml")
if [ -z "$RUNE_REV" ]; then
  echo "Rune-rev nicht in $root/Cargo.toml gefunden (Zeile 'rune = { … rev = \"…\" … }')." >&2
  exit 1
fi
built="$root/target/bundle/myPiano.app"
dest_dir="$HOME/Applications"
dest="$dest_dir/myPiano.app"
lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

yes=0
[ "${1:-}" = "-y" ] && yes=1

# ask FRAGE → 0 bei „j“. Ohne Terminal (kein TTY) und ohne -y: nein.
ask() {
  [ "$yes" = 1 ] && return 0
  if [ ! -t 0 ]; then
    echo "$1 [j/N] → nein (kein Terminal, mit -y bestätigen)"
    return 1
  fi
  printf '%s [j/N] ' "$1"
  read -r answer
  case "$answer" in j|J|ja|Ja|y|Y) return 0 ;; *) return 1 ;; esac
}

# `rune --version` zeigt die ersten 12 Zeichen der rev.
if ! command -v rune >/dev/null 2>&1 || ! rune --version | grep -q "$(printf %.12s "$RUNE_REV")"; then
  echo "rune-cli fehlt oder hat eine andere rev. Installieren mit:" >&2
  echo "  cargo install --git https://github.com/anomalyco/rune --rev $RUNE_REV rune-cli --locked" >&2
  exit 1
fi

echo "==> rune bundle (Release)"
(cd "$root" && rune bundle)

# Nur die installierte App zählt, nicht `cargo run` oder die Kopie in target/bundle.
running() { pgrep -f "^$dest/Contents/MacOS/mypiano" ; }
if pids=$(running); then
  if ask "myPiano ($dest) läuft. Beenden?"; then
    kill $pids
    i=0
    while running >/dev/null && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
    if running >/dev/null; then
      echo "myPiano lässt sich nicht beenden, Abbruch." >&2
      exit 1
    fi
  else
    echo "Abbruch: myPiano läuft noch."
    exit 1
  fi
fi

if [ -e "$dest" ]; then
  if ! ask "$dest ersetzen?"; then
    echo "Abbruch, nichts installiert. Gebaut: $built"
    exit 1
  fi
  rm -rf "$dest"
fi
mkdir -p "$dest_dir"
ditto "$built" "$dest"
echo "==> installiert: $dest"

# Bei LaunchServices registrieren (Dateitypen, Icon) und die Kopie im Build-Ordner abmelden,
# damit „Öffnen mit“ nicht zwei myPiano anbietet.
"$lsregister" -f "$dest"
"$lsregister" -u "$built" 2>/dev/null || true

current=$(swift "$root/scripts/default-app.swift" 2>/dev/null || true)
echo "Standard-App für MIDI: ${current:-unbekannt}"
case "$current" in
  *"$dest"*) ;;
  *)
    if ask "myPiano als Standard-App für .mid/.midi setzen (Doppelklick im Finder)?"; then
      swift "$root/scripts/default-app.swift" "$dest"
    fi
    ;;
esac
echo "Fertig. Starten: open \"$dest\""
