# 0023 – Windows-Port: Plattform-Weichen, Menü-Knopf, portables Paket

**Datum:** 2026-12-20 · **Status:** angenommen (Schritt 19 Teil 1; Teil 2 am Windows-PC)

## Kontext
myPiano lief nur auf macOS. Der Kern ist plattformfrei ([[0015-ports-und-adapters]]), die App nicht: Speicherort aus `HOME`, Bedienleiste als macOS-Titelleiste mit Ampel, natives Menü als einziger Weg zu „Zuletzt geöffnet“ und Hilfe, Finder, Launch Services, `install.sh`. Teil 1 muss ohne Windows-Rechner gehen, und auf dem Mac darf sich nichts ändern. Audit und Checkliste: [[windows-port]].

## Entscheidung
- **Plattform-Weichen an zwei Stellen:** Texte und Schalter in `src/platform.rs` (`FILE_MANAGER`, `NATIVE_MENU`, `FILE_ARGS`, `OPEN_CAP`, `MIDI_API`, `SOUNDFONT_DIR_TEXT`, `INSTANCE_ID`), Geräte und Dateien mit eigenem `cfg` in ihrem Adapter (`library_file::app_data_dir`, `soundfont_dir::reveal`). Die Werte für macOS sind die von vorher.
- **Speicherort:** Windows `%APPDATA%\myPiano` (Roaming), macOS unverändert, `MYPIANO_LIBRARY_DIR` zuerst, bestimmt nur in `main`.
- **Natives Menü als Zustand, nicht als `cfg`:** `State::native_menu` (Startwert `platform::NATIVE_MENU`). Ohne natives Menü ein Menü-Knopf links in der Bedienleiste (wo auf dem Mac die Ampel sitzt) mit denselben Funktionen und Ids, und ⌘-Kürzel als Strg über `on_key`. So prüfen die Tests beide Wege auf jedem System.
- **Fensterknöpfe:** Platz aus `chrome_insets().trailing` als eigenes Kind am Ende der rechten Gruppe; die Leiste rechnet mit `toolbar_w` = Fenster − 2 × Knöpfe (die Wiedergabe-Gruppe bleibt genau in der Mitte). Kleinstes Fenster auf Windows 960 × 560.
- **Dateien als Startargumente:** Auf Windows gibt es kein `on_open_files`. Die CLI nimmt dort bloße `.mid`/`.midi` an, ein zweiter Start reicht sie per `rune::single_instance` an `App::on_open_args` des ersten.
- **Schrift:** Windows `Segoe UI, Inter`, macOS bleibt bei Runes Inter (nicht SF Pro, wie die Spezifikation behauptete).
- **Paket:** portabler Ordner (`rune bundle --format win-dir`, Icon `assets/icon/myPiano.ico`), installiert von `scripts/install.ps1` ins Benutzerprofil mit Startmenü-Verknüpfung und Zuordnung unter `HKCU`. Format und Icon per CLI, weil `[package.metadata.rune.bundle]` für alle Ziele gilt. Release unter Windows ohne Konsole (`windows_subsystem = "windows"`).
- **CI:** GitHub Actions auf `macos-latest` und `windows-latest` (MSVC): fmt, Build, Clippy `-D warnings`, Tests headless; dazu ein Windows-Job, der `install.ps1` baut, installiert, startet und deinstalliert. Tests mit privaten MIDI-Dateien überspringen dort (`MYPIANO_SKIP_PRIVATE_MIDI=1`), lokal nie.

## Alternativen
- **Alles per `#[cfg]`:** einfacher zu lesen, aber die Windows-UI wäre auf dem Mac ungetestet bis zur CI. Für Menü und Knöpfe deshalb Zustand und Insets, `cfg` nur für Pfade, Programme und Konstanten.
- **Runes In-Window-Menüleiste (`rune_kit::native_menu_bar`):** eine zweite Leiste kostet 30 pt Höhe und passt nicht zur einzeiligen Bedienleiste. Ein Knopf mit Popup reicht für fünf Einträge.
- **`win-setup` (Runes Installer, setzt Zuordnung selbst):** unsigniert ebenso SmartScreen, weniger Kontrolle; als zweite Option offen. **MSIX:** braucht `makeappx` auf Windows und eine Signatur auch zum lokalen Testen; später, wenn verteilt werden soll.
- **Inter auch auf Windows:** gleiches Bild wie auf dem Mac, kein Risiko bei Breiten. Verworfen zugunsten der Systemschrift, mit Inter als Rückfall; in Teil 2 prüfen.
- **`LOCALAPPDATA` statt `APPDATA`:** pro Rechner. Die Bibliothek ist klein und gehört zum Benutzer, also Roaming.

## Folgen
- Neue Texte mit Plattformbezug gehören in `platform.rs`, neue Plattform-Programme in einen Adapter mit `cfg`.
- Tests, die das macOS-Layout beschreiben, setzen `native_menu = true` selbst; Windows-Wege stehen in `src/app/tests/windows.rs`.
- Bei Rune-Bumps zusätzlich `cargo clippy --target x86_64-pc-windows-msvc` bzw. die CI abwarten.
- Teil 2 (Checkliste in [[windows-port]]) klärt Ton/Latenz, MIDI (WinMM exklusiv), Schrift, Paket und Messung.
