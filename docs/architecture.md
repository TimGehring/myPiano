# Architektur

> Stand: 18.12.2026, Schritt 1 und 2 umgesetzt, Schritt 3 (Audio) geplant. Begründungen: [[0003-zeitachse-live-bindings]].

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

- **Commands** UI → Audio: `Play`, `Pause`, `Seek(s)`, `SetSpeed(f32)`, `SetTrackGain(track, gain)`, später `NoteInput(midi)` für den Warte-Modus. Ringpuffer `rtrb`, weil echtzeitsicher (keine Locks oder Allokationen im Audio-Callback).
- **ClockAnchor** Audio → Display: `{ song_pos_s: f64, wall_time, speed: f32, playing: bool }`, nach jedem Audio-Puffer veröffentlicht über `triple_buffer` (lock-frei, ein Schreiber, ein Leser).
- **Warum extrapolieren?** Ein Audio-Puffer dauert etwa 5 bis 10 ms. Würde die Roll nur pro Puffer springen, ruckelt sie bei 120 Hz. Die Display-Clock rechnet zwischen den Ankern linear weiter.
- **Zero work at rest:** Bei Pause schläft die Display-Clock, und Rune zeichnet nichts.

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
| `song` | `Song { tracks, notes, duration_s }`, `Track { name, note_count }` (nur Spuren mit Noten), `Note { midi, start_s, duration_s, velocity, track }`, MIDI-Import inkl. Tempo-Map (Ticks → Sekunden), Paarung siehe [[0004-noten-paarung]] | `midly` |
| `theory` | Notennamen (deutsch, H), Akkorderkennung aus Tonhöhenmenge | – |
| `keys` | `KeyRange` (aus dem Tonumfang, auf Oktaven gerundet, max. A0–C8), `KeyLayout` (Tastenbreite aus Fensterbreite), Notennamen | – |
| `playback` | **`Clock`-Trait** (`position`, `is_playing`, `play/pause/seek/set_speed`, alles `&self`), `ClockAnchor` (rein), `WallClock` (Instant, bis Schritt 3), `VirtualClock` (headless/Tests); später `Command`, **`Sequencer`**, `AudioClock` | – |
| `audio` | cpal-Stream + rustysynth, verbindet Sequencer mit der Soundkarte, veröffentlicht Anker | `cpal`, `rustysynth`, `rtrb`, `triple_buffer` |
| `display_clock` | `Timeline` + reine Funktion `Timeline::frame(pos) -> Frame` (Roll-Offset, Glow pro Taste, Sekunden), `LiveTargets::show`, Thread `DisplayClock` (~120 Hz, `park` bei Pause, `wake()` nach jeder Clock-Änderung) | `rune::Live` |
| `ui` | `controls`, `note_roll`, `keyboard` (später `track_picker`); nur Aufbau, keine Logik | `rune`, `rune-kit` |

## Headless & Tests
- Rune ruft `poll(state, t, tx)` mit **virtueller Zeit** auf, wenn headless gerendert wird (`--snap … --at 2`). Headless (`rune::is_headless()`) nutzt der State einen `VirtualClock`, `poll` setzt dessen Zeit auf `t` und ruft dieselbe reine Funktion wie der Thread. So bleiben Snapshots und Tests deterministisch. Im Fenster gibt `poll` immer `false` zurück.
- `Clock` als Trait: `WallClock` (jetzt), `AudioClock` (Schritt 3) und `VirtualClock` (Tests, Snapshots). `WallClock` und `VirtualClock` sind derselbe `ClockAnchor` mit anderer Zeitquelle.
- Scenes: `later` (pausiert bei 2 s), `playing` (spielt ab 0), `slow` (50 %). Anderer Song: `--song PFAD`. Beispiel: `cargo run -- --snap target/b.png --scene playing --at 30 --song "assets/midi/….mid"`.
- Test `playback_does_not_rebuild_the_view` zählt `view()`-Aufrufe während 2 s Wiedergabe: müssen 0 sein.
- Noten außerhalb von A0–C8 haben keine Taste und werden (mit Log-Zeile) nicht gezeichnet; alle anderen liegen im Bereich, weil er aus den Noten folgt.

## Offene Punkte
- Ob die Display-Clock ein eigener Thread bleibt oder an Runes Frame-Takt hängen kann (`App::on_frame_drawn`). Eigener Thread umgesetzt; Rendering-Messung siehe [[rune-notes]] (kein `memo` nötig).
- SoundFont: Auswahl und Lizenz, gebündelt oder per Dateidialog
- Spuren automatisch in Melodie/Begleitung aufteilen (Spurname, Kanal, mittlere Tonhöhe). Viele Dateien haben keine Spurnamen (z. B. Bohemian Rhapsody: 13 Spuren, alle ohne Namen), dann helfen Instrument (Program Change) und Kanal. Schlagzeug (Kanal 10) gehört nicht auf die Klaviatur.
- Format-0-Dateien haben alle Kanäle in einer Spur: für die Spurwahl nach Kanal aufteilen.
