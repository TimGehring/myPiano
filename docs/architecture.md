# Architektur

> Stand: 18.12.2026, Schritt 1 bis 3 umgesetzt (MIDI-Import, Zeitachse, Audio). Begründungen: [[0003-zeitachse-live-bindings]] (mit Nachtrag zu Schritt 3), [[0005-soundfont]].

## Leitideen
1. **Die View wird während der Wiedergabe nicht neu gebaut.** Alles, was sich 60 bis 120 Mal pro Sekunde ändert (Roll-Position, leuchtende Tasten, Akkordname), läuft über Runes `Live<T>`-Bindings. `view()` läuft nur bei echten Zustandsänderungen: Song geladen, Spur gewählt, Play/Pause, Einstellungen.
2. **Die Audio-Ausgabe ist die Master-Clock.** Die Position im Song ergibt sich aus den tatsächlich ausgegebenen Samples. Die Grafik folgt dem Ton, nie umgekehrt.
3. **Die Logik ist frei von Rune und Audio.** `song`, `theory` und `playback::Sequencer` sind reines Rust und ohne Fenster und Soundkarte testbar.

## Threads
```
┌──────────── UI-Thread (Rune) ────────────┐        Commands (rtrb-Ringpuffer)        ┌──── Audio-Thread (cpal-Callback) ────┐
│ State, view(), Buttons, Dateidialog      │ ───────────────────────────────────────▶ │ Sequencer → rustysynth → Samples     │
│                                          │                                          │ zählt ausgegebene Samples × Tempo    │
└──────────────────────────────────────────┘                                          └──────────────┬───────────────────────┘
          ▲ Live<T>-Bindings (kein view-Rebuild)                                                     │ ClockAnchor (triple_buffer)
          │                                                                                          ▼
┌──────────────────── Display-Clock-Thread (~120 Hz, nur während Wiedergabe) ──────────────────────────────────┐
│ pos = anchor.pos + (now − anchor.wall) × anchor.speed   → setzt Roll-Offset, Tasten-Glow, Akkord-Text (Live)  │
└──────────────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

- **Commands** UI → Audio: `Play`, `Pause(pos)` (Position, die die UI beim Anhalten zeigt), `Seek(s)`, `SetSpeed(f64)`, `SetTrackGain { track, gain }`, später `NoteInput(midi)` für den Warte-Modus. Ringpuffer `rtrb` mit `(laufende Nummer, Command)`, weil echtzeitsicher (keine Locks oder Allokationen im Audio-Callback).
- **Published** Audio → Display, nach jedem Puffer über `triple_buffer` (lock-frei, ein Schreiber; die Leser-Seite teilen sich UI und Display-Clock hinter einem Mutex, der Audio-Thread lockt nie):
  `{ anchor: ClockAnchor { pos, at, speed, playing }, applied, floor, buffer_frames, latency_s, callbacks }`
  - `pos` = Song-Position des **ersten Samples** dieses Puffers (= gerenderte Samples × Tempo), `at` = wann es **zu hören** ist: `timestamp().playback` von cpal (Callback-Zeit + Gerätepuffer + Gerätelatenz + Safety-Offset).
  - **Zeitbasis ist die Uhr des Streams** (`StreamInstant`, macOS: `mach_absolute_time`), nicht `Instant`. „Jetzt“ liest die `AudioClock` über `Stream::now()` auf derselben Uhr. So ist die Latenz eingerechnet, ohne zwei Uhren ineinander umzurechnen.
  - Position: `pos + (now − at) × speed`, **ohne** Klemme auf `now ≥ at`, nach unten begrenzt durch `floor` (Position des letzten Play/Seek). `at` liegt immer um die Latenz in der Zukunft, und die ist länger als ein Puffer (14 ms gegenüber 11,6 ms gemessen). Mit Klemme stünde die Roll bis zum nächsten Puffer still.
  - `applied` = Nummer des letzten verarbeiteten Befehls. Bis der Audio-Thread einen Befehl bestätigt (≤ 1 Puffer), gilt auf der UI-Seite ein **vorhergesagter** Anker, der an der gerade sichtbaren Position ansetzt. Sonst zeigte z. B. der Play-Button direkt nach dem Klick noch den alten Zustand.
  - **Pause:** Die UI friert an der sichtbaren Position ein und schickt sie mit (`Pause(pos)`). Der Audio-Thread lässt die Noten los und setzt den Sequencer dorthin zurück (`Sequencer::set_position`); er war dem Gehörten um Latenz + Puffer voraus. So springt die Roll beim Anhalten nicht.
- **Warum extrapolieren?** Ein Audio-Puffer dauert etwa 5 bis 12 ms. Würde die Roll nur pro Puffer springen, ruckelt sie bei 120 Hz. Die Display-Clock rechnet zwischen den Ankern linear weiter.
- **Zero work at rest:** Bei Pause schläft die Display-Clock, und Rune zeichnet nichts. Der Audio-Stream läuft weiter (rendert Stille und Ausklang).
- **Start:** Die App startet sofort mit der `WallClock` hinter einer `SwitchClock` und zeigt „Lädt Klänge…“. `setup` startet `rune::task::spawn_reply`: SoundFont suchen und laden, Stream öffnen. Ist es fertig, erzwingt der Waker einen Frame, `poll` holt das Ergebnis ab, und `SwitchClock::switch_to` wechselt an derselben Position (mit Tempo und Play/Pause) auf die `AudioClock`.
- **Ohne Ton:** keine SoundFont, kein Gerät oder Stream-Fehler → es bleibt bei der `WallClock`, mit dem Grund als Hinweis über der Roll (`State::audio_notice`). Headless (Snapshots, Tests) → immer `VirtualClock`, nie Audio.

### Audio-Callback (`audio::Engine::process`)
1. Alle Befehle aus `rtrb` holen und auf den `Transport` anwenden.
2. Anker merken (Position vor dem Rendern, `at` = playback-Zeitstempel).
3. In Häppchen zu 64 Frames: `Sequencer::advance(64 / sample_rate × speed)` → MIDI-Events an rustysynth, dann 64 Frames rendern. Events liegen also auf 1,3–1,5 ms genau (rustysynth rendert ohnehin in 64er-Blöcken).
4. In den interleaved cpal-Puffer schreiben (Mono: Mittelwert, > 2 Kanäle: Rest still), `Published` schreiben.

Echtzeitsicher: Puffer (`MAX_FRAMES` = 4096) und alle Sequencer-Daten sind vorab angelegt; `rustysynth::render`/`note_on`/`reset` allokieren nicht; kein Lock, kein `println`.

### Tempo
Das Tempo wirkt nur auf `song_dt` im Sequencer. rustysynth spielt die Noten in normaler Tonhöhe neu, also ändert sich nur das Song-Tempo, nicht die Tonhöhe.

### Sequencer (`playback::Sequencer`, rein)
- Noten kommen aus den **gepaarten** `Song::notes` (nicht aus den rohen NoteOn/Off), damit genau das klingt, was die Roll zeigt. Dazu `Song::controls` (Program Change, Control Change 0–119, Pitch Bend). Kanal 10 (Index 9) bleibt Kanal 9: rustysynth nimmt dort automatisch das Drum-Kit.
- Reihenfolge bei gleicher Zeit: Controls → NoteOff → NoteOn (Instrument vor Note, Neuanschlag derselben Taste).
- `seek(pos)`: `Reset` (alle Stimmen aus, Kanäle auf Grundzustand), alle Controls vor `pos` nachspielen, Noten mit `start < pos < end` **neu anschlagen**. NoteOff nur für Noten, die wirklich klingen.
- Pause lässt klingende Noten los und übernimmt die Position der UI, Play schlägt die gehaltenen wieder an (intern ein Seek an die aktuelle Position, der auch Instrumente und Regler wiederherstellt).
- Spur-Gains skalieren die Velocity neuer Noten; Gain 0 lässt die klingenden Noten der Spur sofort los.

## Rendering
### Notenrolle
- Eine **Ebene mit allen Noten in Song-Koordinaten**: `y = −(start + dauer) × px_pro_s`, `x` nach Taste. Sie wird einmal beim Laden oder bei Änderung der Spurwahl oder des Zooms gebaut.
- Die Ebene sitzt in einem **geclippten Viewport** (`.clip_soft(0.0)`) und bekommt `.live_offset(&roll_offset)` mit `roll_offset = [0, pos × px_pro_s]`.
- **Das Tempo ändert keine Geometrie.** Die Roll ist in Song-Sekunden angelegt, das Tempo bestimmt nur, wie schnell `pos` wächst. Die Tonhöhe bleibt gleich, weil der Synth die Noten neu spielt. Das ist ein Vorteil von MIDI gegenüber Audio.
- **Risiko:** sehr dichte Songs mit Tausenden Noten-Elementen. Erst messen. Gegenmittel: Noten in Abschnitte von etwa 10 s teilen (`memo` pro Abschnitt) oder nur sichtbare Abschnitte mounten.

### Klaviatur
- Jede Taste hat eine Glow-Ebene mit `.live_opacity(&key_glow[i])` (`Live<f32>`). Die Display-Clock setzt sie nur, wenn sich der Wert ändert. Optional `.smooth(Spring)` für weiches Ausklingen.

### Akkordname
- `LiveText`, wird von der Display-Clock gesetzt, wenn sich die Menge der klingenden Noten ändert.

## Module
| Modul | Inhalt | Abhängigkeiten |
|---|---|---|
| `song` | `Song { tracks, notes, controls, duration_s }`, `Track { name, note_count }` (nur Spuren mit Noten), `Note { midi, start_s, duration_s, velocity, track, channel }`, `ControlEvent { time_s, channel, kind }` (Program, Controller, PitchBend), MIDI-Import inkl. Tempo-Map (Ticks → Sekunden), Paarung siehe [[0004-noten-paarung]], `Song::click_track` für `--sync-test` | `midly` |
| `theory` | Notennamen (deutsch, H), Akkorderkennung aus Tonhöhenmenge | – |
| `keys` | `KeyRange` (aus dem Tonumfang, auf Oktaven gerundet, max. A0–C8), `KeyLayout` (Tastenbreite aus Fensterbreite), Notennamen | – |
| `playback` | **`Clock`-Trait** (`position`, `is_playing`, `play/pause/seek/set_speed`, alles `&self`), `ClockAnchor`, `WallClock` (ohne Ton), `VirtualClock` (headless/Tests), `SwitchClock` (Wall → Audio zur Laufzeit), `MidiEvent`, **`Sequencer`**, `Command`, `Synth`-Trait, **`Transport`** (Sequencer + Play/Pause + Tempo, `apply(Command)`, `render(frames)`); alles rein und ohne Soundkarte testbar | – |
| `audio` | `Engine` (Inhalt des Callbacks, generisch über `Synth`, testbar mit Fake-Synth), `RustySynth`, **`AudioClock`** (Clock-Implementierung: Befehle senden, Anker lesen, Vorhersage), `Published`, `find_soundfont`, `start` (SoundFont laden, Standardgerät, f32-Stream) | `cpal`, `rustysynth`, `rtrb`, `triple_buffer` |
| `display_clock` | `Timeline` + reine Funktion `Timeline::frame(pos) -> Frame` (Roll-Offset, Glow pro Taste, Sekunden), `LiveTargets::show`, Thread `DisplayClock` (~120 Hz, `park` bei Pause, `wake()` nach jeder Clock-Änderung) | `rune::Live` |
| `ui` | `controls`, `note_roll` (Farbe pro Spur aus fester Palette `TRACK_COLORS`, Notenname weiß oder dunkel je nach Kontrast), `keyboard`, Audio-Hinweis (später `track_picker`); nur Aufbau, keine Logik | `rune`, `rune-kit` |

## Headless & Tests
- Rune ruft `poll(state, t, tx)` mit **virtueller Zeit** auf, wenn headless gerendert wird (`--snap … --at 2`). Headless (`rune::is_headless()`) nutzt der State einen `VirtualClock`, `poll` setzt dessen Zeit auf `t` und ruft dieselbe reine Funktion wie der Thread. So bleiben Snapshots und Tests deterministisch. Im Fenster gibt `poll` immer `false` zurück.
- `Clock` als Trait: `AudioClock` (mit Ton), `WallClock` (ohne Ton) und `VirtualClock` (Tests, Snapshots). `WallClock` und `VirtualClock` sind derselbe `ClockAnchor` mit anderer Zeitquelle. Die `AudioClock` wird mit Fake-Uhr und Fake-Synth getestet (`audio::tests`), ohne Soundkarte.
- Scenes: `later` (pausiert bei 2 s), `playing` (spielt ab 0), `slow` (50 %), `no-audio` (Hinweis ohne SoundFont). Anderer Song: `--song PFAD`. Beispiel: `cargo run -- --snap target/b.png --scene playing --at 30 --song "assets/midi/….mid"`.
- Mit echter SoundFont/Gerät (ignorierte Tests): `MYPIANO_SOUNDFONT=… cargo test -- --ignored --nocapture` rendert offline (`real_soundfont_makes_sound`) und misst die AudioClock am echten Gerät, **stumm** (leerer Song, `real_device_clock_runs_in_real_time`).
- **Sync hören:** `cargo run -- --sync-test [--soundfont PFAD]` spielt statt des Songs einen Klick pro Sekunde (Woodblock, jeder vierte höher) und druckt jede Sekunde Puffergröße und Latenz. Klick und Aufleuchten der Taste müssen zusammenfallen.
- Test `playback_does_not_rebuild_the_view` zählt `view()`-Aufrufe während 2 s Wiedergabe: müssen 0 sein.
- Noten außerhalb von A0–C8 haben keine Taste und werden (mit Log-Zeile) nicht gezeichnet; alle anderen liegen im Bereich, weil er aus den Noten folgt.

## Offene Punkte
- Ob die Display-Clock ein eigener Thread bleibt oder an Runes Frame-Takt hängen kann (`App::on_frame_drawn`). Eigener Thread umgesetzt; Rendering-Messung siehe [[rune-notes]] (kein `memo` nötig).
- ~~SoundFont: Auswahl und Lizenz~~ → [[0005-soundfont]]. Offen: fürs App-Bundle mitliefern oder beim ersten Start laden.
- Die SoundFont lädt im Hintergrund, der Song noch in `init` (schnell). Für den Dateidialog (Song wechseln): Ein neuer Sequencer geht per Command an den Audio-Thread, und der alte darf **nicht** im Callback freigegeben werden (zurückschicken und im UI-Thread droppen).
- Gerätewechsel (Kopfhörer ab/an): cpal folgt beim Standardgerät selbst, die Latenz wird pro Callback neu gemeldet. Fällt der Stream ganz aus (Fehler-Callback), bleibt die Uhr stehen; dann auf `WallClock` umschalten und Hinweis zeigen (noch nicht umgesetzt).
- Tasten-Glow ist noch einfarbig; mit Spurwahl (Schritt 4) in Spurfarbe (`live_fill`).
- Spuren automatisch in Melodie/Begleitung aufteilen (Spurname, Kanal, mittlere Tonhöhe). Viele Dateien haben keine Spurnamen (z. B. Bohemian Rhapsody: 13 Spuren, alle ohne Namen), dann helfen Instrument (Program Change) und Kanal. Schlagzeug (Kanal 10) gehört nicht auf die Klaviatur.
- Format-0-Dateien haben alle Kanäle in einer Spur: für die Spurwahl nach Kanal aufteilen.
