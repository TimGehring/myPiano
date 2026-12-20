# 0024 – iPad-Port: Runes eigenständige iOS-App, Weichen wie beim Windows-Port

**Datum:** 2026-12-20 · **Status:** angenommen für Teil 1 (Analyse, Simulator); Teil 2 Touch-UI, Teil 3 echtes iPad

## Kontext
myPiano soll auf einem iPad Pro 11" (M2, 8 GB, USB-C) laufen, mit MIDI-Keyboard über USB-C. Rune läuft auf iOS mit eigener UIKit-Hülle (`CAMetalLayer`, `CADisplayLink`, Touch, Dokumenten-Picker, Drag-and-drop) und bringt `scripts/ios-app` zum Bündeln mit. Der Kern ist plattformfrei ([[0015-ports-und-adapters]]), die Windows-Weichen ([[0023-windows-port]]) decken schon „kein natives Menü“ und „Dateien als Argument“ ab. Audit, Messungen und Plan: [[ipad-port]].

## Entscheidung
- **Eigenständige App über `rune::run`**, gebündelt mit Runes `scripts/ios-app` (aus dem Checkout der gepinnten rev, aufgerufen von `scripts/ios-sim.sh`), nicht als Xcode-Projekt mit eingebetteter `RuneView` (SwiftUI/`ios-lib`). Ein Binary, dieselbe `main`, kein Swift.
- **Weichen wie beim Windows-Port:** Pfade und Geräte mit `cfg` im Adapter, Texte/Schalter in `platform.rs`, UI-Wege als Zustand (testbar am Mac). Teil 1 brauchte nur eine: Datenordner auf iOS wie macOS `$HOME/Library/Application Support/myPiano` (im Container).
- **Kein Hintergrund-Audio:** Üben braucht den Bildschirm; beim Wechsel in den Hintergrund pausieren und speichern (Teil 2).
- **Audio-Session `Playback`** über die sicheren Wrapper in `rune-objc`, damit kein eigenes `unsafe` nötig ist (Teil 2).
- **Speicher:** große SoundFonts (> 256 MB) bei Speicherwarnung im Stand entladen, beim Wechsel nie zwei gleichzeitig halten; Grenze nach Dateigröße, weil die verfügbare Menge nur per FFI zu lesen wäre (Teil 2).
- **CI unverändert**, iOS nur lokal.

## Alternativen
- **Xcode-Projekt + `ios-lib` (XCFramework, `RuneHostView`):** volle Kontrolle über Info.plist, Signatur und Capabilities in Xcode, aber zweites Build-System, Swift-Code und ein `unsafe` FFI-Konstruktor (`#[unsafe(no_mangle)]`), der `#![forbid(unsafe_code)]` bricht. Erst, wenn `ios-app` für Teil 3 nicht reicht.
- **`UIRequiresFullScreen`** statt schmaler Layouts: spart Arbeit, nimmt aber Split View mit Noten daneben. Verworfen.
- **Hintergrund-Audio (`UIBackgroundModes = audio`):** Wiedergabe bei gesperrtem Bildschirm; für Falling Notes ohne Nutzen, kostet Akku und App-Review-Begründung.
- **Eigene FFI für `os_proc_available_memory`/AVAudioSession:** genauer bzw. direkter, braucht `unsafe`. Verworfen, solange es sichere Wege gibt.

## Folgen
- `scripts/ios-sim.sh` ist der Prüflauf im Simulator (Inspect-Socket auf `127.0.0.1:47123`).
- Bei Rune-Bumps zusätzlich `cargo clippy --target aarch64-apple-ios-sim` (siehe [[rune-notes]]).
- Teil 2 ändert iOS-Verhalten über `cfg`/Zustand; der Mac bleibt unverändert (Snapshots bitgleich).
