# Architektur-Refactoring (Schritt 12)

> **Umgesetzt** 19.12.2026 (Phase A und B, Commits „Step 12, part 1–13“), Entscheidung [[0015-ports-und-adapters]]. Abweichungen vom Plan: `bars` zog mit `playback` um (Schritt 11 statt 10, es hängt an `LoopSpan`); `song.rs` beim Umzug geteilt (Import, Tempo-Map, Paarung, Schlagraster, Stimmen); `KeyboardWatcher` ersetzt den Starter des CoreMIDI-Retry; die Clippy-Lints für Bibliotheks-API im Kern mit `Default` für `WallClock`/`VirtualClock` und `KeyRange::is_empty` erfüllt. Endstand: 279 Tests grün, 5 ignoriert (2 neue durch den Retry).
>
> Stand vorher: 19.12.2026, nach Schritt 11b. Plan **freigegeben** mit drei Änderungen (ui-Schritt Pflicht in Phase A, library.json-Schutz strukturell, Commits in Phase A selbstständig). Ausgangswert: `cargo test` = 277 grün, 5 ignoriert.
> Bezug: [[architecture]], [[roadmap]], [[rune-notes]].

## Kurzfassung
- Die Logik ist heute schon weitgehend sauber getrennt (Leitidee 3 in [[architecture]]). `song`, `theory`, `keys`, `bars`, `practice` und `playback` hängen weder an Rune noch an cpal oder midir. Die vorhandenen Traits `Clock`, `Synth` und `midi_out::Port` sind schon Ports, sie heißen nur nicht so.
- Die Probleme liegen an drei Stellen:
  1. **`main.rs`**: `State` ist UI-Zustand, Anwendungslogik und Verdrahtung in einem. Dazu kommen 2 500 Zeilen App-Tests.
  2. **Gemischte Module**: Ein Modul enthält jeweils einen reinen Teil und einen Adapter, z. B. `audio` (Engine und cpal), `input` (Devices und midir), `midi_out` (OutSink und midir), `library` (Modell, JSON und SHA) und `soundfonts` (Auswahl und Dateisystem).
  3. **Wenige echte Grenzverletzungen**: `library` → `main` (`SidebarChoice`), `display_clock` → `style` und `rune::Color` in der reinen `Timeline`.
- **Vorschlag:** Workspace mit `mypiano-core` (Domäne, Wiedergabe-Engine, Ports) und `mypiano-app` (Rune-UI, `State`, Adapter). Der Weg dahin: erst *innerhalb* des einen Crates Module zerlegen und Grenzen bereinigen. Danach ist der Umzug ins Core-Crate fast nur noch Verschieben. 13 kleine Schritte, nach jedem sind die Tests grün und die App verhält sich gleich.
- **Bewusst nicht in Schritt 12:** `State` wandert nicht ins Core, es gibt keine neuen Abhängigkeiten und kein neues Verhalten. Einen optionalen Folgeschritt dafür beschreibt Abschnitt 4.5.

---

## 1. Ist-Zustand

### 1.1 Module und Zeilen
Gezählt mit `wc -l`. „Code“ = Zeilen vor `mod tests`, „Tests“ = Zeilen ab `mod tests`, „#T“ = Anzahl Tests laut `cargo test`.

| Modul | Gesamt | Code | Tests | #T | Inhalt (kurz) |
|---|---:|---:|---:|---:|---|
| `main.rs` | 4 605 | 2 102 | 2 503 | 75 | `State`, `FontState`, `InputState`, Laden des Tons, Bibliothek merken, Rune-Hooks, Scenes, `main` |
| `playback.rs` | 2 732 | 1 453 | 1 279 | 49 | `Clock`-Trait, `LoopSpan`, `ClockAnchor`, Wand-/virtuelle/Switch-Uhr, `Sequencer`, `Command`, `Synth`-Trait, `Transport` |
| `ui.rs` | 1 548 | 1 517 | 31 | 1 | gesamte View: Bedienleiste, Menüs, Fortschrittsleiste, Seitenleiste, Roll, Startbildschirm, Akkordzeile, Klaviatur |
| `audio.rs` | 1 513 | 743 | 770 | 20 | `Engine` (Callback-Inhalt), `AudioClock`, `RustySynth`, SoundFont laden, cpal-Stream |
| `song.rs` (+ `gm`, `mix`) | 1 805 | 1 157 | 648 | 26 (+1 +6) | Import, Tempo-Map, Paarung, Schlagraster, Stimmen, GM-Namen, `VoiceMix` |
| `theory.rs` (+ `chords`) | 1 077 | 522 | 555 | 26 | Namenstabelle, Akkorderkennung, `ChordTimeline` |
| `library.rs` (+ `store`) | 1 284 | 818 | 466 | 22 (+9) | Modell, JSON, SHA-Schlüssel, `Debounce`, `ago`; `Store` (Datei) |
| `midi_out.rs` | 836 | 534 | 302 | 8 | `device_song`, `OutSink`, Sende-Thread, `Port`, midir-Port |
| `input.rs` | 802 | 604 | 198 | 7 | `parse`, `Devices`, `InputFeed`, `StatusSlot`, Watcher-Thread (midir) |
| `display_clock.rs` | 714 | 519 | 195 | 8 | `Timeline::frame` (rein), `LiveTargets`, `InputSide`, `Scrub`, Display-Thread |
| `soundfonts.rs` | 485 | 354 | 131 | 6 | `pick`, `missing_instruments`, `sf2_name`, `list`/`import`/`reveal` (Dateisystem) |
| `practice.rs` | 456 | 265 | 191 | 11 | `WaitPlan`, `Waiter`, `judge` |
| `style.rs` | 420 | 302 | 118 | 9 | Design-Tokens, Kontrast |
| `keys.rs` | 288 | 176 | 112 | 7 | `KeyRange`, `KeyLayout` |
| `bars.rs` | 205 | 131 | 74 | 5 | Taktgrenzen |
| `menu.rs` | 132 | 91 | 41 | 2 | Menü Ablage |
| `icons.rs` | 105 | 105 | 0 | 0 | SVG-Icons |
| **Summe** | **19 007** | | | **277** | |

Fast die Hälfte der Zeilen sind Tests. `main.rs` ist nur halb so groß, wie es aussieht: 2 100 Zeilen Code, 2 500 Zeilen Tests.

### 1.2 Abhängigkeiten (wer importiert wen)
Nur Produktionscode. `(T)` = nur in Tests, ⚠ = Grenzverletzung (siehe 1.4).

```
                         ┌──────────────── main.rs (State, Hooks) ────────────────┐
                         │ importiert alle Module                                │
                         └───────────────────────────────────────────────────────┘
       ▲ State, RecentItem, ProgressDrag,         ▲ SidebarChoice ⚠
       │ DROP/MIDI_EXTENSIONS                     │
  ┌────┴────┐  ┌──────┐                      ┌────┴─────┐
  │   ui    │  │ menu │──▶ ui                │ library  │──▶ playback (LoopSpan), song, song::mix
  └─┬───────┘  └──────┘                      └────┬─────┘
    │ style, icons, keys, theory,                 │ store ──▶ library
    │ song::mix, soundfonts                  
                                                  
  ┌───────────────┐                          ┌──────────┐
  │ display_clock │──▶ playback (Clock),     │  audio   │──▶ playback, practice, song,
  └───────────────┘    keys, practice, song, └──────────┘    midi_out (start_midi),
                       song::mix, theory,                    soundfonts (missing_instruments),
                       input (InputFeed),                    (T) input::parse
                       style ⚠                            
                                              ┌──────────┐
  ┌──────────┐                                │ midi_out │──▶ playback (MidiEvent, Synth), song
  │ soundfonts│──▶ song (Voice, gm),          └──────────┘
  └──────────┘    (T) audio, (T) library::store
                                              ┌──────────┐
  ┌──────┐                                    │  input   │──▶ –
  │ bars │──▶ playback (LoopSpan), song       └──────────┘
  └──────┘
  ┌──────────┐                                ┌──────────┐  ┌──────┐  ┌────────┐
  │ playback │──▶ practice, song              │ practice │  │ keys │  │ theory │ ──▶ –
  └──────────┘                                └──────────┘  └──────┘  └────────┘
  song ──▶ theory::chords;  song::mix ──▶ song, keys;  style, icons ──▶ nur rune
```

Zyklen: `main` ↔ `ui`/`menu`/`library` (über die Wurzel des Crates). Sonst ist der Graph azyklisch. Die Tabelle *Module* in [[architecture]] ist bei `display_clock` und `library` nicht mehr aktuell: Sie nennt dort nicht alle Abhängigkeiten.

### 1.3 Externe Crates pro Modul

| Modul | rune / rune-kit | cpal | midir | rustysynth | rtrb | triple_buffer | rune-sha / rune-json | midly |
|---|---|---|---|---|---|---|---|---|
| `main` | ● `AppSpec`, `App`, `Tx`, `Waker`, `AppHandle`, `KeyEvent`, `task::Reply`, `is_headless`, `extra_args` | | | | | | | (T) |
| `ui` | ● alles + `rune_kit::Slider` | | | | | | | |
| `menu`, `style`, `icons` | ● `MenuItem`/`Label`, `Color`/`TextStyle`, `Icon` | | | | | | | |
| `display_clock` | ● `Live`, `LiveText`, `Color`, `Waker` | | | | | | | |
| `audio` | | ● Stream, `StreamInstant` | (T) | ● `SoundFont`, `Synthesizer` | ● | ● | | |
| `midi_out` | | | ● `MidiOutput` (nur `open_port`) | | ● | | | |
| `input` | | | ● Watcher, Probes, connect | | ● | | | |
| `library` | | | | | | | ● Schlüssel, JSON | |
| `song` | | | | | | | | ● |
| `playback`, `practice`, `bars`, `keys`, `theory`, `soundfonts`, `library::store` | – | – | – | – | – | – | – | – |

`std::fs` kommt in `song` (`Song::load`), `soundfonts` (`list`, `import`, `sf2_name`) und `library::store` vor. `std::process` (Finder öffnen) nur in `soundfonts::reveal`.

### 1.4 Grenzverletzungen und Mischungen

| # | Wo | Was | Warum es stört |
|---|---|---|---|
| G1 | `library.rs:12` | `use crate::SidebarChoice` (definiert in `main.rs`) | Ein reines Modul hängt an der Wurzel der App. Das verhindert, `library` ins Core zu verschieben |
| G2 | `display_clock.rs:24, 268–293` | `style::FEEDBACK_OK/WRONG`, `style::label_on` | Die Anzeige-Logik kennt Design-Tokens |
| G3 | `display_clock.rs` `Timeline`, `Frame`, `DEFAULT_GLOW` | `rune::Color` in reinen Datentypen | `Timeline::frame` ist die zentrale reine Funktion der Anzeige, kann aber wegen des Typs nicht ohne Rune kompilieren |
| G4 | `display_clock.rs` `InputSide` | leert den Keyboard-Ring, bewertet (`practice::judge`), ruft `clock.note_input`, setzt Live-Werte | Drei Aufgaben in einem Typ: Eingang, Übe-Logik und Anzeige |
| G5 | `audio.rs` | Engine und `AudioClock` (rein, mit Fakes getestet) neben cpal-Stream, rustysynth, SoundFont-Datei, `start_midi` (kennt `midi_out`) und `soundfonts::missing_instruments` | Adapter und Kern in einer Datei: Die reinen Teile lassen sich nur mit cpal kompilieren |
| G6 | `input.rs`, `midi_out.rs` | reine Teile (`parse`, `Devices`, `InputFeed`, `OutSink`, Sende-Thread) neben midir | wie G5 |
| G7 | `library.rs` | `SongKey::of` (rune-sha), `to_json`/`from_json` (rune-json) | Das Modell gilt in [[architecture]] als „rein“, hängt aber an zwei Rune-Crates |
| G8 | `soundfonts.rs` | `pick`/`missing_instruments` (rein) neben `list`/`import`/`reveal` (Dateisystem, `open`) | wie G5 |
| G9 | `main.rs` `State` | Anwendungslogik nimmt `&mut Tx` (`persist`, `expire_font_notice`), hält `AppHandle`, `Waker`, `rune::task::Reply`, `Cell` für die View, `view_builds` | Die Anwendungslogik ist nur mit Rune testbar. Deshalb laufen alle 75 App-Tests über `rune::Runtime` |
| G10 | `main.rs` → `ui`/`menu` | `ui` liest 27 `pub`-Felder von `State` (von 41) direkt, `menu` und `ui` importieren die Wurzel | Innerhalb der App in Ordnung, macht aber jede Umstrukturierung von `State` teuer |
| G11 | `song.rs:190` | `Song::load(path)` liest die Datei | Kleine IO in der Domäne. `Song::from_bytes` gibt es schon |
| G12 | `soundfonts` (T) → `audio`, `library::store` | Test-Helfer quer | Nur in Tests, fällt beim Aufteilen aber auf |

Keine Verletzung, aber erwähnenswert: `playback::WallClock` liest `Instant::now()` direkt. Das ist `std` und darf im Core bleiben, weil der Ruf schon hinter einer Closure (`AnchoredClock<F>`) liegt.

---

## 2. Ziel: Ports & Adapters als Cargo-Workspace

### 2.1 Die zwei Crates

```
myPiano/
├── Cargo.toml                 Workspace-Wurzel UND Paket mypiano-app (bin "mypiano", Bundle-Metadaten)
├── src/                       mypiano-app
│   ├── main.rs                Module, main(), AppSpec
│   ├── app/                   State und seine Teile (siehe 3.1)
│   ├── ui/                    View (optional zerlegt, siehe 3.3)
│   ├── display/               LiveTargets, Scrub, InputSide, Display-Thread
│   ├── style.rs, icons.rs, menu.rs
│   └── adapters/
│       ├── cpal_output.rs     Stream öffnen, start, start_midi            (cpal)
│       ├── rustysynth.rs      RustySynth: Synth, LoadedFont, load         (rustysynth)
│       ├── midir_in.rs        Watcher, Probes, connect                    (midir)
│       ├── midir_out.rs       MidirPort: MidiPort, open_port              (midir)
│       ├── library_file.rs    Store, JSON, SongKey-Hash, TempDir          (rune-json, rune-sha)
│       └── soundfont_dir.rs   list, import, reveal, sf2_name von Datei    (std::fs, open)
└── crates/mypiano-core/       keine Abhängigkeit auf rune*, cpal, midir, rustysynth
    └── src/
        ├── lib.rs             #![forbid(unsafe_code)]
        ├── ports.rs           alle Port-Traits an einer Stelle (Re-Exports + neue)
        ├── song/ theory/ keys.rs bars.rs practice.rs          (unverändert)  midly
        ├── playback/          Uhren, Sequencer, Transport (zerlegt, siehe 3.2)
        ├── engine/            Engine, Published, Links, AudioClock (aus audio)  rtrb, triple_buffer
        ├── input.rs           parse, Devices, InputFeed, StatusSlot (ohne midir) rtrb
        ├── midi_out.rs        device_song, OutSink, Sende-Thread (ohne midir)   rtrb
        ├── library.rs         Modell, SidebarChoice, Debounce, ago (ohne JSON/SHA)
        ├── soundfonts.rs      FontFile, pick, missing_instruments, missing_notice
        └── timeline.rs        Timeline, Frame, frame(), format_time, stop_at_end
```

**Warum die App im Wurzelverzeichnis bleibt** (statt `crates/mypiano-app`): `rune bundle`, `scripts/install.sh`, `cargo run -- --snap …`, `target/`, die Pfade über `CARGO_MANIFEST_DIR` (`assets/midi/test.mid`, Icon) und `tools/blank-window` funktionieren dann unverändert. `rune bundle` kann zwar auch Workspace-Mitglieder (`-p`, Ausgabe nach `<workspace>/target/bundle`, gesehen in `rune-cli/src/bundle/config.rs`), aber das wäre ein zusätzliches Risiko ohne Nutzen. Das Verschieben nach `crates/mypiano-app` bleibt später ein eigener kleiner Schritt.

**Wurzel-`Cargo.toml`:** `[workspace] members = [".", "crates/mypiano-core"]` und `default-members = [".", "crates/mypiano-core"]`. Ohne `default-members` liefe `cargo test` in einem Workspace mit Wurzelpaket nur die App-Tests. Gemeinsame Versionen stehen in `[workspace.dependencies]`, die Toolchain bleibt in `rust-toolchain.toml`.

**Grenzregel:** Das Core-Crate darf nur `std`, `midly`, `rtrb` und `triple_buffer` benutzen. `rtrb` und `triple_buffer` sind reine, plattformfreie Datenstrukturen, und die Engine *ist* im Kern lock-freier Datenaustausch. Ohne sie bräuchte es eigene Ring-Traits, ein Umbau ohne Gewinn. Ob die Regel hält, sagt der Compiler: Das Core-Crate hat die anderen Crates gar nicht in seiner `Cargo.toml`.

**Pfade in der App:** In `src/main.rs` steht `pub use mypiano_core::{song, theory, keys, bars, practice, playback, …};`. Dadurch gelten `crate::song::Song` und `use crate::playback::Clock` in der App weiter, und der Diff beim Umzug bleibt klein.

### 2.2 Ports

Ein Port ist eine Schnittstelle, über die der Kern mit der Außenwelt spricht, ohne sie zu kennen. Hier ist das fast immer ein Trait. Vier gibt es schon, vier kommen dazu.

| Port | Richtung | Heute | Im Core | Adapter (App) | Test-Ersatz |
|---|---|---|---|---|---|
| **`Clock`**: Wiedergabe steuern und Position lesen | UI → Kern | `playback::Clock` | bleibt, Re-Export in `ports` | – (Implementierungen sind Kern: `WallClock`, `VirtualClock`, `SwitchClock`, `AudioClock`) | `VirtualClock` |
| **`Synth`**: Klangerzeuger im Audio-Thread (MIDI-Events rein, Samples raus) | Kern → außen | `playback::Synth` | bleibt | `RustySynth` | Fake-Synth in `audio::tests`; `OutSink` ist eine Kern-Implementierung (stempelt Events für den Sende-Thread) |
| **`MidiPort`**: Bytes an ein MIDI-Gerät | Kern → außen | `midi_out::Port` | umbenannt, sonst gleich | `MidirPort` | `FakePort` |
| **`TimeSource`**: „jetzt“ auf der Uhr des Audio-Streams | Kern ← außen | `audio::StreamNow` (`Arc<dyn Fn() -> f64>`) | Typalias in `ports` | cpal: `Stream::now()` | Fake-Uhr |
| **`Wake`**: UI wecken (View neu bauen) | Kern → außen | `rune::Waker` in `display_clock`, `input::spawn_watcher` | `type Wake = Arc<dyn Fn() + Send + Sync>`. Das ist genau der Typ von `rune::Waker`, es braucht keine Umwandlung | Runes Waker | Zähler-Closure |
| **`LibraryStore`**: Bibliothek laden und speichern | App → außen | konkreter `library::store::Store`, `Option<Store>` in `State` | **neu:** `trait LibraryStore { fn load(&self) -> Loaded; fn save(&self, &Library) -> io::Result<()>; fn dir(&self) -> &Path; }` | `FileStore` (JSON-Datei, atomar) | `TempDir`-Store wie heute; später ein reiner Speicher-Store |
| **`KeyboardWatcher`**: MIDI-Eingänge finden, verbinden, Noten in den `InputFeed` schreiben | außen → Kern | `input::spawn_watcher(feed, slot, wake)` | **neu:** ein Trait mit einer Methode `spawn(feed, slot, wake)`. Die Datenkanäle `InputFeed` (Noten) und `StatusSlot` (Geräteliste) *sind* schon der Port und bleiben im Core | `MidirWatcher` | `FakeKeyboard`, `slot.publish(…)` |
| **`SoundOutput`**: laufenden Ton für einen Song starten (SoundFont oder MIDI-Ausgang) | App → außen | Funktionszeiger `AudioStarter`, `MidiStarter` in `State` | **in Schritt 12 noch App-intern** (Trait in `app/sound`), weil `LoadedFont` einen `rustysynth::SoundFont` hält. Ins Core erst mit dem Session-Schritt (4.5) | `CpalOutput` (`audio::start`, `start_midi`) | `fake_start`, `fake_midi_start` |

**Song-Import** braucht keinen eigenen Trait. Das Core bietet `Song::from_bytes(&[u8])` und `SongKey`. Die App liest die Datei und berechnet den SHA-256 (rune-sha). `Song::load(path)` wandert in die App (als Hilfsfunktion) oder bleibt `#[cfg(test)]`.

**Anzeige** braucht ebenfalls keinen Trait. Das Core liefert die reine Funktion `Timeline::frame(pos) -> Frame`, die App schreibt den `Frame` in Runes `Live`-Werte (`LiveTargets::show`). Ein `FrameSink`-Trait hätte genau eine Implementierung.

### 2.3 Was sich am Code dafür ändert (nur an den Grenzen)
- **G1:** `SidebarChoice` wandert nach `library` (es ist eine gespeicherte Einstellung). `sidebar_open(window_w, choice)` braucht `style::NARROW_W` und bleibt in der App.
- **G2/G3:** `Timeline`/`Frame` tragen pro Taste die **Stimme** (`key_voice: Vec<u16>`) statt `rune::Color`. `LiveTargets::show` macht daraus per `style::voice_rgb` die Farbe. Heute wird `voice_color` schon als Funktion an `Timeline::new` übergeben, die Farbe entsteht also ohnehin in der App. Das Feedback liefert `Feedback::{Ok, Wrong}` statt einer Farbe, die App wählt `FEEDBACK_OK/WRONG`. Der Vergleich „Wert hat sich geändert“ (`Live::set` meldet `bool`) bleibt gleich billig.
- **G4:** Aus `InputSide::drain` wird ein reiner Teil im Core (`practice::InputTracker`: gedrückte Tasten, Generationswechsel → alle loslassen, Urteil). Er gibt Ereignisse zurück (`Pressed`, `Released`, `Judged(Feedback)`). Den Ring leeren und die Live-Werte setzen bleibt in der App. *Optional*: Der Schritt ist nicht nötig, um `display_clock` ins Core zu bekommen, weil `InputSide` in der App bleiben kann.
- **G5–G8:** Die Module werden entlang der Naht zerteilt, siehe Schritte 4–8 in Abschnitt 4.

---

## 3. Aufteilung der großen Dateien

**Zielgrößen:** Code pro Datei ≤ 500 Zeilen, besser 150–400. Die Tests bleiben neben dem Code (`foo.rs` + `foo/tests.rs` oder `mod tests` am Ende), damit „Code und seine Tests in einer Datei“ als Arbeitsweise erhalten bleibt. Test-Dateien dürfen größer sein (≤ 700). Die Grenze ist kein Selbstzweck. Sie ist ungefähr das, was man in einer Sitzung komplett im Kopf hat, und das, was Claude Code ohne Teil-Lesen in einem Zug liest.

**Rust-Detail zur Sichtbarkeit:** Mehrere `impl State`-Blöcke in verschiedenen Dateien gehen problemlos. Liegen sie in **Untermodulen von `app`** (wo `State` definiert ist), sehen sie dessen private Felder. Die Felder müssen also nicht `pub` werden.

### 3.1 `main.rs` (2 100 Zeilen Code + 2 500 Zeilen Tests)

| Neue Datei | Inhalt (heute in `main.rs`) | ca. Code | Begründung |
|---|---|---:|---|
| `main.rs` | `mod`-Liste, `pub use mypiano_core::…`, `main()` mit `AppSpec`, Menü, Titelleiste | 80 | Einstieg, nur Verdrahtung |
| `app/mod.rs` | `State`-Struct, `State::new`, `start_screen_state`, Konstanten (`PX_PER_SECOND`, Hinweistexte, Endungen), `RollNote`, `build_view_data`, `voice_color` | 350 | Eine Stelle, an der man sieht, was der Zustand ist |
| `app/hooks.rs` | `initial_state`, `setup`, `poll`, `on_quit`, `on_open_files`, `first_midi`, `arg_value`, `has_flag`, `on_key_capture`, `on_key` | 280 | Alle Rune-Einstiegspunkte zusammen; zeigt, was in welchem Takt passiert |
| `app/scenes.rs` | Liste der Scenes, `show_sample_start_screen`, `show_sample_keyboard` | 150 | Headless-Startzustände stören beim Lesen der echten Logik |
| `app/transport.rs` | Play/Pause, Seek, Tempo, Loop A/B/L, Takt vor/zurück, `progress_drag`, `ProgressDrag`, `clock_changed`, `show_now`, `shown_position` | 230 | Wiedergabe-Bedienung (Schritt 2 und 6) |
| `app/voices.rs` | Sichtbar/hörbar, Presets, `set_mix`, `rebuild_view_data`, Seitenleiste (`toggle_sidebar`, `sidebar_open_at`, `sidebar_open`) | 120 | Spurwahl (Schritt 4 und 7) |
| `app/song.rs` | `open_song`, `replace_song`, `song_chords`, `chord_listing`, `title_of` | 160 | Song wechseln (Schritt 4 und 9) |
| `app/library.rs` | `Persisted`, `RecentItem`, `attach_library`, `song_settings`, `commit`, `persist`, `save_now`, `save_library`, `refresh_recent`, `update_menu`, `forget/clear_recent`, `apply_settings`, `unix_now` | 330 | Bibliothek (Schritt 9) |
| `app/keyboard.rs` | `InputState`, Warte-Modus, `choose_device`, `poll_devices`, `set_play_own` | 170 | MIDI-Keyboard (Schritt 10) |
| `app/sound/mod.rs` | `FontState`, `Sound`, `FontSource`, `LoadKind`, Font-/Ausgang-/Latenz-Wahl (`choose_font`, `choose_output`, `set_latency`, `nudge_latency`, `toggle_font_for_song`, `add_soundfont`, `reveal_fonts`, `output_lost`, `silence_output`, `expire_font_notice`) | 380 | Klangquelle: Wahl (Schritt 11a/b) |
| `app/sound/loading.rs` | `AudioReady`, `AudioResult`, `SoundOutput` (aus den Startern), `start_audio_loading`, `font_source`, `poll_audio_loading`, `install_audio`, `install_clock`, `load_audio`, `retire_clock`, `spawn_sync_report` | 330 | Klangquelle: Hintergrund-Laden und Uhrwechsel. Der heikelste Teil, deshalb für sich |

Die **Tests** folgen denselben Abschnitten, die es in `main.rs` schon gibt:

| Test-Datei | heute `main.rs` Zeilen | ca. |
|---|---|---:|
| `app/tests/support.rs` (Runtime-Aufbau, `change`, Fake-Starter, Test-Songs) | Anfang von `mod tests` | 150 |
| `app/tests/playback.rs` (Allgemein, Rebuild-Zählung, Spurwahl) | 2102–2745 | 500 |
| `app/tests/progress_loop.rs` | 2746–3025 | 280 |
| `app/tests/library.rs` | 3026–3437 | 410 |
| `app/tests/keyboard.rs` | 3438–3810 | 370 |
| `app/tests/soundfonts.rs` | 3811–4155 | 345 |
| `app/tests/midi_out.rs` | 4156–4605 | 450 |

### 3.2 `playback.rs` (1 450 Zeilen Code + 1 280 Zeilen Tests), ins Core

| Neue Datei | Inhalt | ca. Code | ca. Tests | Begründung |
|---|---|---:|---:|---|
| `playback/mod.rs` | Modul-Doku, `pub use` | 30 | – | Pfade `playback::X` bleiben gleich |
| `playback/clock.rs` | `Clock`-Trait, `MIN_LOOP_S`, `LoopSpan`, `ClockAnchor`, `hold_distance` | 210 | 130 | Der Port und seine Wertetypen: Was ist eine Position? |
| `playback/anchored.rs` | `Anchored`, `AnchoredClock`, `WallClock`, `VirtualClock` | 250 | 210 | Uhren ohne Ton, eine Logik mit zwei Zeitquellen (Tests „Uhren mit Loop“, „Warte-Modus in der virtuellen Uhr“) |
| `playback/switch.rs` | `SwitchClock` | 90 | 40 | Wechsel Wand → Audio, eigene Regeln (Übergabe von Loop, Plan, Tempo) |
| `playback/sequencer.rs` | `MidiEvent`, `SeqNote`, `SeqEvent`, `Sequencer` (`advance`, `seek`, Gains, Loop-Umbruch) | 400 | 380 | Herz des Abspielens |
| `playback/controls.rs` | Regler-Slots (`control_slot`, `control_default`, `is_parameter_controller`), Wiederherstellung am Loop, `ChannelVolume`, `scaled_volume` | 200 | 170 (Teil von „Externes Gerät: CC7“) | Wiederherstellung und CC7 sind eigenständige, knifflige Regeln. Ohne sie wird der Sequencer lesbar |
| `playback/transport.rs` | `Command`, `Synth`-Trait, `EVENT_BLOCK`, `Transport` (Play/Pause, lineare Position, sample-genauer Loop, Warte-Modus) | 320 | 350 | Was im Audio-Callback pro Puffer passiert |

Ob `controls.rs` sauber abtrennbar ist, entscheidet sich erst am Code. Hängen die Slots zu eng an `Sequencer`-Feldern, bleibt es bei `sequencer.rs` mit ~600 Zeilen. Das wäre vertretbar, weil es *ein* Konzept ist.

### 3.3 Weitere (kleiner, gleiches Prinzip)
- **`audio.rs`** → Core `engine/mod.rs` (`Published`, Links, Kapazitäten, 120), `engine/engine.rs` (`Engine<S>`, 180), `engine/audio_clock.rs` (`ClockSide`, `AudioClock`, 230). App: `adapters/cpal_output.rs` (`open_stream`, `start`, `start_midi`, `stream_seconds`, 150), `adapters/rustysynth.rs` (`RustySynth`, `LoadedFont`, `load_soundfont`, 70). Die Tests mit Fake-Synth und Fake-Uhr gehen ins Core, die ignorierten Tests am echten Gerät und mit echter SoundFont in die App.
- **`input.rs`** → Core behält `parse`, `PortInfo`, `Action`, `DeviceStatus`, `Devices`, `InputFeed`, `StatusSlot`, `FakeKeyboard` (≈ 390). App `adapters/midir_in.rs`: `spawn_watcher`, `Probes`, `probe`, `connect` (≈ 210).
- **`midi_out.rs`** → Core behält alles außer `MidirPort`/`open_port` (≈ 500). App `adapters/midir_out.rs` (≈ 30).
- **`library.rs`** → Core: Modell, `restore_mix`, `voice_settings`, `fitting_*`, `Debounce`, `ago`, `SidebarChoice` (≈ 380). App `adapters/library_file.rs`: `to_json`/`from_json` mit Helfern, `SongKey::of` → `song_key(bytes)`, `Store`, `TempDir` (≈ 400 + Tests).
- **`soundfonts.rs`** → Core: `FontFile`, `pick`, `missing_instruments`, `missing_notice`, `title_of`, `is_soundfont`, `EXTENSIONS`, `sf2_name(bytes)` (rein, arbeitet auf Bytes). App `adapters/soundfont_dir.rs`: `list`, `import`, `reveal`, Test-SF2 schreiben.
- **`display_clock.rs`** → Core `timeline.rs` (`Timeline`, `Frame`, `format_time`, `stop_at_end`, ≈ 220). App `display/`: `LiveTargets`, `ShowCache`, `Scrub`, `Shown`, `InputSide`, `DisplayClock`-Thread (≈ 300).
- **`ui.rs`** (1 500 Zeilen Code, nur 1 Test). *Pflicht, Phase A, Schritt 14 direkt nach Schritt 8.* Zerlegen in `ui/mod.rs` (`view`, `Metrics`, Helfer), `ui/toolbar.rs` (Gruppen, Geräte-Chip, 480), `ui/menus.rs` (Popup-Menüs Gerät/Klangquelle/Latenz, 180), `ui/progress.rs` (130), `ui/sidebar.rs` (Panel, Rail, 200), `ui/roll.rs` (Roll, Streifen, Hinweise, Sync-Latenz, 200), `ui/start_screen.rs` (130), `ui/keyboard.rs` (Akkordzeile, Klaviatur, 180). Reine Verschiebung, abgesichert durch die 75 App-Tests und Snapshots.

---

## 4. Migrationsplan

### 4.1 Spielregeln für jeden Schritt
1. `cargo fmt`, `cargo clippy --workspace --all-targets` ohne Warnungen, `cargo test` (ab Schritt 9: `--workspace`). **Testanzahl gleich**: 277 + 5 ignoriert, verteilt auf die Crates.
2. Snapshots vorher und nachher, Bild für Bild vergleichen (`cmp`): `cargo run -- --snap target/r/<scene>.png --scene <scene>` für `start`, `later`, `chords`, `loop`, `playing --at 2`, `keyboard`, `sync`, `no-audio`. Vorher-Bilder einmal vor Schritt 1 erzeugen. Ein Skript dafür kommt nach `scripts/snapshots.sh` (erster Commit des Schritts).
3. Ab Schritt 5 (Audio-Umbau) zusätzlich ein kurzer Prüflauf im Fenster: `MYPIANO_LIBRARY_DIR=target/pruef-library cargo run -- --song assets/midi/test.mid`, einmal Play/Pause/Loop. Nach Schritt 5, 6 und 9 einmal `--sync-test`.
4. **Ein Commit pro Schritt**, nur Verschiebungen und Umbenennungen, keine Verhaltensänderung. Wo ein Schritt Code *ändert* (G1–G4), steht das im Commit, getrennt vom Verschieben. Committet wird wie immer erst nach Rückfrage.
5. Funktionen verschieben, nicht umschreiben. Doku-Kommentare wandern mit.
6. **Phase A: selbst committen (nicht pushen)**, wenn Testanzahl gleich, `clippy`/`fmt` sauber, Snapshots bitgleich und ab Schritt 5 der Prüflauf im Fenster ok ist. Schlägt ein Check fehl: anhalten und melden, nicht improvisieren. Nach Phase A: pushen und Bericht mit Zeilenzahlen vorher/nachher; Phase B wird danach entschieden.

### 4.2 Schritte

**Phase A: Aufräumen im einen Crate** (kein Workspace, jeder Schritt ist für sich nützlich, falls wir unterwegs anhalten)

| # | Schritt | Art | Risiko |
|---|---|---|---|
| 1 | Snapshot-Skript, Referenzbilder in `target/r-before/` | Werkzeug | – |
| 2 | **`playback.rs` → `playback/`** wie in 3.2, Tests mitverschieben. Gilt `pub use` in `mod.rs`, ändert sich außerhalb nichts | verschieben | gering. `#[cfg(test)]`-Hilfsmethoden (`voice_gain`, `is_holding`, …) brauchen `pub(crate)` |
| 3 | **`main.rs` → `app/`** wie in 3.1, erst der Code (ein Commit), dann die Tests (zweiter Commit) | verschieben | mittel: viele private Felder und Hilfsfunktionen. Untermodule von `app` sehen private Felder von `State`, nur Hilfsfunktionen brauchen `pub(super)`. `ui`/`menu` importieren dann `crate::app::{State, …}` (oder Re-Export in `main.rs`) |
| 4 | **Grenzen G1, G11, G12 und library.json-Schutz:** `SidebarChoice` nach `library`, `Song::load` in die App, Test-Helfer (`TempDir`, `write_test_sf2`) an einen gemeinsamen Ort. **Schutz strukturell:** Der echte Speicherort wird nur in `main()` bestimmt (`Store::default_location()`, nicht headless) und als `Option<Store>` an `initial_state` gereicht; die `cfg!(test)`-Weiche in `default_location` entfällt. Tests bauen nie einen Store aus `default_location`, sondern immer einen Temp-Store (oder keinen). Ein Test prüft im Quelltext, dass `default_location(` nur in `fn main` aufgerufen wird | kleine Änderung | gering bis mittel: Schutz der echten Bibliothek, deshalb eigener Commit |
| 5 | **`audio.rs` teilen** in `engine/` (rein) und `adapters/{cpal_output, rustysynth}.rs`. `start_midi` und `missing_instruments` rufen die Adapter auf | verschieben | mittel: Echtzeit-Code. **Nichts im Callback umformulieren.** Prüflauf mit Ton und `--sync-test` |
| 6 | **`input.rs`, `midi_out.rs` teilen** (midir-Teile nach `adapters/midir_{in,out}.rs`), `Port` → `MidiPort` | verschieben | gering bis mittel: CoreMIDI-Watcher bleibt im Main-Thread angelegt (siehe Kommentar in `setup`). Prüflauf mit Keyboard, falls zur Hand |
| 7 | **`library.rs`, `soundfonts.rs` teilen** (JSON, SHA, Store, Dateisystem nach `adapters/`) | verschieben | mittel: Store, JSON-Kodierung und SHA-Schlüssel wandern nach `adapters/library_file.rs`; der Schutz aus Schritt 4 (Aufruf nur in `main()`, Quelltext-Test) zieht mit |
| 8 | **G2/G3 (und optional G4): `Timeline` ohne `rune::Color`**, `display_clock` teilen in `timeline.rs` (rein) und `display/` (Rune) | Code-Änderung | mittel: Glow-Farben und Feedback. Abgesichert durch die `display_clock`-Tests (umgestellt auf Stimmen statt Farben) und Snapshots `keyboard`, `playing`. Perf: `LiveTargets::show` rechnet pro Taste Stimme → Farbe (Tabellenzugriff), in Release mit `--snap --scene playing --at 30` gegen [[rune-notes]] (p50 ≈ 3,5 ms) messen |
| 14 | **`ui.rs` → `ui/`** wie in 3.3 (Pflicht; Nummer bleibt, damit Verweise stimmen) | verschieben | gering |

**Phase B: Workspace**

| # | Schritt | Art | Risiko |
|---|---|---|---|
| 9 | **Workspace anlegen, Core-Crate leer** (`crates/mypiano-core`, `lib.rs` mit `forbid(unsafe_code)`), `members` und `default-members`, `[workspace.dependencies]`. Dazu prüfen: `rune bundle`, `scripts/install.sh` (nur bauen, nicht installieren), `cargo run -- --snap` | Gerüst | gering bis mittel: `Cargo.lock` bleibt, Bundle-Metadaten bleiben im Wurzelpaket |
| 10 | **Blätter umziehen**: `theory`, `keys`, `practice`, dann `song` (mit `midly`), `bars`. In der App `pub use mypiano_core::{…}` | verschieben | gering. Test-Assets: `CARGO_MANIFEST_DIR` zeigt im Core auf `crates/mypiano-core`, also `concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/…")` oder eine Konstante `mypiano_core::test_assets` |
| 11 | **`playback`, `engine`, `input`, `midi_out` (Core-Teile) umziehen** | verschieben | mittel: `#[cfg(test)]`-Helfer (`FakeKeyboard`, `FakePort`, `InputFeed::fake`, `Voice::for_test`, `Transport::is_holding`, …) sind für App-Tests **nicht sichtbar**, weil `cfg(test)` nur im jeweils getesteten Crate gilt. Lösung: Feature `test-support` im Core (`#[cfg(any(test, feature = "test-support"))]`), die App aktiviert es nur unter `[dev-dependencies]` |
| 12 | **`library`, `soundfonts`, `timeline` (Core-Teile) umziehen, `ports.rs` anlegen** (Re-Exports `Clock`, `Synth`, `MidiPort`, `TimeSource`, `Wake`, neu `LibraryStore`, `KeyboardWatcher`). `State` hält `Option<Box<dyn LibraryStore>>` statt `Option<Store>` | verschieben + kleine Änderung | gering |
| 13 | **Doku**: [[architecture]] (Modultabelle, Leitidee 3 → „Core-Crate“), ADR `0015-ports-und-adapters.md`, [[rune-notes]] (was wir über `rune bundle` im Workspace gelernt haben), CLAUDE.md (`cargo test --workspace`, Core-Regel) | Doku | – |

Grobe Größe: Phase A drei bis vier Sitzungen, Phase B zwei. Nach Schritt 14 ist der größte Nutzen schon erreicht (lesbare Dateien, saubere Nähte). Phase B macht die Grenze danach vom Compiler prüfbar.

### 4.3 Risiken (zusammengefasst)

| Risiko | Gegenmittel |
|---|---|
| Echtzeit-Pfad verändert sich unbemerkt (Allokation, Lock im Callback) | Nur verschieben. `Engine::process` und `Transport::render` Zeile für Zeile gleich lassen, Diff mit `git diff -M --color-moved` prüfen. Ignorierte Gerätetests (`real_device_*`) einmal laufen lassen |
| Echte `library.json` wird in Tests berührt | Strukturell (Schritt 4): Speicherort nur in `main()` bestimmt und hineingereicht, Tests nur mit Temp-Store, Quelltext-Test sichert das ab. Unabhängig von `cfg!(test)`, gilt also auch, wenn Teile später im Core-Crate liegen |
| Test-Helfer im Core für App-Tests unsichtbar | Feature `test-support` (Schritt 11) |
| `rune bundle` / `install.sh` brechen | App bleibt Wurzelpaket. In Schritt 9 Bundle bauen und `Info.plist` vergleichen |
| Asset-Pfade (`CARGO_MANIFEST_DIR`) im Core falsch | Schritt 10, Tests zeigen es sofort (Datei nicht gefunden) |
| Inkrementelle Build-Zeit | eher besser: Core ändert sich selten, App-Änderungen kompilieren das Core nicht neu. Einmal vorher und nachher `cargo build` messen |
| Rune-Bump während des Umbaus | Kein Rune-Bump in Schritt 12 |
| Merge-Chaos durch große Verschiebe-Commits | Solo-Projekt auf `main`, keine parallelen Branches. Pro Schritt ein Commit, `git log --follow` bleibt nutzbar, weil Dateien als Ganzes wandern, wo es geht |
| Sichtbarkeit (`pub` überall) | `pub(crate)` im Core nur noch für Core-Interna. Was die App braucht, wird bewusst `pub`, ein Grund mehr, warum `ports.rs` die Außenseite sichtbar macht |

### 4.4 Bewusst NICHT geändert
- **Verhalten:** keine Funktion, kein Text, keine Farbe, keine Taste ändert sich. Snapshots sind bitgleich.
- **Threads und Datenwege:** UI-Thread, Audio-Callback, Display-Clock-Thread, `rtrb`-Befehle, `triple_buffer`-Anker, `Live`-Bindings bleiben, wie [[architecture]] sie beschreibt.
- **`State` bleibt in der App** (Abschnitt 4.5) und behält seine Form. Auch die 27 `pub`-Felder, die `ui` liest, bleiben vorerst.
- **Abhängigkeiten:** kein Tausch (z. B. rune-json → serde_json), kein neues Crate, keine Versionsänderung, kein Rune-Bump.
- **Kein Port „für später“** ohne zweite Implementierung, z. B. `FrameSink`, `FileSystem` oder `MenuPort`. Ein Trait kommt nur dahin, wo es heute schon einen Fake oder eine zweite Variante gibt.
- **`library.json`-Format** und Speicherort.
- **Keine `async`-Umstellung, kein Event-Bus, keine „Clean Architecture“-Schichten** (Use-Case-Klassen, DTOs). Zwei Crates reichen.
- **`tools/blank-window`, `examples/make_test_mid.rs`** bleiben, wo sie sind (`make_test_mid` braucht nur den Pfad der Assets).

### 4.5 Ausblick (nicht Schritt 12): Session ins Core
Gut die Hälfte von `State` ist Anwendungslogik ohne Rune: Song wechseln, Einstellungen merken, Loop-Regeln, Warte-Modus an oder aus, Klangquelle wählen und bei Fehlern zurückfallen. Zieht man sie als `Session` ins Core, bleibt in der App ein dünner `State { session, ui-Felder }`, und die Logik ist **ohne `rune::Runtime`** testbar (schneller, klarer). Voraussetzung: `SoundOutput` als Core-Port mit einem Core-Typ für „geladene SoundFont“ (z. B. `Arc<dyn Any + Send + Sync>` oder ein assoziierter Typ) und `persist`/Benachrichtigungen ohne `Tx` (Rückgabe „wieder wecken in t s“ statt `tx.wake_after`). Das ist ein eigener Schritt mit eigener Besprechung, sinnvoll erst, wenn Hände trennen (13) zeigt, wie viel neue Logik in `State` landet.

---

## 5. Port, Adapter, Domäne an unserem Code

**Domäne**: was myPiano *weiß*, ganz ohne Fenster, Lautsprecher oder Keyboard.
`Song` (Stimmen, Noten, Schlagraster), `ChordTimeline` (welcher Akkord wann), `Bars` (wo die Takte sind), `KeyRange`, `WaitPlan` und `Waiter` (wann die Wiedergabe auf dich wartet), `Library` (was du pro Song eingestellt hast), `Sequencer` und `Transport` (welches MIDI-Ereignis bei welchem Sample fällig ist, wie der Loop umbricht), `Timeline::frame` (welche Taste bei 1:41 leuchtet). Das alles kann man mit `cargo test` prüfen, ohne dass irgendwo ein Ton entsteht. Es ist das, was in `mypiano-core` landet.

**Port**: eine Steckdose, die der Kern selbst definiert, mit seinen eigenen Worten.
- Der Sequencer will Töne loswerden. Er kennt nur `Synth`: „hier ein `MidiEvent`, gib mir 64 Samples“. Ob dahinter rustysynth rechnet oder ein MB PRO.DX per USB spielt, weiß er nicht.
- Der `midi_out`-Sende-Thread will Bytes verschicken. Er kennt nur `MidiPort::send(bytes)`.
- Die `AudioClock` braucht „jetzt“ auf der Uhr des Audio-Streams: `TimeSource`, eine Funktion, die Sekunden liefert.
- Die App will wissen, wo der Song gerade ist, und auf Play drücken: `Clock`. `State` hält ein `Arc<dyn Clock>` und weiß nicht, ob gerade die `WallClock` (Ton lädt noch), die `AudioClock` oder im Test die `VirtualClock` dahintersteckt.
- Die App will die Bibliothek speichern: `LibraryStore::save(&Library)`, egal ob JSON-Datei oder Test-Verzeichnis.

**Adapter**: der Stecker, der eine echte Technik an eine Steckdose anschließt. Er übersetzt, entscheidet aber nichts.
- `RustySynth` passt rustysynth an `Synth` an (ca. 30 Zeilen: `note_on`, `render`).
- `MidirPort` passt einen CoreMIDI-Ausgang an `MidiPort` an (10 Zeilen).
- `cpal_output` öffnet den Stream, ruft im Callback `Engine::process` und reicht `Stream::now()` als `TimeSource` herein. Was im Puffer passiert, entscheidet die Engine im Core.
- `midir_in` hört an den Eingängen und schreibt `NoteMsg` in den `InputFeed`. Welches Gerät das Keyboard ist, entscheidet `Devices` im Core.
- `library_file` macht aus `Library` JSON und schreibt es atomar. Welche Einstellungen gelten, entscheidet `Library::open` im Core.
- Die **Rune-UI** selbst ist auch ein Adapter, nur in die andere Richtung: Klicks und Tasten werden zu Aufrufen auf `State`/`Clock`, und `Frame`s werden zu `Live`-Werten.

**Woran man erkennt, dass etwas falsch liegt:** Steht in einer Datei eine Regel *und* ein Fremd-Crate, ist sie zwei Dateien. Heute ist das z. B. `audio.rs`. Dort stehen die Regel „Befehle vor dem Rendern anwenden, Anker veröffentlichen“ und `cpal::default_host()` nebeneinander. Nach dem Umbau sagt der Compiler Nein, wenn im Core jemand `use rune::…` schreibt.

**Warum sich das für myPiano lohnt** (und nicht nur Lehrbuch ist):
1. **Schritt 13 (Hände trennen)** ist reine Domäne (Split-Punkt, neue Stimmen-IDs, `VoiceMix`, Bibliothek). Mit klarer Grenze landet er im Core und wird dort getestet, ohne Rune-Runtime.
2. **Eine dritte Klangquelle** (z. B. Audio über ein anderes Gerät oder Aufnahme) ist ein neuer Adapter für `Synth`/`SoundOutput`, die Engine bleibt unberührt. So war es schon bei 11b, nur mussten wir dafür in `audio.rs` und `main.rs` suchen.
3. **Dateien in Lesegröße.** Bei 4 600 Zeilen in `main.rs` lesen Claude Code und du jedes Mal Teile und übersehen Zusammenhänge. 300 Zeilen pro Thema lassen sich ganz lesen.
4. **Rune ist pre-release.** Ändert ein Rune-Bump eine API, betrifft das nur die App, nie die Logik.
