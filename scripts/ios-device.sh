#!/usr/bin/env bash
# myPiano aufs echte iPad bringen (Schritt 20 Teil 3, docs/ipad-port.md).
#
#   scripts/ios-device.sh             # Profil holen/erneuern, Release bauen, installieren, starten
#   scripts/ios-device.sh --no-launch # nur installieren
#
# Signierung: Personal Team (kostenloses Konto), Profil gilt 7 Tage – danach einfach erneut
# ausführen. Xcodes automatische Signierung legt Profil und Geräteregistrierung über das
# Wegwerf-Projekt ios/signing-stub an (dessen Programm wird nie installiert); das echte
# Bundle baut Runes scripts/ios-app und signiert es mit diesem Profil.
# Bundle-ID bewusst de.timgehring.mypiano.dev: de.timgehring.mypiano bleibt für ein
# bezahltes Team frei (App-IDs sind teamübergreifend eindeutig).
#
# Andere Team-/Geräte-Werte über die Umgebung: MYPIANO_TEAM, MYPIANO_BUNDLE_ID, MYPIANO_DEVICE.
# Voraussetzungen: Xcode mit angemeldeter Apple-ID, iPad per USB, vertraut, Entwicklermodus,
# `rustup target add aarch64-apple-ios`. Beim ersten Mal am iPad: Einstellungen › Allgemein ›
# VPN & Geräteverwaltung › Entwickler-App vertrauen.
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT="$PWD"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"

TEAM="${MYPIANO_TEAM:-<PERSONAL_TEAM_ID>}"
BUNDLE_ID="${MYPIANO_BUNDLE_ID:-de.timgehring.mypiano.dev}"
DEVICE="${MYPIANO_DEVICE:-<DEVICE_UDID>}"
LAUNCH=1
for a in "$@"; do
  case "$a" in
    --no-launch) LAUNCH=0 ;;
    *) echo "unbekannt: $a" >&2; exit 2 ;;
  esac
done

OUT="$ROOT/target/ios/device"
mkdir -p "$OUT"

# 1. Profil über Xcodes automatische Signierung (legt nur an, was fehlt).
xcodebuild -project "$ROOT/ios/signing-stub/Stub.xcodeproj" -scheme Stub -configuration Release \
  -destination "id=$DEVICE" -allowProvisioningUpdates -allowProvisioningDeviceRegistration \
  STUB_TEAM="$TEAM" PRODUCT_BUNDLE_IDENTIFIER="$BUNDLE_ID" SYMROOT="$ROOT/target/ios/stub-build" \
  build >"$OUT/stub-build.log" 2>&1 || { tail -20 "$OUT/stub-build.log" >&2; exit 1; }

# Neuestes passendes Profil wählen.
PROFILE="" ; BEST=0
for p in "$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"/*.mobileprovision; do
  [ -e "$p" ] || continue
  security cms -D -i "$p" >"$OUT/profile.plist" 2>/dev/null || continue
  [ "$(/usr/libexec/PlistBuddy -c 'Print :Entitlements:application-identifier' "$OUT/profile.plist")" = "$TEAM.$BUNDLE_ID" ] || continue
  /usr/libexec/PlistBuddy -c 'Print :ProvisionedDevices' "$OUT/profile.plist" | grep -q "$DEVICE" || continue
  EXP="$(date -j -f '%a %b %d %T %Z %Y' "$(/usr/libexec/PlistBuddy -c 'Print :ExpirationDate' "$OUT/profile.plist")" +%s)"
  if [ "$EXP" -gt "$BEST" ]; then BEST="$EXP"; PROFILE="$p"; fi
done
[ -n "$PROFILE" ] || { echo "kein Profil für $TEAM.$BUNDLE_ID mit Gerät $DEVICE" >&2; exit 1; }
echo "Profil: $(basename "$PROFILE"), gültig bis $(date -r "$BEST" '+%d.%m.%Y %H:%M')"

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
[ -n "$IDENTITY" ] || { echo "kein Schlüssel zu den Zertifikaten im Profil" >&2; exit 1; }

# 2. Bauen: Runes ios-app übernimmt eine eigene Info.plist unverändert, daher Kopie mit Bundle-ID.
cp "$ROOT/ios/Info.plist" "$OUT/Info.plist"
plutil -replace CFBundleIdentifier -string "$BUNDLE_ID" "$OUT/Info.plist"
REV="$(grep -m1 -o 'rev = "[0-9a-f]*"' Cargo.toml | cut -d'"' -f2)"
RUNE="$(ls -d "$HOME"/.cargo/git/checkouts/rune-*/"${REV:0:7}" | head -1)"
[ -x "$RUNE/scripts/ios-app" ] || { echo "Rune-Checkout für $REV fehlt (cargo build einmal laufen lassen)" >&2; exit 1; }
CARGO_TARGET_DIR="$ROOT/target/ios-build" "$RUNE/scripts/ios-app" \
  --manifest-path "$ROOT/Cargo.toml" -p my-piano --bin mypiano \
  --name myPiano --bundle-id "$BUNDLE_ID" --target device --release \
  --info-plist "$OUT/Info.plist" \
  --sign "$IDENTITY" --provisioning-profile "$PROFILE" --entitlements "$OUT/entitlements.plist" \
  --out "$OUT"

# 3. Installieren (Daten in Documents bleiben erhalten) und starten.
xcrun devicectl device install app --device "$DEVICE" "$OUT/myPiano.app" >"$OUT/install.log" 2>&1 ||
  { tail -20 "$OUT/install.log" >&2; exit 1; }
echo "installiert: $BUNDLE_ID"
if [ "$LAUNCH" = 1 ]; then
  xcrun devicectl device process launch --device "$DEVICE" --terminate-existing "$BUNDLE_ID"
fi
