#!/usr/bin/env bash
# myPiano aufs echte iPad bringen (Schritt 20 Teil 3, docs/ipad-port.md).
#
#   scripts/ios-device.sh             # Profil holen/erneuern, Release bauen, installieren, starten
#   scripts/ios-device.sh --no-launch # nur installieren
#   scripts/ios-device.sh --renew     # neues Profil erzwingen, auch wenn das alte noch lange gilt
#   scripts/ios-device.sh --dry-run   # Trockenlauf: Werte, Profil (und ob es erneuert würde),
#                                     # Identität und Befehle zeigen; nichts verschieben,
#                                     # signieren, bauen, installieren
#
# Signierung: z. B. kostenloses Personal Team, Profil gilt dann 7 Tage. Xcodes automatische
# Signierung legt Profil und Geräteregistrierung über das Wegwerf-Projekt ios/signing-stub an
# (dessen Programm wird nie installiert); das echte Bundle baut Runes scripts/ios-app und
# signiert es mit diesem Profil.
# Erneuern: xcodebuild holt von sich aus erst ein neues Profil, wenn keins mehr gilt (am
# 23.12.2026 blieb das vom 20.12. liegen). Gilt das passende Profil weniger als
# MYPIANO_RENEW_HOURS (Standard 24) oder mit --renew, verschiebt das Skript die passenden
# Profile vorher nach target/ios/device/old-profiles/, damit Xcode ein neues anlegt. Liefert
# Xcode keins, das länger gilt, oder scheitert der Lauf, kommen die alten zurück.
#
# Werte (Umgebung vor lokaler Datei vor Erkennung):
#   MYPIANO_BUNDLE_ID  eigene Bundle-ID, Pflicht (App-IDs sind teamübergreifend eindeutig),
#                      z. B. com.example.mypiano.dev
#   MYPIANO_TEAM       Team-ID (10 Zeichen); fehlt sie, die des einzigen gültigen
#                      „Apple Development“-Zertifikats im Schlüsselbund (Feld OU)
#   MYPIANO_DEVICE     UDID des Geräts; fehlt sie, das einzige verbundene gekoppelte Gerät,
#                      sonst das einzige gekoppelte überhaupt (xcrun devicectl list devices)
# Lokale Werte: scripts/ios-device.local.sh (nicht versioniert), Vorlage
# scripts/ios-device.local.sh.example.
#
# Voraussetzungen: Xcode mit angemeldeter Apple-ID, iPad per USB, vertraut, Entwicklermodus,
# `rustup target add aarch64-apple-ios`. Beim ersten Mal am iPad: Einstellungen › Allgemein ›
# VPN & Geräteverwaltung › Entwickler-App vertrauen.
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT="$PWD"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"

LAUNCH=1
DRY_RUN=0
FORCE_RENEW=0
for a in "$@"; do
  case "$a" in
    --no-launch) LAUNCH=0 ;;
    --renew) FORCE_RENEW=1 ;;
    --dry-run) DRY_RUN=1 ;;
    *) echo "unbekannt: $a" >&2; exit 2 ;;
  esac
done

OUT="$ROOT/target/ios/device"
mkdir -p "$OUT"

die() { echo "ios-device.sh: $*" >&2; exit 1; }
hint="Lokal eintragen: cp scripts/ios-device.local.sh.example scripts/ios-device.local.sh (siehe Kopf von scripts/ios-device.sh)"

# Umgebung hat Vorrang vor der lokalen Datei.
env_team="${MYPIANO_TEAM-}" env_bundle="${MYPIANO_BUNDLE_ID-}" env_device="${MYPIANO_DEVICE-}"
LOCAL="$ROOT/scripts/ios-device.local.sh"
if [ -f "$LOCAL" ]; then
  # shellcheck source=/dev/null
  . "$LOCAL"
fi
TEAM="${env_team:-${MYPIANO_TEAM-}}"
BUNDLE_ID="${env_bundle:-${MYPIANO_BUNDLE_ID-}}"
DEVICE="${env_device:-${MYPIANO_DEVICE-}}"

for v in "$TEAM" "$BUNDLE_ID" "$DEVICE"; do
  case "$v" in "<"*) die "Platzhalter $v nicht ersetzt (scripts/ios-device.local.sh): Wert eintragen oder Zeile löschen" ;; esac
done
[ -n "$BUNDLE_ID" ] || die "MYPIANO_BUNDLE_ID fehlt (eigene Bundle-ID, z. B. com.example.mypiano.dev). $hint"

# Team-IDs (OU) der Apple-Development-Zertifikate, zu denen ein gültiger Schlüssel da ist.
detect_teams() {
  local dir="$OUT/certs" sha
  rm -rf "$dir"
  mkdir -p "$dir"
  security find-certificate -a -Z -c 'Apple Development' -p 2>/dev/null |
    awk -v d="$dir" '/^SHA-1 hash:/ { f = d "/" $3 ".pem"; next }
      /BEGIN CERTIFICATE/ { p = 1 } p && f { print > f } /END CERTIFICATE/ { p = 0; if (f) close(f) }'
  for sha in $(security find-identity -v -p codesigning | awk '/"Apple Development/ { print $2 }'); do
    [ -f "$dir/$sha.pem" ] || continue
    openssl x509 -noout -subject -in "$dir/$sha.pem" | sed -n 's/.*OU *= *\([A-Z0-9]\{10\}\).*/\1/p'
  done | sort -u
}

if [ -z "$TEAM" ]; then
  teams="$(detect_teams)"
  case "$(printf '%s' "$teams" | grep -c .)" in
    1) TEAM="$teams"; echo "Team erkannt: $TEAM" ;;
    0) die "MYPIANO_TEAM fehlt und kein gültiges „Apple Development“-Zertifikat gefunden (Xcode › Settings › Apple Accounts). $hint" ;;
    *) die "MYPIANO_TEAM fehlt, mehrere Teams möglich: $(echo $teams). Eines wählen. $hint" ;;
  esac
fi

# Gekoppelte echte Geräte (keine Simulatoren); bevorzugt das gerade verbundene.
detect_device() {
  xcrun devicectl list devices --json-output "$OUT/devices.json" >/dev/null 2>&1 || return 0
  python3 -I -c '
import json, sys
devs = [d for d in json.load(open(sys.argv[1]))["result"]["devices"]
        if d.get("visibilityClass") != "simulators"
        and d.get("hardwareProperties", {}).get("platform") == "iOS"
        and d.get("connectionProperties", {}).get("pairingState") == "paired"]
conn = [d for d in devs if d["connectionProperties"].get("transportType") == "wired"
        or d["connectionProperties"].get("tunnelState") == "connected"]
pick = conn if len(conn) == 1 else devs if not conn and len(devs) == 1 else []
if pick:
    print(pick[0]["hardwareProperties"]["udid"])
for d in devs:
    print("  " + d["hardwareProperties"]["udid"], d.get("deviceProperties", {}).get("name", "").strip(), file=sys.stderr)
' "$OUT/devices.json" 2>"$OUT/devices.txt"
}

if [ -z "$DEVICE" ]; then
  DEVICE="$(detect_device)"
  if [ -z "$DEVICE" ]; then
    if [ -s "$OUT/devices.txt" ]; then
      die "MYPIANO_DEVICE fehlt, Gerät nicht eindeutig. Gekoppelt:
$(cat "$OUT/devices.txt")
$hint"
    fi
    die "MYPIANO_DEVICE fehlt und kein gekoppeltes Gerät gefunden (iPad per USB anschließen, entsperren, vertrauen). $hint"
  fi
  echo "Gerät erkannt: $DEVICE"
fi

echo "Team $TEAM, Bundle-ID $BUNDLE_ID, Gerät $DEVICE"

# Befehl ausführen (Ausgabe in LOG, „-“ = Terminal) oder im Trockenlauf nur zeigen.
step() {
  local log="$1"
  shift
  if [ "$DRY_RUN" = 1 ]; then
    printf '[trocken]'
    printf ' %q' "$@"
    echo
  elif [ "$log" = - ]; then
    "$@"
  else
    "$@" >"$log" 2>&1 || { tail -20 "$log" >&2; exit 1; }
  fi
}

# 1. Profil über Xcodes automatische Signierung (legt nur an, was fehlt).
PROFILE_DIR="$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"
RENEW_HOURS="${MYPIANO_RENEW_HOURS:-24}"
until_text() { date -r "$1" '+%d.%m.%Y %H:%M'; }

# Passende Profile (Team.Bundle-ID, mit dem Gerät) nach MATCHES, das am längsten gültige nach
# PROFILE und sein Ablauf (Unix-Zeit) nach BEST.
find_profiles() {
  MATCHES=()
  PROFILE=""
  BEST=0
  local p exp
  for p in "$PROFILE_DIR"/*.mobileprovision; do
    [ -e "$p" ] || continue
    security cms -D -i "$p" >"$OUT/profile.plist" 2>/dev/null || continue
    [ "$(/usr/libexec/PlistBuddy -c 'Print :Entitlements:application-identifier' "$OUT/profile.plist")" = "$TEAM.$BUNDLE_ID" ] || continue
    /usr/libexec/PlistBuddy -c 'Print :ProvisionedDevices' "$OUT/profile.plist" | grep -q "$DEVICE" || continue
    exp="$(date -j -f '%a %b %d %T %Z %Y' "$(/usr/libexec/PlistBuddy -c 'Print :ExpirationDate' "$OUT/profile.plist")" +%s)"
    MATCHES+=("$p")
    if [ "$exp" -gt "$BEST" ]; then BEST="$exp"; PROFILE="$p"; fi
  done
}

BACKUP=""
restore_profiles() {
  [ -n "$BACKUP" ] || return 0
  local p
  for p in "$BACKUP"/*.mobileprovision; do
    [ -e "$p" ] && mv -f "$p" "$PROFILE_DIR/"
  done
  echo "alte Profile zurückgelegt" >&2
  BACKUP=""
}

find_profiles
OLD_PROFILE="$PROFILE" OLD_BEST="$BEST"
RENEW="$FORCE_RENEW"
if [ -n "$PROFILE" ]; then
  left=$(( (BEST - $(date +%s)) / 3600 ))
  echo "Vorhandenes Profil: $(basename "$PROFILE"), gültig bis $(until_text "$BEST") (noch ${left} h)"
  [ "$left" -lt "$RENEW_HOURS" ] && RENEW=1
  if [ "$RENEW" = 1 ]; then
    [ "$FORCE_RENEW" = 1 ] && why="--renew" || why="weniger als $RENEW_HOURS h"
    echo "Profil wird erneuert ($why): ${#MATCHES[@]} passende(s) Profil(e) beiseite, Xcode legt ein neues an"
    BACKUP="$OUT/old-profiles/$(date +%Y%m%d-%H%M%S)"
    if [ "$DRY_RUN" = 1 ]; then
      for p in "${MATCHES[@]}"; do step - mv "$p" "$BACKUP/"; done
      BACKUP=""
    else
      mkdir -p "$BACKUP"
      trap restore_profiles EXIT
      for p in "${MATCHES[@]}"; do mv "$p" "$BACKUP/"; done
    fi
  fi
fi

step "$OUT/stub-build.log" xcodebuild -project "$ROOT/ios/signing-stub/Stub.xcodeproj" -scheme Stub \
  -configuration Release -destination "id=$DEVICE" -allowProvisioningUpdates \
  -allowProvisioningDeviceRegistration STUB_TEAM="$TEAM" PRODUCT_BUNDLE_IDENTIFIER="$BUNDLE_ID" \
  SYMROOT="$ROOT/target/ios/stub-build" build

if [ "$DRY_RUN" = 1 ]; then
  if [ -z "$PROFILE" ]; then
    echo "Trockenlauf: noch kein Profil für $TEAM.$BUNDLE_ID mit Gerät $DEVICE (ein echter Lauf legt es an)"
    exit 0
  fi
  [ "$RENEW" = 1 ] && echo "Trockenlauf: hier läge ein neues Profil (7 Tage); die Befehle unten zeigen noch das bisherige"
else
  find_profiles
  if [ -n "$BACKUP" ]; then
    if [ -n "$PROFILE" ] && [ "$BEST" -gt "$OLD_BEST" ]; then
      trap - EXIT
      echo "neues Profil: $(basename "$PROFILE") statt $(basename "$OLD_PROFILE") (alte in $BACKUP)"
    else
      restore_profiles
      trap - EXIT
      find_profiles
      echo "WARNUNG: Xcode hat kein länger gültiges Profil geliefert; weiter mit dem bisherigen (gilt bis $(until_text "$OLD_BEST")). Nach Ablauf erneut ausführen." >&2
    fi
  fi
  [ -n "$PROFILE" ] || die "kein Profil für $TEAM.$BUNDLE_ID mit Gerät $DEVICE"
fi
echo "Profil: $(basename "$PROFILE"), gültig bis $(until_text "$BEST")"

# Entitlements aus dem Profil (ohne Schlüsselbund-Gruppen, braucht myPiano nicht).
security cms -D -i "$PROFILE" >"$OUT/profile.plist"
/usr/libexec/PlistBuddy -x -c 'Print :Entitlements' "$OUT/profile.plist" >"$OUT/entitlements.plist"
/usr/libexec/PlistBuddy -c 'Delete :keychain-access-groups' "$OUT/entitlements.plist" 2>/dev/null || true

# Signier-Identität: das Zertifikat, für das das Profil ausgestellt ist.
CERT_SHA="$(python3 -I -c '
import plistlib, hashlib, sys
p = plistlib.load(open(sys.argv[1], "rb"))
print("\n".join(hashlib.sha1(c).hexdigest().upper() for c in p["DeveloperCertificates"]))' "$OUT/profile.plist")"
IDENTITY=""
for sha in $CERT_SHA; do
  if security find-identity -v -p codesigning | grep -q "$sha"; then IDENTITY="$sha"; break; fi
done
[ -n "$IDENTITY" ] || die "kein Schlüssel zu den Zertifikaten im Profil"
echo "Identität: $IDENTITY"

# 2. Bauen: Runes ios-app übernimmt eine eigene Info.plist unverändert, daher Kopie mit Bundle-ID.
cp "$ROOT/ios/Info.plist" "$OUT/Info.plist"
plutil -replace CFBundleIdentifier -string "$BUNDLE_ID" "$OUT/Info.plist"
REV="$(grep -m1 -o 'rev = "[0-9a-f]*"' Cargo.toml | cut -d'"' -f2)"
RUNE="$(ls -d "$HOME"/.cargo/git/checkouts/rune-*/"${REV:0:7}" | head -1)"
[ -x "$RUNE/scripts/ios-app" ] || die "Rune-Checkout für $REV fehlt (cargo build einmal laufen lassen)"
step - env CARGO_TARGET_DIR="$ROOT/target/ios-build" "$RUNE/scripts/ios-app" \
  --manifest-path "$ROOT/Cargo.toml" -p my-piano --bin mypiano \
  --name myPiano --bundle-id "$BUNDLE_ID" --target device --release \
  --info-plist "$OUT/Info.plist" \
  --sign "$IDENTITY" --provisioning-profile "$PROFILE" --entitlements "$OUT/entitlements.plist" \
  --out "$OUT"

# 3. Installieren (Daten in Documents bleiben erhalten) und starten.
step "$OUT/install.log" xcrun devicectl device install app --device "$DEVICE" "$OUT/myPiano.app"
[ "$DRY_RUN" = 1 ] || echo "installiert: $BUNDLE_ID"
if [ "$LAUNCH" = 1 ]; then
  step - xcrun devicectl device process launch --device "$DEVICE" --terminate-existing "$BUNDLE_ID"
fi
