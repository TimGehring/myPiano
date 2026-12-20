#!/usr/bin/env bash
# myPiano im iPad-Simulator bauen und starten (Schritt 20 Teil 1, docs/ipad-port.md).
# Nur Simulator, ad-hoc wie Runes scripts/ios-app es für den Simulator macht; keine Signatur
# mit Apple-Konto, kein echtes Gerät.
#
#   scripts/ios-sim.sh            # bauen, Gerät anlegen/booten, installieren, mit test.mid starten
#   scripts/ios-sim.sh --release  # Release statt Debug (ohne Inspect-Socket)
#   scripts/ios-sim.sh --salamander  # zusätzlich Salamander als --soundfont (Speicher messen)
#   scripts/ios-sim.sh --show     # danach das Simulator-Fenster öffnen (DeviceHub, Xcode 27)
#
# Voraussetzungen: Xcode unter /Applications/Xcode.app (xcode-select darf auf die Command Line
# Tools zeigen, wir setzen DEVELOPER_DIR), `rustup target add aarch64-apple-ios-sim`.
# SoundFonts kommen aus target/pruef-library/soundfonts (nie aus der echten Bibliothek).
# Inspect-Socket (nur Debug): tcp 127.0.0.1:47123, gleiche Methoden wie am Mac (ohne window.resize).
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT="$PWD"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"

PROFILE=--debug
SALAMANDER=0
SHOW=0
for a in "$@"; do
  case "$a" in
    --release) PROFILE=--release ;;
    --salamander) SALAMANDER=1 ;;
    --show) SHOW=1 ;;
    *) echo "unbekannt: $a" >&2; exit 2 ;;
  esac
done

# Zielgerät: iPad Pro 11" (4. Generation, M2, 8 GB), wie das echte iPad.
DEVICE_NAME="myPiano iPad Pro 11 (4th gen)"
DEVICE_TYPE="com.apple.CoreSimulator.SimDeviceType.iPad-Pro-11-inch-4th-generation-8GB"
BUNDLE_ID="de.timgehring.mypiano"
REV="$(grep -m1 -o 'rev = "[0-9a-f]*"' Cargo.toml | cut -d'"' -f2)"
RUNE="$(ls -d "$HOME"/.cargo/git/checkouts/rune-*/"${REV:0:7}" | head -1)"
[ -x "$RUNE/scripts/ios-app" ] || { echo "Rune-Checkout für $REV fehlt (cargo build einmal laufen lassen)" >&2; exit 1; }

# Eigener Target-Ordner: der Mac-Build in target/ bleibt unberührt.
CARGO_TARGET_DIR="$ROOT/target/ios-build" "$RUNE/scripts/ios-app" \
  --manifest-path "$ROOT/Cargo.toml" -p my-piano --bin mypiano \
  --name myPiano --bundle-id "$BUNDLE_ID" --target sim $PROFILE \
  --info-plist "$ROOT/ios/Info.plist" \
  --out "$ROOT/target/ios/sim"

# Ein Gerät, dessen Laufzeit gerade fehlt („unavailable“), überspringen und neu anlegen.
UDID="$(xcrun simctl list devices | grep -F "$DEVICE_NAME (" | grep -v unavailable | head -1 |
  grep -oE '[0-9A-F-]{36}' || true)"
if [ -z "$UDID" ]; then
  RUNTIME="$(xcrun simctl list runtimes available | grep -oE 'com.apple.CoreSimulator.SimRuntime.iOS-[0-9-]+' | tail -1)"
  UDID="$(xcrun simctl create "$DEVICE_NAME" "$DEVICE_TYPE" "$RUNTIME")"
fi
xcrun simctl boot "$UDID" 2>/dev/null || true
xcrun simctl bootstatus "$UDID" -b >/dev/null
xcrun simctl install "$UDID" "$ROOT/target/ios/sim/myPiano.app"

DATA="$(xcrun simctl get_app_container "$UDID" "$BUNDLE_ID" data)"
# SoundFonts liegen auf iOS in Documents/SoundFonts (Dateien-App), Songs werden beim Öffnen
# nach Documents/Songs kopiert (Schritt 20 Teil 2).
FONTS="$DATA/Documents/SoundFonts"
mkdir -p "$FONTS" "$DATA/Documents"
cp -n target/pruef-library/soundfonts/GeneralUser-GS.sf2 "$FONTS/" 2>/dev/null || true
cp assets/midi/test.mid "$DATA/Documents/"
ARGS=()
if [ "$SALAMANDER" -eq 1 ]; then
  SAL="SalamanderGrandPiano-V3+20200602.sf2"
  cp -n "target/pruef-library/soundfonts/$SAL" "$FONTS/" 2>/dev/null || true
  ARGS+=(--soundfont "$FONTS/$SAL")
fi

LOG="$ROOT/target/ios/sim-err.log"
: >"$LOG"
SIMCTL_CHILD_RUNE_INSPECT_SOCKET=127.0.0.1:47123 xcrun simctl launch --terminate-running-process \
  --stderr="$LOG" "$UDID" "$BUNDLE_ID" "${ARGS[@]+"${ARGS[@]}"}" "$DATA/Documents/test.mid"
echo "Gerät $UDID, Daten: $DATA"
echo "Log: $LOG; Bild: xcrun simctl io $UDID screenshot target/ios/shot.png"
if [ "$SHOW" -eq 1 ]; then
  # Xcode 27 hat keine Simulator.app mehr, das Fenster zeigt DeviceHub.
  HUB="$(dirname "$(dirname "$DEVELOPER_DIR")")/Contents/Applications/DeviceHub.app"
  [ -d "$HUB" ] || HUB="$(dirname "$DEVELOPER_DIR")/Applications/DeviceHub.app"
  if [ -d "$HUB" ]; then open "$HUB"; else open -a Simulator; fi
fi
