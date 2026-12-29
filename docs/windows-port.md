# Windows-Port

> Stand: 20.12.2026, Schritt 19 Teil 1 (alles, was ohne Windows-Rechner geht). Teil 2 am Windows-PC nach Neujahr, Checkliste unten. Entscheidung: [[0023-windows-port]]. Rune `98390fe`.

**Leitlinie:** Auf dem Mac ändert sich nichts. Geprüft mit `scripts/snapshots.sh` (29 Snapshots bitgleich vorher/nachher), allen Tests und Clippy. Alles Plattformabhängige der App steht in `src/platform.rs` (Texte, Schalter) oder mit eigenem `cfg` im jeweiligen Adapter. Der Kern (`crates/mypiano-core`) war schon plattformfrei und bleibt unberührt.

**Stand der Prüfung ohne Windows:**
- `cargo check`/`clippy -D warnings` für `x86_64-pc-windows-msvc` laufen auf dem Mac (`rustup target add x86_64-pc-windows-msvc`, eigener `--target-dir target/win-check`). Linken geht hier nicht, das macht die CI.
- GitHub Actions (`.github/workflows/ci.yml`): macOS und Windows (MSVC) bauen, testen headless, Clippy, `fmt --check`. Dazu ein Windows-Paket-Job, der `scripts/install.ps1` wirklich ausführt (rune-cli, Paket, Installation, Startprobe, Deinstallation). Wann was läuft: *CI-Läufe* unten.
- Die Windows-Wege der UI (Menü-Knopf, Fensterknöpfe, Strg+O, zweiter Start) haben Tests, die auf jedem System laufen (`src/app/tests/windows.rs`), weil sie über `State::native_menu` und gesetzte `ChromeInsets` gehen statt über `cfg`.

## CI-Läufe
Öffentliches Repo seit 27.12.2026, Actions-Minuten kostenlos (vorher privat: macOS zählte 10×, Windows 2×, deshalb lief automatisch nur Windows):
- **Bei jedem Push** nur der **Windows-Job**, bei `push` auf `main`, wenn sich `src/**`, `crates/**`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` oder `.github/workflows/**` ändern (reine Doku-Commits lösen nichts aus). macOS wird vor dem Push lokal geprüft.
- **Nachts** (`schedule`, 01:30 UTC) der **macOS-Job** auf `main`. Seit 29.12.2026 so, weil die macOS-Runner bei jedem Push oft über 10 min auf einen Runner warteten oder gar keinen bekamen. Rote Nacht-Läufe: `gh run list --workflow ci.yml --event schedule -L 3`.
- **Von Hand** (`workflow_dispatch`, Jobs einzeln wählbar):
  ```sh
  gh workflow run ci.yml                                # macOS-Job (Standard, ohne Push)
  gh workflow run ci.yml -f macos=false -f windows=true # Windows-Job ohne Push
  gh workflow run ci.yml -f macos=false -f package=true # Windows-Paket-Job (rune-cli, install.ps1)
  gh run watch                                          # letzten Lauf verfolgen
  ```
- Rust-Build-Cache (`Swatinem/rust-cache`, Schlüssel mit der Rune-rev) und `concurrency` mit `cancel-in-progress` (pro Auslöser: ein neuer Push bricht den alten Lauf ab, ein manueller Lauf nicht den vom Push).

## Audit: macOS-spezifische Stellen

| # | Stelle | Wo | Einschätzung | Lösung (Teil 1) | Offen für Teil 2 |
|---|---|---|---|---|---|
| 1 | **Speicherort** der Bibliothek und SoundFonts: `~/Library/Application Support/myPiano/` | `adapters/library_file` (`Store::default_location`) | hart kodiert aus `HOME` | `app_data_dir()` per `cfg`: macOS unverändert aus `HOME`, Windows `%APPDATA%\myPiano` (Roaming, wandert mit dem Profil), sonst `XDG_DATA_HOME`/`~/.local/share`. `MYPIANO_LIBRARY_DIR` gilt weiter zuerst. Bestimmung weiter nur in `main` (Test `library_location_is_only_decided_in_main`). Test `the_data_dir_follows_the_platform`. | Ordner wird angelegt, `library.json` schreibt (atomares Umbenennen auf NTFS) |
| 2 | **Titelleiste/Ampel**: Bedienleiste ist Titelleiste (`App::titlebar`), links Platz aus `chrome_insets().leading` | `ui/mod.rs`, `ui/toolbar.rs` | Rune zeichnet auf Windows die drei Fensterknöpfe (je 46 pt) **rechts** über die Leiste und meldet sie in `chrome_insets().trailing` (macOS 0). Ohne Platz lägen Seitenleisten-Knopf und „Aa“ darunter | `Metrics::caption_buttons` aus `trailing` als eigenes Kind am Ende der rechten Gruppe (kein Padding, sonst verschiebt sich die Mitte). Die Leiste entscheidet nach `toolbar_w` = Fenster − 2 × Knöpfe, was wegfällt (die Mitte bleibt in der Mitte, also trägt die rechte Hälfte die Knöpfe allein). Kleinstes Fenster auf Windows **960 × 560** (macOS 720 × 560), Test `the_toolbar_leaves_room_for_the_caption_buttons` für jede Breite | Aero Snap, Doppelklick maximiert, Rechtsklick Fenstermenü, Knöpfe in der Leiste zentriert |
| 3 | **Natives Menü** (Ablage: Öffnen, Zuletzt geöffnet, Liste leeren; Hilfe: Erste Schritte, Tastenkürzel; Kürzel ⌘O) | `menu.rs`, `app/persist.rs` (`set_menu`) | Rune hängt auf Windows mit eigener Titelleiste **keine** Win32-Menüleiste an (`App::menu_item`). Die Funktionen wären nicht erreichbar, ⌘O ginge nicht | `State::native_menu` (Startwert `platform::NATIVE_MENU`, nur macOS). Ohne: Menü-Knopf (☰, `app-menu`) ganz links in der Leiste mit denselben Ids und Funktionen (`ui::menus::app_menu`), und `Keys::Cmd` läuft über `on_key` mit Runes `Mods::cmd` (= Strg). Tastenkappe „Strg O“ (`platform::OPEN_CAP`) | Wie `Tx::popup_menu` auf Windows aussieht; ob Strg+O als `Key::Text("o")` mit `Mods::cmd` ankommt |
| 4 | **Systemschrift** | `style.rs` | Kommentar und [[ui-redesign]] sagten „SF Pro“. Tatsächlich zeichnet die App mit Runes eingebautem **Inter** (`AppSpec::families` Standard `("Inter", …)`), auch auf dem Mac | macOS bleibt Inter. Windows: `families = ("Segoe UI, Inter", "ui-monospace")` (`style::WINDOWS_SANS`). Fehlt Segoe UI, bleibt Inter | Ob Rune Segoe UI für den Sans-Platz lädt; Gewicht 650 (Segoe UI hat 600/700); tabellarische Ziffern; Breiten in der Leiste (sonst `WINDOWS_SANS` weglassen, dann Inter wie auf dem Mac) |
| 5 | **Finder / `open`** (Ordner zeigen) | `adapters/soundfont_dir::reveal`, Menütext | `open` gibt es auf Windows nicht | `explorer PFAD` (Windows), `xdg-open` (sonst); Texte „Ordner im Explorer zeigen“, „Doppelklick im Explorer“ über `platform::FILE_MANAGER` | `explorer.exe` meldet Exit-Code 1 auch bei Erfolg (wir warten nicht darauf) |
| 6 | **Dateien öffnen** (Doppelklick, „Öffnen mit“): `App::on_open_files` | `app/hooks.rs`, `cli.rs` | Rune ruft `on_open_files` auf Windows **nie** auf; Windows startet `mypiano.exe PFAD`. Die CLI lehnte ein bloßes Argument bisher mit Exit-Code 2 ab, ein Doppelklick wäre also gescheitert | `platform::FILE_ARGS` (nicht macOS): CLI nimmt bloße `.mid`/`.midi` an (`cli::check_with`), `initial_state` öffnet die erste (`cli::file_arg`). Zweiter Start: `rune::single_instance("de.timgehring.mypiano")` in `main`, Argumente kommen beim ersten über `App::on_open_args` an (`hooks::on_open_args`, relative Pfade zum Arbeitsordner des zweiten Prozesses). macOS unverändert | Doppelklick bei laufender App: Song im offenen Fenster, Fenster nach vorn |
| 7 | **LaunchServices / Dateizuordnung** (`file_types` in Cargo.toml, `install.sh` mit `lsregister`, Standard-App) | `Cargo.toml`, `scripts/install.sh` | macOS-Mechanik | `scripts/install.ps1`: ProgId `myPiano.mid` unter `HKCU\Software\Classes`, `OpenWithProgids` für `.mid`/`.midi`, `Applications\mypiano.exe\SupportedTypes`, `SHChangeNotify`. Standard-App setzt Windows nur mit Bestätigung (UserChoice geschützt): einmal „Öffnen mit → Immer“ | Zuordnung im Explorer, Icon der `.mid`-Dateien |
| 8 | **install.sh** (Bundle bauen, nach `~/Applications`, `lsregister`, Standard-App) | `scripts/install.sh` | nur macOS | `scripts/install.ps1` (Gegenstück): rune-cli der gepinnten rev prüfen/installieren, `rune bundle --format win-dir --icon assets\icon\myPiano.ico`, laufendes myPiano beenden, nach `%LOCALAPPDATA%\Programs\myPiano`, Startmenü-Verknüpfung, Zuordnung; `-Yes`, `-Uninstall`, `-SkipBuild`. UTF-8 mit BOM und CRLF (`.gitattributes`), damit Windows PowerShell 5.1 Umlaute liest. Läuft in der CI | Von Hand am PC, SmartScreen (unsigniert) |
| 9 | **Paketformat** (`formats = ["app"]`, `.icns`, ad-hoc-Signatur) | `Cargo.toml` `[package.metadata.rune.bundle]` | Rune kennt pro Ziel keine eigene Tabelle; `formats`, `icon` gelten für alle | Windows bekommt Format und Icon per CLI (`install.ps1`). Gewählt: **portabler Ordner `win-dir`** (siehe [[0023-windows-port]]); `win-setup` (Runes Installer, setzt Zuordnung selbst) und `msix` (braucht Windows-Host mit `makeappx` und eine Signatur, auch zum Testen) später. Auf dem Mac geprüft: `rune bundle --bin-path <Platzhalter> --target x86_64-pc-windows-msvc --format win-dir,win-zip` legt `mypiano.exe`, `Assets/myPiano.ico` an | `.exe` hat kein eingebettetes Icon (Explorer zeigt das Standard-Symbol, Verknüpfung und Zuordnung nutzen die `.ico`); später ggf. Ressource per `build.rs` |
| 10 | **make-icon.sh** (SVG → `.icns` mit AppKit/`iconutil`) | `scripts/make-icon.sh` | macOS-Werkzeuge | Erzeugt jetzt auch `assets/icon/myPiano.ico` (16–256 px PNG-Einträge, `scripts/pack-ico.py`); `--ico` nur die `.ico` (so erzeugt, die `.icns` blieb unberührt). Bleibt ein Mac-Skript: Die `.ico` liegt im Repo | Icon im macOS-Raster (Rand, Schatten) wirkt auf Windows evtl. klein; ggf. eigene Variante ohne Rand |
| 11 | **tools/blank-window** (Swift: Fenster-ID, Farben zählen) | `tools/blank-window/` | Untersuchung eines macOS-Startfehlers (Metal) | Bleibt macOS-only. Für Windows bei Bedarf eigenes Werkzeug (PowerShell + `PrintWindow`), erst wenn dort ein leeres Fenster auftaucht | Fenster 20× starten, Inhalt da? |
| 12 | **CoreMIDI-Retry** (`MIDIClientCreate` scheitert sporadisch) | `core::input::retry_delay_s`, `app/keyboard.rs` | Plattformneutral geschrieben, schadet unter Windows nicht | Fehlertexte mit `platform::MIDI_API` („Windows MIDI“) statt fest „CoreMIDI“ | — |
| 13 | **MIDI-Eingang/-Ausgang** (midir) | `adapters/midir_in.rs`, `midir_out.rs` | midir nutzt auf Windows **WinMM**: keine Hot-Plug-Meldungen (unser Watcher fragt ohnehin alle 500 ms ab, passt). Klassische WinMM-Ports sind **exklusiv**: Ein Eingang, den eine DAW offen hat, kann myPiano nicht öffnen, und unser Mithören an allen Eingängen sperrt sie für andere Programme. Windows MIDI Services (Windows 11 ab 24H2) teilt Ports | nichts geändert. Befund aus der CI: Der MIDI-Sende-Thread (`midi_out::spawn_sender`) wartet mit `thread::park_timeout`, das unter Windows nur im Raster des System-Timers (~15,6 ms) aufwacht; der Test `an_external_device_gets_timestamped_events_and_the_display_waits_for_it` wartet deshalb jetzt, bis die fällige Note abgeholt ist | Keyboard per USB, Hot-Plug, PRO.DX als Ausgang, gleichzeitig eine andere MIDI-App; ggf. nur das gewählte Gerät offen halten. **Timing zum PRO.DX messen** (Versatz bis ~15 ms?), Lösungskandidaten siehe *MIDI-Sende-Thread unter Windows* unten (noch nicht umgesetzt) |
| 14 | **Audio** (cpal) | `adapters/cpal_output.rs`, Engine | cpal nimmt **WASAPI** (geteilter Modus). Die Master-Clock hängt an `timestamp().playback` und `Stream::now()` auf derselben Uhr (macOS `mach_absolute_time`, Windows `QueryPerformanceCounter`). WASAPI-Puffer typisch 10 ms, Gerätelatenz meist höher als CoreAudio | nichts geändert | `--sync-test` (Puffer, Latenz, Sprünge), Latenz-Ausgleich, Ton beim Gerätewechsel, Bluetooth-Kopfhörer |
| 15 | **Konsolenfenster** | `main.rs` | Eine normale Rust-Binary öffnet unter Windows beim Doppelklick zusätzlich eine Konsole | `windows_subsystem = "windows"` nur für Release unter Windows (wie Runes Beispiele). Folge: Die Paket-`.exe` gibt bei `--version`/`--help` nichts aus (an die Konsole des Aufrufers hängen bräuchte `unsafe`); `cargo run` behält die Konsole | — |
| 16 | **Skripte** `perf.sh`, `snapshots.sh`, `pruef_fenster.py` (System Events, CGEvent), `default-app.swift`, `render-svg.swift` | `scripts/` | Shell/AppleScript/Swift | Bleiben macOS-Werkzeuge. `snapshots.sh` läuft auch in Git-Bash; der Rest erst bei Bedarf portieren (`perf.sh`: siehe Teil 2) | `perf.sh` in Git-Bash mit Inspect-Socket? |
| 17 | **Tests mit privaten MIDI-Dateien** | 25 Tests (Bohemian Rhapsody, nicht im Repo) | Scheitern auf jedem CI-Runner | Opt-in (27.12.2026): `#[cfg_attr(not(private_midi), ignore = …)]`, `cfg(private_midi)` setzt `build.rs` (App und Kern) nur bei `MYPIANO_PRIVATE_MIDI=1`. Ohne Variable meldet `cargo test` sie als „ignored“ (auch in CI); mit Variable scheitert ein Test, wenn die Datei fehlt | — |
| 18 | Dock, „Über myPiano“, `⌘Q`, Vollbild-Menüleiste (`chrome_insets().top`) | `menu.rs`, `ui/mod.rs` | macOS-Eigenheiten ohne Gegenstück; `top` ist auf Windows 0 | nichts nötig. `on_quit` läuft auch beim Schließen des Fensters (Alt+F4) | Speichern beim Schließen per Alt+F4 und beim Abmelden |

### MIDI-Sende-Thread unter Windows (~15,6 ms)
Befund aus der CI (Schritt 19): `midi_out::spawn_sender` wartet zwischen zwei fälligen Ereignissen mit `thread::park_timeout`. Unter Windows wacht das nur im Raster des System-Timers auf (Standard 15,625 ms), Töne an ein externes Gerät (PRO.DX) könnten also bis zu ~15 ms zu spät und ungleichmäßig rausgehen. Die SoundFont-Wiedergabe betrifft das nicht (sie läuft im Audio-Callback). **Noch nicht umgesetzt**, erst in Teil 2 messen. Lösungskandidaten:
1. **`timeBeginPeriod(1)` während der Wiedergabe** (winmm), beim Pausieren/Beenden `timeEndPeriod(1)`. Hebt die Timer-Auflösung prozessweit auf 1 ms, `park_timeout` wird damit genauer. Einfach, aber kostet etwas Strom, solange es gilt (deshalb nur während der Wiedergabe mit MIDI-Ausgang). Seit Windows 10 2004 wirkt es nur noch für den eigenen Prozess; minimierte Fenster können es ab Windows 11 ignorieren.
2. **Hochauflösender Waitable Timer** im Sende-Thread (`CreateWaitableTimerExW` mit `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`, ab Windows 10 1803): genaue Wartezeiten nur dort, ohne globale Wirkung. Das neue Ereignis aus dem Ring (Unpark) müsste dann zusätzlich über ein Event-Objekt wecken (`WaitForMultipleObjects`). `std::thread::sleep` nutzt einen solchen Timer bereits; kurze `sleep`-Schritte statt `park_timeout` wären eine billige Zwischenlösung, verlieren aber das sofortige Wecken.

Beide brauchen Win32-Aufrufe, also `unsafe` bzw. eine Crate, die sie sicher kapselt (`windows`/`windows-sys` sind selbst `unsafe`). Das kollidiert mit `#![forbid(unsafe_code)]` und braucht vorher eine Entscheidung (Rückfrage). Gehört in den Adapter bzw. hinter einen Port, nicht in den Kern.

## Teil 2: Checkliste am Windows-PC

0. **Einen Tag vor dem Test am PC: Paket-Job in der CI starten** (kostet einen Windows-Lauf ohne Cache, ~20–30 min, doppelt gezählt):
   ```sh
   gh workflow run ci.yml -f macos=false -f package=true
   gh run watch
   ```
   - [ ] grün? Sonst vorher beheben. Das Artefakt `mypiano-windows` (portabler Ordner) aus dem Lauf herunterladen (`gh run download -n mypiano-windows`) und am PC als Vergleich bereithalten

Vorher: Repo klonen (`git config core.autocrlf false` ist nicht nötig, `.gitattributes` hält die `.ps1`), Bohemian-Rhapsody-Dateien nach `assets\midi\` kopieren. **Nie gegen die echte Bibliothek prüfen:** für Prüfläufe `$env:MYPIANO_LIBRARY_DIR = "$PWD\target\pruef-library"`.

1. **Toolchain und Build Tools**
   - [ ] Visual Studio Build Tools 2022 („Desktopentwicklung mit C++“: MSVC, Windows SDK) installiert
   - [ ] rustup (MSVC-Host), im Repo `rustup show` → Toolchain aus `rust-toolchain.toml` (1.99.1) mit clippy/rustfmt
   - [ ] Git für Windows (Git-Bash für `snapshots.sh`)
   - [ ] `cargo build`, `cargo test`, `cargo clippy --workspace --all-targets -- -D warnings` grün (wie CI)
   - [ ] `cargo run -- --snap target\roll.png --scene later` → Bild ansehen (Schrift Segoe UI?)
2. **SoundFont-Ordner**
   - [ ] App einmal starten → `%APPDATA%\myPiano\` mit `library.json` angelegt
   - [ ] SoundFont nach `%APPDATA%\myPiano\soundfonts\` kopieren, App lädt sie („Lädt Klänge…“ verschwindet)
   - [ ] Menü → „Ordner im Explorer zeigen“ öffnet den Ordner; „SoundFont hinzufügen…“ kopiert hinein
   - [ ] Ohne SoundFont: Hinweis nennt `%APPDATA%\myPiano\soundfonts`
3. **Fenster**
   - [ ] Fensterknöpfe rechts in der Leiste, nichts darunter; Mitte (Wiedergabe) zentriert
   - [ ] Ziehen an freien Stellen, Doppelklick maximiert, Aero Snap (Win+←/→, Snap-Layouts über Maximieren), Rechtsklick/Alt+Leertaste Fenstermenü
   - [ ] Kleinstes Fenster 960 × 560: Leiste ohne Überlappung; 125 %/150 % Skalierung, zweiter Monitor mit anderer Skalierung
   - [ ] Menü-Knopf: Öffnen, Zuletzt geöffnet (Klick lädt), Liste leeren, Erste Schritte, Tastenkürzel
   - [ ] Strg+O öffnet den Dialog; Tastenkürzel-Übersicht zeigt „Strg O“; Leertaste, A/B/L/W/V, ←/→
   - [ ] Schrift: Segoe UI lesbar, Gewichte, Ziffern tabellarisch (Zeit springt nicht); sonst `WINDOWS_SANS` entfernen
   - [ ] Tooltips (eigene), Popup-Menüs (Gerät, „Aa“), Dateidialog mit Filter `.mid`/`.midi`, Drag-and-drop aus dem Explorer
   - [ ] Schließen (X, Alt+F4) speichert (Einstellungen danach in `library.json`)
4. **Ton**
   - [ ] Wiedergabe hörbar, synchron zur Roll, Tempo 50 %, Loop, Pause ohne Sprung
   - [ ] Ruhe-CPU nach Pause (Stille-Wächter), Gerätewechsel (Kopfhörer ein/aus) im laufenden Betrieb
5. **`--sync-test`**
   - [ ] `cargo run --release -- --sync-test`: Puffergröße, Latenz, Sprünge notieren und mit macOS vergleichen ([[rune-notes]] „Messung Schritt 3“); Latenz-Ausgleich im Menü prüfen
6. **MIDI-Keyboard**
   - [ ] USB-Keyboard erkannt, „Taste drücken“ → verbunden; Warte-Modus, Feedback grün/rot
   - [ ] Ab- und wieder anstecken (Hot-Plug über Abfrage); Fehlermeldung beginnt mit „Windows MIDI:“
   - [ ] Gleichzeitig eine andere MIDI-App offen: wer bekommt den Port? (WinMM exklusiv)
7. **PRO.DX** (externes Gerät als Klangquelle)
   - [ ] als MIDI-Ausgang wählbar, Ton, Latenz-Ausgleich, Lautstärke pro Stimme (CC7), Ausstecken → zurück zur SoundFont
   - [ ] Timing: kommen die Töne gleichmäßig oder im ~15-ms-Raster (`park_timeout` im Sende-Thread, Audit Nr. 13)? Mit `--sync-test` und PRO.DX hören/messen
8. **Paket**
   - [ ] `powershell -ExecutionPolicy Bypass -File scripts\install.ps1` (fragt), danach Startmenü → myPiano
   - [ ] Kein Konsolenfenster; Icon in Startmenü und Taskleiste
   - [ ] `.mid` im Explorer: „Öffnen mit“ → myPiano, „Immer“; Doppelklick startet mit dem Song; Doppelklick bei laufender App lädt ins offene Fenster (kein zweites Fenster)
   - [ ] SmartScreen-Warnung beim ersten Start notieren (unsigniert)
   - [ ] `scripts\install.ps1 -Uninstall` entfernt alles außer `%APPDATA%\myPiano`
9. **perf.sh-Messung**
   - [ ] `scripts/perf.sh` in Git-Bash lauffähig machen (CPU/Speicher von außen: `Get-Process` statt `ps`), oder Messpunkte allein (`MYPIANO_PERF=1`)
   - [ ] Frame-Zeiten, Audio-Callback, CPU beim Abspielen gegen die Budgets ([[0021-messpunkte-und-budgets]]); Tabelle in [[performance]]
10. **Danach:** Befunde hier und in [[rune-notes]] nachtragen, Rune-Issues für Windows-Fehler suchen/melden, Roadmap Schritt 19 abhaken.
