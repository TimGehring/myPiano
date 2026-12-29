# Architektur

> Stand: 20.12.2026, Schritt 1 bis 15, 16 Teil 1 und 2 und 17 (Messpunkte, Rune `98390fe`, Roll-Ausschnitt, 60 Hz, Ruhe-CPU, `virtual_items`) und 18 (Trennpunkt pro Abschnitt) sowie 19 Teil 1 (Windows-Port ohne Windows-Rechner) und 20 Teil 1 (iPad: Analyse und Simulator) umgesetzt (MIDI-Import, Zeitachse, Audio, Spurwahl, Notennamen & Akkorde, Fortschrittsleiste & Loop, UI/UX-Pass, App-Bundle, Auswahl pro Song & zuletzt geöffnet, MIDI-Keyboard & Warte-Modus, SoundFont-Auswahl, externes MIDI-Gerät als Klangquelle, Architektur-Refactoring, Hände trennen, Erklären & Orientierung, Übe-Hilfen, Lautstärke pro Stimme & Akkord-Markierungen, Tonart & Schreibweise, App-Icon). Begründungen: [[0003-zeitachse-live-bindings]] (mit Nachtrag zu Schritt 3), [[0005-soundfont]], [[0006-stimmen-spurwahl]], [[0007-akkorderkennung]], [[0008-loop-und-fortschrittsleiste]], [[0009-ui-tokens-und-responsive]], [[0010-app-bundle]], [[0011-bibliothek-pro-song]], [[0012-midi-keyboard-und-warte-modus]], [[0013-externes-midi-geraet-als-klangquelle]], [[0014-soundfont-auswahl]], [[0015-ports-und-adapters]], [[0016-haende-trennen]], [[0017-tooltips-und-tastenkuerzel]], [[0018-vorzaehler-und-tempo-steigern]], [[0019-lautstaerke-und-akkord-markierungen]], [[0020-tonart-und-schreibweise]], [[0022-trennpunkt-pro-abschnitt]], [[0023-windows-port]], [[0024-ipad-port]]. Design: [[ui-redesign]].

## Leitideen
1. **Die View wird während der Wiedergabe nicht pro Frame neu gebaut.** Alles, was sich 60 bis 120 Mal pro Sekunde ändert (Roll-Position, leuchtende Tasten, Akkordname), läuft über Runes `Live<T>`-Bindings. `view()` läuft nur bei echten Zustandsänderungen: Song geladen, Spur gewählt, Play/Pause, Einstellungen, nie beim Abspielen, auch nicht, wenn die Roll ihren Ausschnitt wechselt (das macht Rune über `El::virtual_items`, siehe *Notenrolle*).
2. **Die Audio-Ausgabe ist die Master-Clock.** Die Position im Song ergibt sich aus den tatsächlich ausgegebenen Samples. Die Grafik folgt dem Ton, nie umgekehrt.
3. **Die Logik ist frei von Rune und Audio, und der Compiler prüft das.** Domäne, Wiedergabe, Engine und Übungslogik liegen im Crate `crates/mypiano-core` (nur `std`, `midly`, `rtrb`, `triple_buffer`) und sind ohne Fenster und Soundkarte testbar. Die App (Wurzelpaket) bindet Rune, cpal, midir und Dateien über Ports an ([[0015-ports-und-adapters]]).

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

- **Commands** UI → Audio: `Play`, `Pause(pos)` (Position, die die UI beim Anhalten zeigt), `Seek(s)`, `SetSpeed(f64)`, `SetVoiceGain { voice, gain }` (siehe *Stimmen & Spurwahl*), `SetOutputGain(f32)` (Lautstärke-Ausgleich der SoundFont, nur für `engine::Master`, ändert den Anker nicht, siehe *Klangquelle*), `SetLoop { span, shown }` (siehe *Fortschrittsleiste & Loop*), `NoteInput { key, velocity, sound }` (siehe *MIDI-Keyboard & Warte-Modus*). Ringpuffer `rtrb` mit `(laufende Nummer, Command)`, weil echtzeitsicher (keine Locks oder Allokationen im Audio-Callback).
- **Published** Audio → Display, nach jedem Puffer über `triple_buffer` (lock-frei, ein Schreiber; die Leser-Seite teilen sich UI und Display-Clock hinter einem Mutex, der Audio-Thread lockt nie):
  `{ anchor: ClockAnchor { pos, at, speed, playing, looping, until }, applied, floor, buffer_frames, latency_s, callbacks }`
  - `pos` = Song-Position des **ersten Samples** dieses Puffers (= gerenderte Samples × Tempo), `at` = wann es **zu hören** ist: `timestamp().playback` von cpal (Callback-Zeit + Gerätepuffer + Gerätelatenz + Safety-Offset).
  - **Zeitbasis ist die Uhr des Streams** (`StreamInstant`, macOS: `mach_absolute_time`), nicht `Instant`. „Jetzt“ liest die `AudioClock` über `Stream::now()` auf derselben Uhr. So ist die Latenz eingerechnet, ohne zwei Uhren ineinander umzurechnen.
  - Position: `pos + (now − at) × speed`, **ohne** Klemme auf `now ≥ at`, nach unten begrenzt durch `floor` (Position des letzten Play/Seek). `at` liegt immer um die Latenz in der Zukunft, und die ist länger als ein Puffer (14 ms gegenüber 11,6 ms gemessen). Mit Klemme stünde die Roll bis zum nächsten Puffer still.
  - `applied` = Nummer des letzten verarbeiteten Befehls. Bis der Audio-Thread einen Befehl bestätigt (≤ 1 Puffer), gilt auf der UI-Seite ein **vorhergesagter** Anker, der an der gerade sichtbaren Position ansetzt. Sonst zeigte z. B. der Play-Button direkt nach dem Klick noch den alten Zustand.
  - **Pause:** Die UI friert an der sichtbaren Position ein und schickt sie mit (`Pause(pos)`). Der Audio-Thread lässt die Noten los und setzt den Sequencer dorthin zurück (`Sequencer::set_position`); er war dem Gehörten um Latenz + Puffer voraus. So springt die Roll beim Anhalten nicht.
- **Warum extrapolieren?** Ein Audio-Puffer dauert etwa 5 bis 12 ms. Würde die Roll nur pro Puffer springen, ruckelt sie bei 120 Hz. Die Display-Clock rechnet zwischen den Ankern linear weiter.
- **Zero work at rest:** Bei Pause schläft die Display-Clock, und Rune zeichnet nichts. Der Audio-Stream läuft weiter und rendert den Ausklang; ist der 0,5 s lang verklungen (unter −100 dB) und kam kein Befehl, rendert die Engine die Synths nicht mehr und schreibt Nullen (Stille-Wächter `Quiet` in `engine::callback`, Schritt 17). Der nächste Befehl bzw. Anschlag weckt sie im selben Puffer.
- **Start:** Die App startet sofort mit der `WallClock` hinter einer `SwitchClock` und zeigt „Lädt Klänge…“. `setup` startet `rune::task::spawn_reply`: SoundFont suchen und laden, Stream öffnen. Ist es fertig, erzwingt der Waker einen Frame, `poll` holt das Ergebnis ab, und `SwitchClock::switch_to` wechselt an derselben Position (mit Tempo und Play/Pause) auf die `AudioClock`.
- **Ohne Ton:** keine SoundFont, kein Gerät oder Stream-Fehler → es bleibt bei der `WallClock`, mit dem Grund als Hinweis über der Roll (`State::audio_notice`). Headless (Snapshots, Tests) → immer `VirtualClock`, nie Audio.

### Audio-Callback (`engine::Engine::process`)
1. Alle Befehle aus `rtrb` holen und auf den `Transport` anwenden.
2. Anker merken (Position vor dem Rendern, `at` = playback-Zeitstempel).
3. In Häppchen zu 64 Frames: `Sequencer::advance(64 / sample_rate × speed)` → MIDI-Events an rustysynth, dann 64 Frames rendern. Events liegen also auf 1,3–1,5 ms genau (rustysynth rendert ohnehin in 64er-Blöcken).
4. Song- und Live-Synth summieren, dann die **Master-Stufe** (`engine::Master`, nur beim eingebauten Klang, `Engine::with_master`): Gain des Lautstärke-Ausgleichs (gilt beim Start sofort, `SetOutputGain` gleitet in 50 ms), dann weicher Clipper, bis −2 dBFS bitgleich, darüber tanh-Knie bis höchstens 1,0, nicht endliche Samples → 0 ([[0028-limiter-und-lautstaerke-ausgleich]], [[loudness]]). Der stille Stream für einen MIDI-Ausgang hat keine.
5. In den interleaved cpal-Puffer schreiben (Mono: Mittelwert, > 2 Kanäle: Rest still), `Published` schreiben.
6. **Stille-Wächter** (`Quiet`, je Song- und Live-Synth): Nach dem Rendern zählt die Engine Stille (alle Samples < 10⁻⁵). Im Stand (Song-Synth) bzw. immer (Live-Synth) wird ein Synth nach 0,5 s Stille ohne Befehl nicht mehr gerendert, die Häppchen bleiben Nullen. Jeder Befehl weckt den Song-Synth, ein `NoteInput` den Live-Synth. Während der Wiedergabe schläft der Song-Synth nie. Im Stand rückt `Transport::render` nichts vor, das Auslassen ändert also nur den (unhörbaren) Synth-Zustand.

Echtzeitsicher: Puffer (`MAX_FRAMES` = 4096) und alle Sequencer-Daten sind vorab angelegt; `rustysynth::render`/`note_on`/`reset` allokieren nicht; kein Lock, kein `println`.

### Tempo
Das Tempo wirkt nur auf `song_dt` im Sequencer. rustysynth spielt die Noten in normaler Tonhöhe neu, also ändert sich nur das Song-Tempo, nicht die Tonhöhe.

### Sequencer (`playback::Sequencer`, rein)
- Noten kommen aus den **gepaarten** `Song::notes` (nicht aus den rohen NoteOn/Off), damit genau das klingt, was die Roll zeigt. Dazu `Song::controls` (Program Change, Control Change 0–119, Pitch Bend). Kanal 10 (Index 9) bleibt Kanal 9: rustysynth nimmt dort automatisch das Drum-Kit.
- Reihenfolge bei gleicher Zeit: Controls → NoteOff → NoteOn (Instrument vor Note, Neuanschlag derselben Taste).
- `seek(pos)`: `Reset` (alle Stimmen aus, Kanäle auf Grundzustand), alle Controls vor `pos` nachspielen, Noten mit `start < pos < end` **neu anschlagen**. NoteOff nur für Noten, die wirklich klingen.
- Pause lässt klingende Noten los und übernimmt die Position der UI, Play schlägt die gehaltenen wieder an (intern ein Seek an die aktuelle Position, der auch Instrumente und Regler wiederherstellt).
- Seek im Stand (`Sequencer::seek_silent`): Zustand wie an der Position, aber nichts anschlagen (vorher: an und sofort wieder los, ein kurzer Ton am MIDI-Gerät).
- Gains pro Stimme skalieren die Velocity neuer Noten; Gain 0 lässt die klingenden Noten der Stimme sofort los.

## Stimmen & Spurwahl
Begründung und Alternativen: [[0006-stimmen-spurwahl]].

### Stimmen statt Spuren
- **Stimme = (Spur, MIDI-Kanal).** Der Import (`song`) teilt jede Spur nach Kanal auf. Format-0-Dateien (alle Kanäle in einer Spur) zerfallen so automatisch in ihre Instrumente. Kanal 10 (Index 9) ist Schlagzeug und immer eine eigene Stimme.
- `Song::voices` ersetzt `Song::tracks`, `Note::voice` ersetzt `Note::track`. Nur Stimmen mit Noten zählen. Reihenfolge: nach Spur, innerhalb der Spur nach Kanal.
- `Voice { track, channel, name, program, note_count, mean_pitch }`. `program` = erster Program Change des Kanals in dieser Spur, sonst der erste des Kanals in der ganzen Datei, sonst `None`.
- **Name:** Spurname, sonst deutscher GM-Instrumentname aus `program`, sonst „Stimme N“ (N = Position in der Liste, ab 1). Schlagzeug ohne Spurnamen heißt „Schlagzeug“.
  - Zerfällt eine Spur in mehrere Stimmen, passt ihr Spurname auf keine davon allein (in Format 0 ist er meist der Songtitel). Dann gilt der Instrumentname.
  - Doppelte Namen werden durchnummeriert: „Klavier“, „Klavier 2“.

### Auswahl pro Stimme (`song::VoiceMix`)
- Zwei Schalter: **sichtbar** (Notenrolle und Tasten-Glow) und **hörbar** (Gain 0 oder 1).
- **Vorschlag beim Laden** (`song::suggest_mix`, reine Funktion):
  - Klavier (GM-Programm 0–7, nicht Kanal 10): sichtbar und hörbar.
  - Andere Stimmen: hörbar, nicht sichtbar.
  - Schlagzeug: weder sichtbar noch hörbar.
  - Gibt es kein Klavier: Die **Melodiestimme** wird sichtbar. Das ist die Stimme mit der höchsten mittleren Tonhöhe ohne Schlagzeug (bei Gleichstand die mit mehr Noten).
  - Ohne Program Change ist das Instrument unbekannt und zählt nicht als Klavier (auch wenn der Synth dann laut GM Klavier spielt).
- **Presets** (`song::Preset`, ebenfalls rein):
  - **Nur Klavier:** Klavierstimmen sichtbar und hörbar, alles andere aus. Ohne Klavier: die Melodiestimme.
  - **Melodie:** Melodiestimme sichtbar und hörbar, die übrigen Stimmen hörbar und unsichtbar, Schlagzeug aus.
  - **Alles:** alle Stimmen hörbar, alle außer Schlagzeug sichtbar. Schlagzeug-Noten sind keine Klaviertasten.
- **Tastenbereich** aus den Noten der **sichtbaren** Stimmen (wie bisher auf Oktaven gerundet, A0–C8). Ist nichts sichtbar: C4–H5.

### Wirkung eines Schalters
- **Hörbar:** `Clock::set_voice_gain(voice, gain)` schickt `Command::SetVoiceGain { voice, gain }` an den Audio-Thread. Gain 0 lässt klingende Noten der Stimme sofort los. Der Befehl ändert den Anker nicht und zählt deshalb nicht in die Bestätigung (`applied`/`sent`): Die Roll läuft ohne Vorhersage-Umweg weiter. Ohne Ton (Wanduhr, virtuelle Uhr) tut er nichts. Wechselt die Uhr zur `AudioClock`, schickt `State` die aktuellen Gains hinterher.
- **Sichtbar:** baut `notes` (Roll), `Timeline` und `LiveTargets` neu, die View läuft einmal neu. Die Uhr bleibt unberührt, also bleibt auch die Position. Die neuen Live-Werte werden sofort für die aktuelle Position gesetzt, bevor die View sie bindet, damit die Roll nicht einen Frame bei 0 steht. Der Display-Clock-Thread bekommt Timeline und Ziele über `DisplayClock::show` (geteilter Slot hinter einem Mutex, pro Tick einmal ein `Arc` geklont). Er läuft dabei weiter.
- **Kosten:** Ein Schalter baut die View einmal neu: gemessen 3–6 ms für den Frame mit Rebuild (Bohemian Rhapsody, bis 4810 sichtbare Noten, Release), der nächste Frame 1–2 ms. Das liegt unter dem 120-Hz-Budget, die Wiedergabe stockt nicht.
- **Tasten-Glow** leuchtet in der Farbe der Stimme (`live_fill` pro Taste). Klingen zwei Stimmen auf derselben Taste, gewinnt die später angeschlagene.

### Song öffnen
- Button „Öffnen…“ (`Tx::open_files`, Filter `.mid`/`.midi`) und Drag-and-drop aufs Fenster (`on_drop_files` + `accepts_extensions(["mid", "midi"])`). Bei mehreren Dateien gilt die erste. `--song PFAD` bleibt.
- Im App-Bundle zusätzlich Finder „Öffnen mit“, Doppelklick, Datei aufs Dock-Symbol (`App::on_open_files` → `on_open_files`: erste `.mid`/`.midi`, siehe [[0010-app-bundle]]). Läuft die App schon, lädt sie den Song im offenen Fenster. Beim Start kommt die Datei vor `setup`: `replace_song` startet das Laden des Tons nur, wenn `State::wake` schon gesetzt ist, sonst übernimmt `setup`.
- Ohne `--song` und ohne Datei: Startbildschirm mit den zuletzt geöffneten Songs (siehe *Bibliothek*). Headless (Snapshots) ohne `--song`: `assets/midi/test.mid`.
- Neuer Song: Wiedergabe stoppt, gespeicherte Einstellungen des Songs (Stimmen, Tempo, Loop, Position), sonst Position 0, Vorschlag, Tempo bleibt.
- **Audio:** Der Sequencer gehört zum Stream. Für einen neuen Song startet `State` einen neuen Stream mit neuem `Sequencer` und der **schon geladenen SoundFont** (`Arc<SoundFont>`, wird nicht neu gelesen), im Hintergrund wie beim Start (`spawn_reply`). Bis er läuft, gilt wieder die stumme `WallClock` (sonst spielte Play den alten Song). Die alte `AudioClock` und damit der alte Stream samt Engine werden in einem eigenen Thread freigegeben (`drop_clock`, sofort, ohne Ausklang; der Abbau des Streams dauert ~40–50 ms und hielt vorher den UI-Thread auf), nie im Callback. Ein noch laufendes Laden für den vorigen Song wird verworfen.
- Datei nicht lesbar: Hinweis über der Roll, der alte Song bleibt.

## Hände trennen
Begründung und Alternativen: [[0016-haende-trennen]], Bericht zu den echten Dateien: [[haende-trennen-bericht]]. Alles Fachliche im Kern (`hands`), die App zeigt nur an.

### Modell
- `Hand { Right, Left }` (`letter()` „R“/„L“). `Voice::hand: Option<Hand>`. Hände sind **eigene Stimmen** mit gleicher Spur und gleichem Kanal, rechts vor links an der Stelle der Klavierstimme.
- `Song::hands: Option<Hands { source, right, left }>` (Indizes in `voices`), `HandSource = Tracks | Auto | Split(key)`.
- Gilt für alles, was pro Stimme arbeitet, ohne Sonderfall: Sehen/Hören (`VoiceMix`), Gains im Sequencer (beide Hände teilen den MIDI-Kanal, der Gain wirkt pro Stimme), Warte-Plan, Bibliothek (`VoiceId { track, channel, hand }`), MIDI-Ausgang (`device_song` gibt der zweiten Hand einen freien Kanal und fächert die Regler auf).

### Quellen (`hands::separate`, beim Import)
1. **Spuren mit Hand-Namen** → `Tracks`. Nur Spurnamen (Spur mit genau einer Stimme), klein, Punkte entfernt, in Wörter zerlegt. Rechts: `right`, `rechts`, `rechte`, `rh`, `treble`, `upper`, `droite`; links: `left`, `links`, `linke`, `lh`, `lower`, `gauche`. Es braucht genau eine rechte und eine linke Stimme. Sonst zwei Klavierstimmen, deren Namen sich nur in einer Endziffer 1/2 unterscheiden („Piano 1“, „Piano 2“): die mit höherer mittlerer Tonhöhe ist rechts.
2. **Genau eine Klavierstimme** (`Voice::is_piano`) → `Auto`: Die Stimme wird in zwei geteilt (Name „… · rechts“ / „… · links“), Zuordnung per `split_auto`.
3. Sonst keine Hände (`Song::hands = None`, kein Übemodus).

### Automatische Trennung (`hands::split_auto(notes) -> Vec<Hand>`, rein)
- Anschlag-Gruppen wie im Warte-Modus (Beginne < `CHORD_S` = 50 ms nach dem ersten), in der Gruppe nach Tonhöhe sortiert.
- Startpositionen: 25.- und 75.-Perzentil der Tonhöhen der Stimme (mindestens 7 Halbtöne auseinander).
- Pro Gruppe jede Teilung k = 0…n (untere k Töne links, Rest rechts) bewerten, **mit Vorausschau um eine Gruppe** (Kosten der Teilung + beste Teilung der nächsten Gruppe im Zustand danach), die billigste nehmen (Gleichstand: die nächste an „unter C4 links“):
  - Weg: |Mittel der neuen Töne − letzte Position der Hand| (Gedächtnis).
  - Spannweite der **neuen** Töne einer Hand über `REACH` = 14 Halbtöne: 10 pro Halbton; mehr als `FINGERS` = 5 neue Töne: 10 pro Ton.
  - Passt es erst mit den noch gehaltenen Tönen der Hand nicht mehr (Spannweite oder Fingerzahl): Loslassen, fest 8. Gehalten heißt: klingt noch ≥ 20 ms und wurde vor höchstens `HELD_MAX_S` = 1 s angeschlagen. Längere Notendauern sind in MIDI-Dateien meist Pedal; ohne diese Grenze schob eine 4,8 s lange Bass-Oktave die folgenden Töne der linken Hand nach rechts.
  - Überkreuzt (höchster Ton links ≥ tiefster rechts, mit den gehaltenen, nicht losgelassenen): 5 + 2 pro Halbton.
  - Geteilte Gruppe: 2 (Akkorde bleiben in einer Hand, solange sie in die Spannweite passen).
- Danach Position der Hand = Mittel ihrer neuen Töne. Pedal-Controller (CC64) werden nicht ausgewertet.
- `hands::report(song)` (mit `--hands` beim Laden auf stderr): Quelle, pro Hand Noten, Umfang, Noten auf der anderen Seite von C4, Griffe weiter als `REACH`, passender fester Trennpunkt. Bericht zu den echten Dateien: [[haende-trennen-bericht]].
- **Korrektur:** `Song::set_hand_split(Option<u8>)`: `Some(key)` → Töne ≥ key rechts, sonst links (`Split`); `None` → wieder `split_auto`. Nur bei `Auto`/`Split`; Stimmenliste und Indizes bleiben, nur `Note::voice`, `note_count`, `mean_pitch` ändern sich. `suggest_split(song)` = Trennpunkt mit den wenigsten Abweichungen von der Automatik (Startwert für −/+).

### Übemodus (`hands::HandMode`, rein)
- `Both` (Standard), `Right`, `Left`. Nur wählbar mit `Song::hands`.
- `HandMode::apply(mix, song)`: geübte Hand sichtbar (Hören bleibt), andere Hand sichtbar und hörbar. Wie ein Preset: Danach sind alle Schalter frei.
- `waits_for(voice)`: `Both` → jede sichtbare Stimme (wie bisher), sonst nur die gewählte Hand. `Timeline::practicing(song, mode)` filtert danach `onsets` (Warte-Plan und Feedback `judge`).
- `accompanies(voice)`: die andere Hand, blass in der Roll.

### App und Darstellung
- `State::hand_mode`, `State::set_hand_mode`, `State::set_hand_split` (startet den Ton mit dem neu geteilten Song neu, `LoadKind::Switch`, an derselben Position). Bibliothek pro Song: `hands` (`"right"`/`"left"`, fehlt = beide), `hand_split` (MIDI-Nummer, fehlt = automatisch); in `voices[]` optional `"hand": "right"|"left"`.
- **Migration:** `restore_mix` sucht erst die exakte `VoiceId`, für Hand-Stimmen sonst den alten Eintrag derselben Spur/desselben Kanals ohne `hand`.
- **Farben:** `hands::color_slots(voices)`: beide Hände teilen den Paletten-Platz (die übrigen Stimmen behalten ihre Plätze in Reihenfolge). `style::VoiceLook { slot, hand, faded }`: rechts heller (30 % Weiß), links dunkler (× 0,78), auf schwarzen Tasten zusätzlich dunkler; `readable` dunkelt nach, bis die Beschriftung ≥ 4,5 : 1 hat. Blass = 35 % über der Roll-Fläche, ohne Beschriftung. Glow und Farbpunkt in der Hand-Farbe (der Glow nie blass).
- **Beschriftung:** wie gehabt ab 22 × 24 pt. Hand-Balken ohne Notennamen: „R“/„L“ unten; mit Notennamen: Name unten, Buchstabe oben, nur ab doppelter Mindesthöhe.
- **Seitenleiste:** unter den Presets „Üben“ mit Segment-Control „Rechte Hand / Linke Hand / Beide“ (`hands-right`, `hands-left`, `hands-both`), bei `Auto`/`Split` darunter „Trennpunkt“ mit −/+ (`hand-split-down`, `hand-split-up`), Wert „Auto“ oder z. B. „C4“ (`hand-split-value`) und „Auto“ (`hand-split-auto`, nur bei manuellem Punkt).

### Trennpunkt pro Abschnitt & Hand einzelner Noten (Schritt 18)
Begründung und Alternativen: [[0022-trennpunkt-pro-abschnitt]].
- **Ebenen:** Einzelnote > Abschnitt > global (`HandSource`). `Song::hand_edits: HandEdits { sections: Vec<SectionSplit { start, end, split: Option<u8> }>, notes: Vec<NoteHand { midi, start_s, hand }> }`; Abschnitte sortiert und ohne Überlappung, `split: None` = Automatik.
- **Zugehörigkeit:** Eine Note gehört zum Abschnitt, in dem sie beginnt (`start_s ∈ [start − EDGE_S, end − EDGE_S)`, `EDGE_S` = 1 ms gegen die Rundung der Bibliothek). Einzelnoten: gleiche Taste, Beginn ±1 ms.
- **Automatik einmal:** `split_auto` läuft einmal über die ganze Klavierstimme, das Ergebnis liegt pro Hand-Note in `Song::hand_auto` (Index in `notes`, Hand). „Auto“ im Abschnitt = dieses Ergebnis. `Song::notes` wird nach einer Zuordnung nicht mehr umsortiert, die Indizes bleiben gültig.
- **Nur betroffene Noten:** `set_section_split(start, end, split)`, `clear_section(start, end)` (Abschnitte kürzen/teilen, Einzelnoten im Bereich weg) und `toggle_note_hand(i)` ordnen nur die Noten im Bereich neu zu; `set_hand_split` (global) und `set_hand_edits` (Laden) alle. Ergebnis = reine Funktion des Stands, unabhängig von der Reihenfolge der Änderungen.
- **Abfragen:** `section_split_at(t)`, `suggest_split_in(song, start, end)` (Startwert für −/+ im Abschnitt), `toggle_note_hand` (zweiter Klick nimmt die Korrektur zurück: Ziel = Hand nach Abschnitt/global → Eintrag weg).
- **App:** `State::split_scope()` → `Global` oder `Section { span, bars }` (aktiver Loop, `Bars::span_around`). `hand_split()`, `set_hand_split`, `nudge_hand_split` wirken im Bereich; `reset_section_split`. Jede Änderung: neuer `Song`, `rebuild_view_data`, `restart_sound` (wie global).
- **Seitenleiste:** unter der Trennpunkt-Zeile `hand-split-scope` („gilt für T. 12–16“, Tooltip) und bei eigenem Abschnitt `hand-split-reset` („Zurücksetzen“). Ohne Loop mit Abschnitten: „gilt für den ganzen Song außer N Abschnitten“.
- **Fortschrittsleiste:** pro Abschnitt ein Strich unten (`hand-section-{i}`, 3 pt, deckend `HAND_SECTION` = text-2), über Loop-Bereich und Taktstrichen; ≥ 3 : 1 auf Leiste, Loop-Bereich (an/aus) und gespieltem Teil (Test `hand_section_marks_stand_out_on_the_progress_bar`, `style::over` mischt die Flächen).
- **Roll:** bei Pause `on_drag` (Klick ohne Bewegung) auf `roll` → `ui::roll::note_at` (reine Funktion: Klickpunkt, Position, `KeyLayout`, Maßstab; oberster Balken zuerst) → `State::toggle_note_hand`. Geänderte Balken mit hellem Rand (`RollNote::edited`). `RollNote::index` = Index in `Song::notes`.
- **Bibliothek:** `hand_sections`, `hand_notes` (siehe *Datei*).

## Übe-Hilfen: Vorzähler & Tempo steigern
Begründung und Alternativen: [[0018-vorzaehler-und-tempo-steigern]]. Alles Fachliche im Kern (`playback::count_in`, `aids`), die App bedient und zeigt nur an.

### Vorzähler als Bereich auf der Song-Zeitachse (`playback::CountIn`, rein, `Copy`)
- Ein Vorzähler ist der Bereich `[start, end)` direkt **vor** der Startstelle `end`: Die Position läuft dort ganz normal (Roll, Uhren, Anzeige), nur die Song-Noten sind stumm, und auf Kanal 10 (Index 9) klickt ein Holzblock. Er lebt in Song-Sekunden, also wirkt das Tempo-Prozent von selbst (bei 50 % dauert er doppelt so lange).
- `CountIn::before(beats, s, bars)`: Taktart und Schlaglänge aus `Song::beats` **an der Startstelle** (der Schlag, in dem `s` liegt): `per_bar` und `d` = Länge dieses Schlags (Tempo-Map). Länge `bars × per_bar × d`. Die Klicks liegen auf dem rückwärts verlängerten Raster (`g − k·d`, g = Beginn des Schlags), damit der Puls in die Musik weiterläuft; Schlagnummer ebenso zurückgezählt. Eins = GM 76 (Hi Wood Block) mit Velocity 127, sonst 77 (Low Wood Block) mit 90. 6/8 zählt wie das Raster in punktierten Vierteln (2 Klicks pro Takt). Ohne Raster: kein Vorzähler.
- **Negative Positionen:** Am Songanfang liegt der Bereich bei `[−Vorlauf, 0)`. Uhren, Anker, Sequencer und `fold` rechnen ohne Klemme auf 0; normale Sprünge (`seek`) klemmen weiter auf ≥ 0, nur der Vorzähler geht darunter. Zeitanzeige `−0:02` (`format_time` mit Vorzeichen, `Frame::seconds` abgerundet), Fortschritt geklemmt auf 0.
- **Einmal (vor der Startstelle):** `Clock::play_counted(ci)` statt `play()`: Position auf `ci.start`, Bereich **scharf**, Wiedergabe an (`Command::PlayCounted(ci)`). Die App ruft es bei Play, wenn der Vorzähler an ist (Startstelle = aktuelle Position, am Ende 0).
- **Vor jedem Loop-Durchlauf:** `LoopSpan::count_in: Option<CountIn>` (Bereich vor A). Der Umbruch an B springt dann auf `wrap_start()` = A − Vorlauf statt auf A und macht den Bereich scharf; `fold` faltet in `[wrap_start, B)`. Läuft man ohne Umbruch in den Bereich hinein (Play vor A), ist er nicht scharf und klingt normal.
- **Sequencer:** höchstens ein scharfer Bereich (`armed`). Darin: NoteOn der Song-Noten übersprungen (Controls laufen weiter, damit Instrumente stimmen), Klicks zeitlich einsortiert, `strike_held` stumm. Beim Verlassen (`end`): Klick los, Noten mit `start < end < Ende` neu anschlagen (wie bei A), dann regulär. Seek, Pause und neue Position entschärfen. Echtzeitsicher: `CountIn` ist eine Rechenvorschrift (erster Klick, Abstand, Anzahl), keine Liste.
- **Warte-Modus beginnt nach dem Vorlauf:** Nach `play_counted` und nach jedem Umbruch sucht der `Waiter` ab `end` bzw. A (`Sequencer::wait_from`), Haltepunkte im Vorlauf zählen nie. `hold_distance` rechnet den Umbruch auf `wrap_start`.
- **Pause im Vorlauf** springt auf dessen Ende (`count_in::pause_target`): Danach steht die Position an der Startstelle (bzw. A), ein erneutes Play zählt wieder vor; nie bleibt eine negative Position stehen.
- **Klangquelle:** Die Klicks gehen an denselben `Synth` wie der Song: rustysynth spielt auf Kanal 10 das Drum-Kit, ein MIDI-Ausgang bekommt dieselben Noten mit Zeitstempel (Latenz-Ausgleich gilt, weil die Anzeige ohnehin um ihn verzögert ist). Stimmen-Gains wirken nicht auf Klicks.

### Durchläufe zählen
- `Clock::loop_passes()`: Umbrüche seit Start der Uhr (monoton). `Transport` zählt sie im Sequencer (`wrap`), `Published::wraps`; die Anker-Uhren zählen beim Neu-Ankern (`ClockAnchor::wraps(now)`). Die App vergleicht in `poll` mit dem zuletzt gesehenen Wert (kleiner = andere Uhr, nur übernehmen).
- Falsche Noten: `InputSide` zählt jede `judge`-Ablehnung während der Wiedergabe in einen geteilten Zähler (`wrong_notes`, Atomic); pro Durchlauf zählt die Differenz.

### Tempo steigern (`aids::TempoRamp`, reine Zustandsmaschine)
- Einstellungen `RampSettings { on, start_pct, target_pct, step_pct, clean_only }`, Standard aus, 60 / 100 / 5, ohne Bedingung. Start und Ziel 25–100 in 5er-Schritten (Start ≤ Ziel), Schritt 1–20.
- Zustand: `pass` (ab 1) und `current_pct`. `start()` → Durchlauf 1, Start-Tempo. `pass_done(wrong: Option<u32>)` → Durchlauf + 1; ist das Ziel nicht erreicht und (ohne Bedingung oder `wrong == Some(0)` oder `None` = kein Keyboard, Bedingung nicht prüfbar) → `min(current + step, target)`, Rückgabe des neuen Tempos. `adopt(pct)`: Tempo-Regler von Hand bewegt → neuer Stand. `status()` → `Running { pass, pct, target }` oder `Reached`.
- Wirkt nur mit aktivem Loop: ohne ist der Schalter aus­gegraut (Tooltip „Setze einen Loop mit A und B“). Einschalten startet bei Start-%. Einstellungen ändern: Start → neu starten, Ziel unter dem Stand → auf das Ziel.
- „nur wenn fehlerfrei“ nur mit Keyboard (sonst ausgegraut).
- Ein Durchlauf mit Steigern baut die View einmal neu (Tempo-Regler, „Durchlauf N“), wie ein Stimmen-Schalter; ohne Loop oder ausgeschaltet bleibt es bei 0 Rebuilds während der Wiedergabe.

### Einstellungen, Bibliothek, UI
- Pro Song: `SongSettings::count_in: CountInSettings { bars: 0|1|2, each_pass }`, `tempo_ramp: RampSettings`. JSON: `"count_in": { "bars": 1, "each_pass": true }` (fehlt = aus), `"tempo_ramp": { "on", "start_pct", "target_pct", "step_pct", "clean_only" }` (fehlt = Standard). Alte Einträge ohne die Felder: aus/Standard.
- **Taste V** (in `SHORTCUTS`, Gruppe Üben): Vorzähler aus ↔ zuletzt gewählte Taktzahl (Standard 1).
- **Seitenleiste:** Abschnitt „Übe-Hilfen“ unter Üben/Trennpunkt (nur mit Song): Kopf mit „i“, Segment „Vorzähler“ Aus / 1 Takt / 2 Takte, Schalter „vor jedem Loop-Durchlauf“ (nur mit Vorzähler), Schalter „Tempo steigern“, bei an Stepper Start/Ziel/Schritt und Schalter „nur wenn fehlerfrei“, darunter ein Kontext-Satz (Vorzähler und „Durchlauf N · X % → Ziel“ bzw. „Zieltempo erreicht“).

## Feinschliff Teil 1: Lautstärke pro Stimme & Akkord-Markierungen
Begründung und Alternativen: [[0019-lautstaerke-und-akkord-markierungen]].

### Lautstärke pro Stimme (`song::mix::VoiceMix`, rein)
- `VoiceMix { visible, audible, volume_pct }`: `audible` ist der Lautsprecher (stumm/laut), `volume_pct` (0–100) der Regler und bleibt beim Stummschalten gemerkt. `gain()` = `volume_pct / 100`, stumm 0. `sounds()` = Gain > 0 (Lautsprecher-Symbol, Zähler „hörbar“).
- `with_volume(pct)`: Regler; über 0 % hebt er Stumm auf. `toggled_audible()`: Lautsprecher; klingt die Stimme, wird sie stumm, sonst wieder laut (stand der Regler auf 0 %: Standard-Lautstärke).
- **Standard:** sichtbar 100 % (`SHOWN`), nicht sichtbar 50 % (`HEARD`, `OFF`), im Übemodus die mitspielende Hand 50 % (`ACCOMPANYING`, `HandMode::apply`), die geübte Hand und „Beide“ 100 %. Vorschlag und Presets setzen die Standardwerte; das Auge allein ändert die Lautstärke nicht. Ob ein Preset gewählt aussieht, hängt nur an sichtbar/hörbar (`choice()`).
- **Wirkung:** `set_voice_gain` → `Command::SetVoiceGain`, für **jede** Klangquelle über CC7: `midi_out::mixing_sequencer` legt jede Stimme auf ihren eigenen Kanal (`device_song`, gleiche Zuordnung wie am MIDI-Ausgang, Schlagzeug auf 10; die Hände einer Klavierstimme also getrennt) und baut den Sequencer im CC7-Modus (`with_channel_volume`: CC7 = Song-Wert × größter Gain der hörbaren Stimmen des Kanals, stumm = keine Noten; ein Kanal ohne hörbare Stimme bleibt beim Song-Wert, damit „Schlagzeug stumm“ den Klick auf Kanal 10 nicht verschluckt). Die Velocity bleibt wie in der Datei. SoundFont (`cpal_output::start`) und MIDI-Ausgang (`start_midi`) benutzen dieselbe Funktion. `State::send_gains` schickt nur geänderte Gains; eine neue Uhr bekommt alle Stimmen, die nicht mit 100 % spielen.
- **Bibliothek:** `voices[].volume` (immer geschrieben). Fehlt es überall (Einträge vor Schritt 16), ist `SongSettings::volumes_saved` aus, und `apply_settings` setzt die Standardwerte nach dem gespeicherten Übemodus (`HandMode::standard_volumes`); an/aus bleibt.
- **UI:** Neben dem Lautsprecher, nur in der Zeile unter der Maus (`State::voice_hover`, `on_hover_change` der Zeile; breit wie schmal), ein `rune_kit::Slider` (52 pt, 5-%-Schritte, Key `volume-N`, Tooltip „Lautstärke X %“, stumm blass mit Hinweis). Sonst steht dort klein der Wert (`volume-value-N`, 11 pt, text-3), aber nur bei hörbaren Stimmen ≠ 100 %. So bleiben die Stimmennamen so lesbar wie vor Schritt 16.

### Akkord-Markierungen in der Roll (`ChordTimeline::marks`, rein)
- Eine Markierung am Beginn jeder Spanne der geglätteten `ChordTimeline` (gleiche Nachbarn sind dort schon eins; nach einer Lücke beginnt ein Akkord neu). Lücken bekommen keine. Die Zeiten kommen aus dem Schlagraster, also stimmen sie auch nach Tempowechseln.
- Etikett nur, wenn es mindestens `CHORD_MARK_GAP` (24 pt) nach dem letzten Etikett liegt, sonst nur die Linie.
- **Teil der Roll-Ebene** (`ui::roll::note_roll`): Linie über die ganze Breite (Weiß 14 %) **unter** den Balken, Etikett am linken Rand **über** den Balken, Unterkante auf der Linie (es steht am Beginn des neuen Akkords). Sie wandern mit `live_offset` mit, kein View-Rebuild.
- **Kollision mit Noten:** Das Etikett liegt über den Balken, Fläche surface-2 mit 85 % Deckkraft: Der Name bleibt auf jeder Balkenfarbe lesbar (Test `chord_mark_labels_stay_readable_over_anything`, ≥ 4,5 : 1), die Noten darunter schimmern durch. Es verdeckt höchstens ~60 × 20 pt am tiefen Rand.
- Schalter `State::show_chord_marks`, global in `Globals::chord_marks` (Standard an).

### Menü „Aa“ (Teil 1)
- „Aa“ öffnet ein natives Popup-Menü (`ui::menus::view_menu`, Ids `note-names`, `chord-marks`, beide mit Haken; `pick_view_menu`). Hervorgehoben, solange eine der beiden an ist. Tooltip **Beschriftung** / Notennamen und Akkorde in der Roll ein- oder ausblenden.
- Dazu `dynamics` und `pedal` (global in `Globals`, Standard an, zählen nicht zur Hervorhebung). Ohne Wirkung im Song sagt der Titel warum („kaum Unterschiede“, „nicht in dieser Datei“). Siehe [[dynamics]].

### Dynamik und Pedal in der Roll (`song::dynamics`, `song::pedal`, rein)
- `Dynamics::analyze(song)`: Stufe 0–4 pro Note (Farbe: Helligkeit und Buntheit in OKLCH, Farbton fest), relativ in der Gruppe (beide Hände einer Klavierstimme zusammen, sonst pro Stimme), am Takt-Median; flache Gruppen ohne Stufe. `RollNote::level`, Farbe über `style::dynamic_bar_rgb` (blasse Noten ohne Dynamik).
- `sustain_spans(song, voices)`: CC64-Spannen der Quellkanäle der gezeigten Stimmen (Halbpedal eigene Spanne). Die Roll zeichnet sie als Spur am rechten Rand (`pedal-{i}` in `RollItems`: Segment in Bernstein, unten Schild „Ped.“ am Pedalbeginn), das Zeichen „Ped.“ in der Akkordzeile folgt über `LiveTargets::pedal` (aus `Frame::position_s`), also ohne `view()` pro Frame.
- Beides rechnet `build_view_data` beim Bauen der View-Daten (Laden, Stimmen, Schalter), nichts pro Frame.

## Feinschliff Teil 2: Tonart, Neuanschlag beim Klangwechsel, App-Icon
Begründung und Alternativen: [[0020-tonart-und-schreibweise]].

### Tonart (`theory::key`, rein)
- `Spelling { Neutral, Sharp, Flat }`: Neutral = bisherige Tabelle (C-Dur/a-Moll, unbekannt), Sharp = C#, D#, F#, G#, A#, Flat = Des, Es, Ges, As, B; H bleibt H. `pitch_class_name`, `note_name`.
- `Key { fifths, minor }` wie im Key-Signature-Meta (−7…+7), `from_signature`, `from_tonic` (wenigste Vorzeichen), `tonic`, `spelling`, `name` in deutscher Tradition („Es-Dur“, „cis-Moll“, „Fis-Dur“, „b-Moll“, „Ces-Dur“; nur der Tonartname, Noten und Akkorde bleiben bei C#/F#).
- `KeyMap { changes: Vec<(s, Key)>, source: File | Estimated | Unknown }`: `from_signatures` (sortiert, gleiche Zeit → letzte, gleiche Nachbarn eins), `estimated(weights)`, `at(t)` (vor dem ersten Wechsel der erste), `first`, `spelling_at`.
- `estimate(weights)`: Krumhansl-Schmuckler (Krumhansl-Kessler-Profile, Pearson gegen 24 Tonarten), Gleichstand Dur vor Moll, dann tieferer Grundton; ohne Noten oder gleichverteilt `None`.
- **Import:** `Song::keys` aus allen `KeySignature`-Metas aller Spuren (Tick → Sekunden über die Tempo-Map). Ohne Meta: `KeyMap::estimated(Song::pitch_class_weights())` (Klingdauer pro Tonklasse ohne Schlagzeug), eine Tonart für den ganzen Song.
- **Namen:** `Song::note_name(note)` = Schreibweise an `start_s`; die Roll legt ihn beim Bau in `RollNote::name` ab. `Chord::name_in(spelling)`, `ChordTimeline::spelled(&KeyMap)` (Tonart am Beginn jeder Spanne); `Song::chords` liefert schon die richtige Schreibweise. Tasten tragen nur „C“, der Trennpunkt bleibt neutral.
- **Infozeile:** hinter „15 Stimmen · 4/4 · 120 BPM“ ein eigenes Textelement `song-key` mit „ · Es-Dur“ (Tonart am Songanfang), geschätzt „ · Es-Dur?“ mit Tooltip „Aus den Noten geschätzt“ (`hinted`). `--chords` druckt „Tonart: B-Dur (geschätzt)“ bzw. die Wechsel.

### Gehaltene Töne beim Klangquellen-Wechsel
- `switch_to` übergibt Position und Play an die neue Uhr (`seek`, dann `play`). Die neue Engine schlägt dabei genau einmal an, was an der Position gehalten wird (wie am Loop-Anfang A); die alte lässt los und klingt 300 ms aus.
- Vorher schlug schon der `seek` im Stand an und ließ sofort wieder los (`NoteOn, NoteOff, Reset, NoteOn` im selben Block), und die Gains kamen erst nach dem Anschlag, sodass eine stumme Stimme kurz aufklang. Jetzt: Seek im Stand still (`seek_silent`), Gains vor `switch_to` (Test `switching_the_sound_source_restrikes_held_notes_in_the_new_synth`, mit Fake-Synth, auch mit stummer Stimme).

### App-Icon
- `assets/icon/myPiano.svg` aus dem Entwurf `docs/design/icon-b.svg`: 1024 × 1024, Form 824 × 824 ab (100, 100) (macOS-Raster), Eckradius wie im Entwurf, Schatten = Rechteck in Schwarz 50 % mit `feGaussianBlur` (σ 10), 12 px nach unten (AppKit rendert den Filter). `scripts/make-icon.sh` erzeugt daraus `myPiano.icns`.

## Plattformen (Schritt 19)
Begründung: [[0023-windows-port]], Audit und Checkliste: [[windows-port]].
- **Weichen:** `src/platform.rs` (Texte und Schalter; macOS-Werte wie vor Schritt 19), Pfade und Programme per `cfg` im Adapter: `library_file::app_data_dir` (macOS `~/Library/Application Support/myPiano`, Windows `%APPDATA%\myPiano`, sonst XDG), `soundfont_dir::reveal` (`open` / `explorer` / `xdg-open`).
- **Menü:** `State::native_menu` (nur macOS). Ohne: Menü-Knopf `app-menu` links in der Bedienleiste (`ui::menus::app_menu`, gleiche Ids wie `menu::items`), `Keys::Cmd` über `on_key` mit `Mods::cmd` (Strg).
- **Fensterknöpfe (Windows):** `Metrics::caption_buttons` aus `chrome_insets().trailing` als Kind `caption-room` am Ende der Ansichtsgruppe; `Metrics::toolbar_w`/`toolbar_narrow` (Fenster − 2 × Knöpfe) entscheiden, was in der Leiste wegfällt. `style::MIN_WINDOW` auf Windows 960 × 560.
- **Dateien öffnen:** macOS `App::on_open_files`; Windows/Linux Startargument (`cli::file_arg`, `platform::FILE_ARGS`) und für einen zweiten Start `rune::single_instance` + `App::on_open_args` (`hooks::on_open_args`).
- **Schrift:** Runes Inter; Windows `style::WINDOWS_SANS` = „Segoe UI, Inter“.
- **Paket:** macOS `rune bundle` (`.app`, `scripts/install.sh`); Windows `rune bundle --format win-dir --icon assets/icon/myPiano.ico` über `scripts/install.ps1` (Profil, Startmenü, Zuordnung unter HKCU). Release unter Windows ohne Konsole.
- **CI:** `.github/workflows/ci.yml`: Windows bei jedem Code-Push, macOS nachts und von Hand ([windows-port](windows-port.md), *CI-Läufe*).
- **iPad (Schritt 20, [[ipad-port]], [[0024-ipad-port]]):** gleiche App über `rune::run`, gebündelt mit Runes `scripts/ios-app` (`scripts/ios-sim.sh`, nur Simulator). Datenordner wie macOS im Container (`library_file::app_data_dir`, `cfg(target_os = "ios")`); sonst gelten die Nicht-macOS-Wege (Menü-Knopf, Song als Startargument). Touch-UI, Audio-Session, Dateien-App und Speicherwarnung: Plan in [[ipad-port]].

## Rendering
### Notenrolle
- Eine **Ebene in Song-Koordinaten** (so hoch wie der ganze Song): `y = −(start + dauer) × px_pro_s`, `x` nach Taste. Darin sind aber **nur die Noten und Akkord-Markierungen des Ausschnitts um die Position** gemountet (`app::roll_window::RollWindow`, Schritt 17): Abschnitte so lang, wie die Roll zeigt; gemountet der aktuelle und der nächste, mit Rand, bei aktivem Loop zusätzlich der Bereich ab dem Loop-Anfang. Die Ebene hat dafür keine Kinder, sondern die Quelle `ui::roll::RollItems` über `El::virtual_items`: Rune fragt pro Frame den Abschnitt ab und tauscht beim Wechsel nur die Items, ohne `view`. Grund: Rune läuft beim Paint jeden Frame über alle Knoten (~0,8 µs pro Knoten), siehe [[0003-zeitachse-live-bindings]] (Nachtrag Schritt 17) und [[performance]]. Items tragen die Keys `chord-line-{i}`, `note-{i}`, `chord-label-{i}`.
- Die Ebene sitzt in einem **geclippten Viewport** (`.clip_soft(0.0)`) und bekommt `.live_offset(&roll_offset)` mit `roll_offset = [0, pos × px_pro_s]`.
- **Das Tempo ändert keine Geometrie.** Die Roll ist in Song-Sekunden angelegt, das Tempo bestimmt nur, wie schnell `pos` wächst. Die Tonhöhe bleibt gleich, weil der Synth die Noten neu spielt. Das ist ein Vorteil von MIDI gegenüber Audio.
- **Bildrate:** Die abspielende Roll läuft mit 60 Hz (`App::ambient_fps`, `PLAYBACK_FPS` in `main.rs`); Eingaben heben die Grenze auf.

### Layout & Tokens (Schritt 7)
Spezifikation: [[ui-redesign]], Struktur: [[0009-ui-tokens-und-responsive]].
- Alle Farben, Radien, Schriften und Maße stehen in `style.rs`, die Icons als SVG in `icons.rs`. `ui/` enthält keine Hex-Werte.
- Von oben nach unten: Bedienleiste (52 pt, drei Gruppen: Datei | Wiedergabe | Ansicht; die Mitte bleibt zentriert, weil links und rechts gleich wachsen; zugleich Titelleiste des Fensters mit `App::titlebar`, `.window_drag()` und Freiraum für die Ampel aus `chrome_insets().leading`, im Vollbild unter eingeblendeter Menüleiste um `chrome_insets().top` verschoben), Fortschrittsleiste (44 pt), Körper aus Seitenleiste (288 pt, eingeklappt 56 pt) und Hauptbereich (Roll, Akkordzeile, Klaviatur).
- `ui::Metrics::of(state, fenstergröße)` berechnet alle Maße an einer Stelle: schmal (< 1100 pt), Seitenleiste offen, Rollhöhe, Klaviatur-Layout.
- **Seitenleiste:** offen ab 1100 pt, darunter eingeklappt. Eine Wahl per Button (`State::sidebar_choice`) gilt, bis das Fenster die Schwelle überquert (`State::sidebar_open_at` vergisst sie dann).
- **Klaviatur-Zoom:** `KeyLayout::fit_zoomed(timeline.range, timeline.note_span, breite, 18, 56)`, nur in der View. Der gezoomte Bereich ist ein Teil von `timeline.range`, Glow-Arrays bleiben deshalb unverändert.
- **Roll:** Führungslinien (weiß 3,5 %, an C 10 %) liegen fest im Viewport unter der Notenebene. Balken: Farbe der Stimme (`style::bar_rgb`, auf schwarzen Tasten 35 % dunkler), ab Stimme 17 diagonal gestreift (`ui::stripe_bands`, Polygone in einem `canvas`), Notenname nur ab 22 × 24 pt.
- **Fortschrittsleiste:** Der gespielte Teil ist ein leistenbreites Element links außerhalb, das mit derselben `live_offset` wie die Marke hereingeschoben wird (kein zusätzlicher Live-Wert).

### Klaviatur
- Jede Taste hat eine Glow-Ebene mit `.live_opacity(&key_glow[i])` (`Live<f32>`) und `.live_fill(&key_color[i])` (`Live<Color>`, Farbe der Stimme). Die Display-Clock setzt sie nur, wenn sich der Wert ändert. Optional `.smooth(Spring)` für weiches Ausklingen.

### Akkordname
- Zeile zwischen Roll und Klaviatur: aktueller Akkord groß und genau in der Mitte, „→ nächster“ rechts daneben in text-3. Beide `LiveText`, gesetzt von der Display-Clock aus der vorab berechneten Akkord-Zeitleiste (siehe *Notennamen & Akkorde*). Den Pfeil blendet `LiveTargets::next_chord_shown` (`Live<f32>`) ein, wenn es einen nächsten gibt.

## Notennamen & Akkorde
Begründung und Alternativen: [[0007-akkorderkennung]].

### Namen (`theory`)
- **Eine** Tabelle für Tasten, Notenbalken und Akkorde: `C, C#, D, Es, E, F, F#, G, As, A, B, H` (B = Bb). Mit bekannter Tonart gilt ihre Schreibweise (Kreuz/b), siehe *Feinschliff Teil 2*. `theory::pitch_class_name(pc)`, `theory::note_label(midi)` (mit Oktave, `C4` = MIDI 60).
- Tasten: nur C mit Oktave (bei 88 Tasten ist nur dort Platz). Balken: Name ohne Oktave, wenn der Balken groß genug ist.

### Schlagraster (`song`)
- `Song::beats: Vec<Beat { time_s, bar, beat, per_bar }>`: Beginn jedes Schlags in Song-Sekunden (über die Tempo-Map), Takt und Schlag ab 1. Das Raster reicht über das Songende hinaus bis zur ersten Schlaggrenze ≥ `duration_s`, sodass aufeinanderfolgende Einträge die Fenster bilden.
- Schlag = Nenner der Taktart (Time-Signature-Meta, ohne Angabe 4/4). 6/8, 9/8, 12/8 zählen in punktierten Vierteln. Eine neue Taktart beginnt an ihrem Tick einen neuen Takt.
- SMPTE-Zeitbasis: Raster von 0,5 s, 4 Schläge pro Takt.

### Erkennung (`theory::chords`, rein)
- `Chord { root, kind, bass }`, `ChordKind` = Dur, m, dim, aug, sus2, sus4, 7, maj7, m7, m7b5, dim7, 6. Name: Grundton + Suffix (`""`, `m`, `dim`, `aug`, `sus2`, `sus4`, `7`, `maj7`, `m7`, `m7b5`, `dim7`, `6`), Umkehrung als `/Bass`, z. B. `C/E`, `Am7/G`.
- `chord_in(notes, from, to)`: Profil des Fensters (pro Tonklasse Klingdauer / Fensterlänge, auf 1 gekappt), dann `recognize(&Profile)`:
  1. Vorhanden = ≥ 20 % des Fensters. Weniger als 3 vorhandene Tonklassen → kein Akkord.
  2. Jede Schablone auf jedem Grundton: `Σ Gewicht innen − Σ Gewicht außen − 0,1 × fehlend + 0,05 (Grundton = Bass)`, Gewichte normiert auf Summe 1. Fehlen darf nur die Quinte eines Vierklangs.
  3. Bester Wert < 0,4 → kein Akkord. Gleichstand: einfacherer Typ, dann tieferer Grundton.
  4. Bass = tiefste Note mit ≥ 20 % Klingdauer. Schrägstrich nur, wenn er ein Akkordton ≠ Grundton ist.
- `ChordTimeline::build(notes, beats: &[BeatMark { time, beat, per_bar }])`: ein Fenster pro Schlag, alle Stimmen außer Schlagzeug, Sichtbarkeit egal. Danach **Glättung** (Nachtrag in [[0007-akkorderkennung]]):
  - Ein Lauf gleicher Schläge mit anderem Ergebnis als dem gezeigten gilt nur, wenn er ≥ 2 Schläge dauert oder auf Schlag 1 eines Takts mit ≥ 3 Schlägen beginnt (2/4 und 6/8 haben 2 Schläge: dort keine Schlag-1-Ausnahme).
  - Gleicher Grundton (nur Erweiterung oder Bass anders, z. B. As ↔ As7, C ↔ C/E): erst ab max(2 Schläge, halber Takt aufgerundet), Schlag 1 hilft nicht.
  - Alles in Schlägen, nie in Sekunden (unabhängig vom Tempo).
  - **Grundton zuerst:** Hält derselbe Grundton ≥ 2 Schläge mit wechselnden Varianten (As, As7, As), gilt ab dort die einfachste gemeinsame Form (gemeinsame Grundform, Bass nur wenn gemeinsam; ohne gemeinsame Grundform, z. B. C/Cm, keine).
  - Gilt ein Lauf nicht, bleibt der bisherige Akkord, aber nur für **einen** abgelehnten Schlag. Ab dem zweiten abgelehnten Schlag in Folge (anderer Grundton oder kein Akkord) ist die Anzeige leer, bis wieder ein Akkord gilt. „Kein Akkord“ zählt wie ein Akkord. Ein angenommener Akkord gilt ab Beginn seines Laufs (vorab berechnet, also ohne Verzögerung).
  - Gleiche Nachbarn werden zusammengelegt, Schläge ohne Akkord fallen weg (Lücken). `ChordTimeline::per_beat` liefert dasselbe ungeglättet. Ergebnis: `spans: Vec<ChordSpan { start, end, chord, name: Arc<str> }>`, sortiert, ohne Überlappung.
- `ChordTimeline::at(pos) -> (aktuell, nächster)`: Binärsuche. Aktuell = Spanne mit `start ≤ pos < end`, nächster = erste Spanne mit `start > pos`.
- Gebaut einmal pro Song (`Song::chords`, in `State::new` und beim Öffnen), geteilt als `Arc` in jeder `Timeline`. Ein Sichtbarkeits-Schalter rechnet sie nicht neu.
- `--chords` druckt die Zeitleiste beim Laden (Takt:Schlag, Beginn–Ende in Sekunden, Name, dazu die Anzahl ungeglättet), zum Vergleich mit den Noten. Takte zählen nach der Taktart der Datei (Queen-Datei: 2/4, also doppelt so viele Takte wie in 4/4-Noten).

### Anzeige
- `Frame` trägt `chord` und `next_chord` als `Option<Arc<str>>` (Klon aus der Zeitleiste, keine Allokation). `LiveTargets::show` setzt die beiden `LiveText` nur, wenn sich der Name ändert (`ShowCache`, Vergleich per Zeiger). Die View bindet sie einmal; während der Wiedergabe läuft `view()` weiter nicht.

## Fortschrittsleiste & Loop
Begründung und Alternativen: [[0008-loop-und-fortschrittsleiste]].

### Takte (`bars::Bars`, rein)
- Taktgrenzen = `time_s` aller `Song::beats` mit `beat == 1`, dazu das Rasterende (erste Schlaggrenze ≥ `duration_s`), damit auch der letzte Takt ganz in einen Loop passt. Ohne Raster: nur 0 und `duration_s`.
- `nearest(t)`, `floor(t)`, `ceil(t)`, `next(t)` (erste Grenze > t), `prev(t)` (letzte Grenze < t).
- Für Loops nach außen gerundet: `span_around(t0, t1)` = [`floor(min)`, `ceil(max)`], mindestens ein Takt.

### Loop im Sequencer (`playback`)
- `LoopSpan { start, end }` (Song-Sekunden, `end > start`), `fold(x)`: `x` für `x < end`, sonst `start + (x − end) mod (end − start)`.
- **Aktiv** ist ein Loop, wenn die Position beim Beginn des Abschnitts (Play, Seek, Pause, Loop setzen) vor `end` lag. Hinter B gesprungen: normal weiter. Dieselbe Regel gilt in Sequencer, Audio-Anker, `WallClock` und `VirtualClock`.
- `Sequencer::set_loop(span, out)`: Loop setzen, dabei die **Regler-Wiederherstellung** vorbereiten (nur vorab angelegte Puffer, keine Allokation): Für jeden Regler (Kanal × Program/CC/Pitch Bend), der in [A, B) geändert wird, der Wert vor A, sonst der Grundwert. RPN/NRPN (CC 98–101) und Data Entry (CC 6, 38, 96, 97) bleiben unberührt. Reihenfolge: Controller, Pitch Bend, zuletzt Program (Bank Select vor Program).
- `advance` an B (Umbruch): Events < B ausgeben, dann klingende Noten mit **NoteOff** loslassen (kein `Reset`: Ausklang bleibt), Regler wiederherstellen, Noten mit `start < A < end` bei A neu anschlagen, Cursor auf A. Noten genau auf A kommen regulär (Controls → NoteOff → NoteOn). Endet ein `advance` genau auf B, folgt der Umbruch am Anfang des nächsten (also am Beginn des nächsten Render-Blocks).
- **Sample-genau:** `Transport::render` kürzt den Block, damit er höchstens bis B reicht (`floor((B − pos) / Schritt)`, mindestens 1 Sample). Der Umbruch fällt so auf das Sample, an dem B erreicht ist, statt auf den Anfang eines 64er-Blocks.
- `Command::SetLoop { span, shown }`. Zählt in die Bestätigung (`applied`/`sent`), weil er den Anker ändert. **`shown`** ist die Position, die die UI beim Setzen zeigt; sie entscheidet, ob der Loop greift (wie `Pause(pos)`). Der Sequencer ist dem Gehörten um Latenz + Puffer voraus: Setzt man B per Taste knapp vor die sichtbare Position, hat er B oft schon überschritten. Er bricht dann beim nächsten `advance` sofort um. Die ~25 ms hinter B, die schon gerendert sind, sind einmal zu hören; die Anzeige faltet genau dann, wenn das Gehörte B erreicht.

### Lineare Position im Anker
- Der `Transport` zählt neben der Sequencer-Position eine **lineare** Position: ab Play/Seek/Pause/Loop setzen gleich der Sequencer-Position, danach + `song_dt` je Block, ohne Umbruch. `Published.anchor.pos` und `floor` sind linear, `anchor.looping` ist der aktive Loop.
- Anzeige: `fold(max(linear + (now − at) × speed, floor))`. Die Extrapolation ist über den Umbruch hinweg stetig, in beide Richtungen. Vor dem Umbruch faltet sie auf A, kurz danach (`now < at`) bleibt sie vor B. Die Roll erreicht B nie und springt genau dort zurück, wo der Ton zurückspringt.
- Loop-Wechsel mitten im Abschnitt: `linear` wird auf die **ungefaltete** Sequencer-Position zurückgesetzt (sie darf hinter B liegen, siehe `shown`), `floor` um dieselbe Differenz verschoben.
- `ClockAnchor { pos, at, speed, playing, looping }`. Bei UI-seitigen Ankern (Vorhersage, Wand-/virtuelle Uhr) ist `pos` immer schon gefaltet; sie fallen bei jeder Änderung neu auf die Regel „aktiv, wenn `pos < end`“ zurück (`ClockAnchor::engage`).
- `Clock::set_loop(Option<LoopSpan>)`, `loop_span()` (eingestellt), `is_looping()` (aktiv). `SwitchClock::switch_to` übergibt den Loop. `stop_at_end` hält nicht an, solange ein Loop aktiv ist (B kann hinter `duration_s` liegen).

### Fortschrittsleiste (`ui::progress_bar`)
- Unter der Bedienleiste, volle Breite, ganzer Song (`0 … duration_s`). Taktstriche aus `Bars` (bei engen Takten nur jeder n-te, Abstand ≥ 4 pt), Loop-Bereich farbig (aus: blass). Taktstriche und Bereich baut `view()`, die ändern sich nur mit Song, Loop oder Fenstergröße.
- **Positionsmarke** per `live_offset([x, 0])`. `Frame::progress` = Position / Dauer (0–1). Die Breite in Punkten kennt nur die View: Sie legt sie bei jedem Aufbau in `LiveTargets` ab (`set_progress_width`, Atomic) und setzt die Marke dabei gleich neu. `LiveTargets::show` rechnet `progress × Breite`.
- **Klick** = Seek. **Ziehen:** Die Anzeige folgt der Maus über eine **Vorschau-Position** (`display::Scrub`, geteilt mit dem Display-Clock-Thread, der sie statt der Uhr zeigt; `Tx::live_only`, keine View-Rebuilds), `Seek` an den Audio-Thread erst beim Loslassen. Abgebrochen (Escape): Vorschau weg, kein Seek.
- **Shift+Ziehen** zieht den Loop auf (nach außen auf Takte gerundet, Vorschau in der Leiste) und schaltet ihn beim Loslassen ein. Shift+Klick = Loop über den angeklickten Takt.

### Tasten (`on_key`, nach dem Fokus: ein fokussierter Regler behält ← / →)
Alle Kürzel stehen in **einer** Tabelle, `app::shortcuts::SHORTCUTS` (Taste, Anzeige, Text, Gruppe, `Action`, ob in `on_key_capture` oder `on_key`, ob Wiederholung zählt). Die Tastenbehandlung (`shortcut_for` → `State::run`), die Übersicht mit „?“ und ⌘O im Menü (`menu_shortcut`) lesen nur sie; ein Test drückt jede Taste und prüft, dass genau die belegten in der Übersicht stehen ([[0017-tooltips-und-tastenkuerzel]]).
- **A:** Loop-Beginn = nächster Takt zur Position. Gibt es noch keinen Loop, endet er einen Takt später und bleibt aus (man spielt weiter bis zum Ende der Passage). Liegt das Ende nicht mehr dahinter, rückt es einen Takt hinter A.
- **B:** Loop-Ende = nächster Takt zur Position (mindestens ein Takt hinter A, ohne A: einen Takt davor), Loop an.
- **L:** Loop an/aus. Ohne Loop: Loop über den aktuellen Takt.
- Wird ein Loop eingeschaltet und liegt die Position hinter B, springt sie auf A.
- **← / →:** einen Takt zurück/vor (Seek). ← springt an den Anfang des aktuellen Takts, kurz nach dem Taktbeginn (< 0,25 s × Tempo) an den des vorigen.
- Neuer Song: Loop aus und weg.

## Bibliothek: Auswahl pro Song & zuletzt geöffnet
Begründung und Alternativen: [[0011-bibliothek-pro-song]].

### Datei
`~/Library/Application Support/myPiano/library.json`, von Hand lesbar:
```json
{
  "schema": 1,
  "globals": { "note_names": true, "chord_marks": true, "sidebar": { "open": false, "narrow": false }, "play_own_notes": false,
               "soundfont": "GeneralUser-GS.sf2", "midi_out": "MB PRO.DX",
               "midi_latency_ms": { "MB PRO.DX": 12 }, "keyboard": "Digital Piano" },
  "songs": [
    { "key": "<sha256 hex>", "path": "/…/x.mid", "title": "x", "duration_s": 246.1,
      "last_opened": 1797600000, "recent": true,
      "speed_pct": 75, "loop": { "start": 96.0, "end": 104.0, "on": true }, "position_s": 101.2,
      "soundfont": "Flügel.sf2", "midi_out": "MB PRO.DX",
      "hand_split": 57, "hand_sections": [ { "start": 209.231, "end": 270.549, "split": 55 } ],
      "hand_notes": [ { "midi": 58, "start_s": 230.549, "hand": "left" } ],
      "count_in": { "bars": 1, "each_pass": true },
      "tempo_ramp": { "on": true, "start_pct": 60, "target_pct": 100, "step_pct": 5, "clean_only": false },
      "voices": [ { "track": 1, "channel": 0, "visible": true, "audible": true, "volume": 100 } ] }
  ],
  "soundfonts": [
    { "sha256": "<sha256 hex der .sf2>", "file": "Timbres Of Heaven ….sf2", "size": 395249188,
      "modified": 1483482165, "lufs": -11.3, "trim_db": 0.0, "method": 1 }
  ]
}
```
- `soundfonts`: gemessene SoundFonts für den Lautstärke-Ausgleich ([[0028-limiter-und-lautstaerke-ausgleich]]), Schlüssel `sha256`; `file`/`size`/`modified` finden den Eintrag ohne Hashen. Fehlt = keine (Einträge ohne gültigen Hash, Messwert oder `method` fallen weg, `trim_db` auf ±12 geklemmt).
- `midi_out` (global bzw. pro Song) = Klangquelle MIDI-Ausgang (Portname), gilt vor `soundfont`, die dann der Rückfall ist. `midi_latency_ms`: Latenz-Ausgleich pro Ausgang (0–500 ms). `keyboard`: gewähltes MIDI-Keyboard (Eingang).
- `hand_sections` / `hand_notes` fehlen = keine Korrekturen (Einträge vor Schritt 18, Test `an_entry_without_section_splits_loads_unchanged`); `split` ist eine MIDI-Nummer oder `"auto"`; ungültige Einträge fallen beim Lesen weg.
- `count_in` fehlt = Vorzähler aus, `tempo_ramp` fehlt = Standard (aus, 60/100/5); Einträge vor Schritt 15 laden so ohne Migration (Test).
- `globals.sidebar` fehlt = keine Wahl (Automatik). `loop` fehlt = kein Loop. `globals.soundfont` `null`/fehlt = die erste im Ordner; `songs[].soundfont` nur bei „Nur für diesen Song“ (Dateiname, ohne Pfad).
- **Sicherung beim Start:** `Store::load` kopiert eine vorhandene `library.json` zuerst nach `library.backups/library-JJJJ-MM-TT-hhmmss.json` (UTC), bevor irgendetwas geschrieben wird; es bleiben die letzten 5 (`BACKUPS_KEPT`). Gilt für jeden Speicherort (auch `MYPIANO_LIBRARY_DIR`). Scheitert die Sicherung, nur eine Zeile auf stderr.
- Lesen ist feldweise tolerant: falscher Typ oder fehlendes Feld → Standard. Nur ungültiges JSON, ein fehlendes oder zu neues `schema` gelten als kaputt bzw. zu neu.

### Erklären & Orientierung (Schritt 14)
Spezifikation und Entscheidungen: [[ux-pass-2]], [[0017-tooltips-und-tastenkuerzel]].
- **Tooltips** (`ui::hint`): `hinted(el, s, key, Hint)` hängt `on_hover_change`/`on_pressing_change` an und zeichnet, wenn `State::hint_shown(key)`, die Box (`hint_box`) per `portal` in die Ebene `HINT_LAYER` (fenstergroßes `overlay_target` an der Wurzel), `anchored` unter dem Element. Zustand `HintState { hovered, due, shown }`: Betreten setzt `hovered` und weckt nach 0,5 s (`wake_after`), `poll_hint` schaltet `shown` ein; Verlassen oder Klick blendet aus. Info-Boxen („i“, `State::info`) benutzen dieselbe `hint_box`.
- **Keyboard-Chip:** `State::chip_state() -> ChipState` (`NoInput`, `PressKey`, `Connected`, `Loading`, `Lost`), Vorrang getrennt > lädt > Keyboard; `ui::menus::{chip_text, chip_hint, chip_look}`. `State::wait_block()` sagt, warum der Warte-Modus nicht geht. `lost_output` merkt den getrennten Ausgang für „Erneut verbinden“ (`reconnect_output`).
- **Seitenleiste:** `practice_context(mode, waiting)` (Text mit `**fett**`, `ui::emphasized`), Rollen-Etiketten `role_of` → „DU“/„APP“.
- **Übersicht** (`ui::shortcuts`, `State::shortcuts_open`): Modal aus `SHORTCUTS`. `on_key_capture` schließt mit Esc (`State::escape`: Übersicht > Info-Box > „Erste Schritte“) und nimmt, solange sie offen ist, alle anderen Tasten.
- Modul `app::help` (Zustand und Regeln), `app::shortcuts` (Tabelle), `ui::{hint, welcome, shortcuts}` (nur Aufbau).

## Module
- **`library` (rein):** `SongKey` (SHA-256 hex), `VoiceId { track, channel }`, `SongSettings { voices, speed_pct, loop_span, loop_on, position_s }`, `SongEntry`, `Globals`, `Library` (`open` = Eintrag finden per Hash, sonst per Pfad mit Umschlüsseln, sonst neu; `update`, `recent(n)`, `forget_recent`, `clear_recent`), `restore_mix(voices, saved)` (Vorschlag, dann gespeicherte Stimmen per ID drüber), `to_json`/`from_json` (→ `LoadError::Corrupt | TooNew`), `Debounce`, `ago(now, then)` („vor 3 Tagen“). Keine Datei, keine Uhr: `now` kommt als Argument.
- **`library::store` (IO):** `Store { dir }`: `load() -> Loaded { library, notice }` (fehlt → leer; kaputt/zu neu → `library.json.bak`, leer, Hinweis), `save(&Library)` (temp + `sync_all` + `rename`). `Store::default_location()` = `$MYPIANO_LIBRARY_DIR` (Prüfläufe), sonst Application Support. Aufgerufen **nur in `main()`** (nicht headless), der Store wird an `initial_state` gereicht; ein Test prüft im Quelltext, dass es keinen anderen Aufruf gibt.

### Ablauf
- **Öffnen** (`State::open_song`, auch beim Start mit `--song` und aus `on_open_files`): Datei einmal lesen, Hash, `Song::from_bytes`. Vor dem Wechsel die Einstellungen des alten Songs (mit Position) in die Bibliothek übernehmen. Dann `Library::open` → Einstellungen anwenden: Mix aus `restore_mix`, Tempo, Loop (nur wenn `LoopSpan::new` gilt und A vor dem Songende liegt), Position (< Dauer, sonst 0). Neuer Song: Vorschlag, Tempo bleibt. Danach Liste und Menü neu.
- **Merken:** `poll` ruft `State::persist(t, tx)`. Weicht der aktuelle Stand vom zuletzt gemerkten ab (Mix, Tempo, Loop, Position nur bei Pause, Notennamen, Seitenleiste), wird er in die Bibliothek übernommen und der Debounce auf `t + 1 s` gesetzt (`tx.wake_after`). Ist er fällig, schreibt `Store::save`. Vergleich ohne Allokation, also auch jeden Frame während der Wiedergabe billig.
- **Beenden:** `App::on_quit` → `State::save_now`: aktueller Stand inkl. Position (auch während der Wiedergabe), synchron schreiben.
- **Fehler beim Schreiben:** Hinweis über der Roll („Einstellungen nicht gespeichert: …“), weiter wie bisher; der nächste Debounce versucht es erneut.
- **Headless und Tests:** kein `Store` (nur im Speicher), außer ein Test gibt einen mit temp-Verzeichnis vor.

### Startbildschirm
- Ohne Datei gestartet (Fenster, kein `--song`, nichts per Finder): `State::start_screen`, leerer Song. Der Roll-Bereich zeigt stattdessen die Liste, Akkordzeile und Klaviatur bleiben (C4–H5). Öffnen per Liste, Button, Drag-and-drop oder Menü beendet ihn.
- `State::recent: Vec<RecentItem { key, title, path, detail, missing }>` wird beim Start und nach jeder Änderung der Liste gebaut (einmal `is_file` pro Eintrag, „vor …“ zum Zeitpunkt des Aufbaus). Die View liest nur.
- Eintrag: Titel (13 pt, mittel) über „4:06 · zuletzt geübt vor 3 Tagen“ (11 pt, text-3), ganze Zeile klickbar. Fehlend: Titel text-3, „nicht gefunden“, Entfernen-Button (×), nicht klickbar.
- Leer: „Noch keine Songs geöffnet“. Darunter immer „Öffnen…“ und „oder eine MIDI-Datei ins Fenster ziehen“.
- **Erster Start** (`State::welcome_shown`): Startbildschirm und Bibliothek ohne einen Song → statt Fortschritt, Seitenleiste und Bühne der Willkommensbildschirm (`ui::welcome`). Auch über Hilfe → „Erste Schritte“ (`welcome_requested`, dann mit „Schließen“/Esc). Öffnen eines Songs beendet ihn.

### Menü
- Ablage (`"File"`, per `rune::set_labels` übersetzt) → „Öffnen…“ ⌘O, „Zuletzt geöffnet“ ▸ (Einträge wie auf dem Startbildschirm, fehlende deaktiviert; leer: „Keine Einträge“ deaktiviert), Trenner, „Liste leeren“.
- `menu::items(&recent)` baut die Einträge (rein, testbar mit `MenuItem::children`/`invoke`). `State::menu: Option<AppHandle<State>>` (nur im Fenster) ruft `set_menu` nach jeder Änderung der Liste.
- Hilfe (`"Help"`) → „Erste Schritte“, „Tastenkürzel… (?)“.
- **Start:** `main` registriert `menu::items(&[])` per `App::menu_item`, `setup` ersetzt sie mit der geladenen Liste. Ohne Einträge beim Bauen erscheint das Menü nie, und `set_menu` aus `init` scheitert mit `NotRunning` (siehe [[rune-notes]]).

## MIDI-Keyboard & Warte-Modus
Begründung und Alternativen: [[0012-midi-keyboard-und-warte-modus]].

### Weg eines Tons
```
E-Piano ─USB─▶ CoreMIDI-Thread: midir-Callback ── input::parse ──▶ rtrb (pro Verbindung) + unpark
                                                                        │
Display-Clock-Thread (Fenster) bzw. poll (headless) ◀───────────────────┘
   InputSide::drain: gedrückte Tasten, Feedback (Live), clock.note_input(key, vel, sound)
                                                                        │ Command::NoteInput (Command-Ring)
Audio-Thread: Engine ── live-Synth (wenn sound) ── Transport::note_input → Waiter ◀┘
```
- **`input` (IO + rein):** `parse_input(bytes) -> InputMsg` (`Note(NoteMsg { key, velocity })` oder `Sustain(wert)` für CC64; `parse` nur die Töne; Note On mit Velocity 0 = Off, Note Off, alle Kanäle; mehrere Nachrichten und Running Status in einem Paket, SysEx und Realtime übersprungen). `Devices` (rein): Portliste, gewähltes und verbundenes Gerät, `step(ports) -> Action` (verbinden, trennen, nichts). **Keyboard ist nur ein gewählter Eingang** (von Hand oder per `heard(name)`, weil er Noten geschickt hat, solange kein gewähltes da ist); nie automatisch der Eingang mit dem Namen des spielenden MIDI-Ausgangs (`set_exclude`, Schutz vor Echo/Rückkopplung). Der Watcher hört dazu an allen anderen Eingängen mit (`Probes`: eine Verbindung pro Eingang, die nur ein Flag setzt und den Watcher weckt). Er listet außerdem die MIDI-Ausgänge (`DeviceStatus::outputs`). `DeviceStatus::chosen` geht in die Bibliothek (`globals.keyboard`) und beim Start per `StatusSlot::choose` zurück. `spawn_watcher` (Thread „midi-watcher“, alle 500 ms oder sofort nach einer Wahl; den CoreMIDI-Scanner legt der Main-Thread an): Ports abfragen, `Devices::step` anwenden, `MidiInput::connect` mit neuem Ring (`InputFeed::open`), Ergebnis als `DeviceStatus { names, connected }` in den geteilten `StatusSlot` (`publish`, in `poll` per `take_change` gelesen), Waker (View neu: Gerätename). Wahl aus der UI per `StatusSlot::choose(name)`. Scheitert der Start (CoreMIDI nicht initialisierbar), bleibt MIDI nicht dauerhaft aus: `State::start_watcher` merkt `WatcherState::Failed`, `poll` versucht es per `retry_watcher` nach `input::retry_delay_s` erneut (0,5 s, 2 s, 5 s, dann alle 10 s; `tx.wake_after`), im Main-Thread. Tests setzen `InputState::starter` auf einen Fake. Tests: `FakeKeyboard::plug(&feed)` schreibt wie der midir-Callback, `slot.publish(…)` spielt den Watcher.
- **`InputFeed`:** geteilter Slot mit dem `Consumer` der aktuellen Verbindung und einer Generation. Der Display-Clock-Thread leert ihn bei jedem Tick und nach jedem `unpark`. Wechselt die Generation (Gerät weg oder neu), lässt `InputSide` alle gedrückten Tasten los (NoteOff an die Uhr), damit nichts hängt.
- **Fake-Eingabe (Tests):** `InputFeed::fake()` liefert einen Producer, der wie der Callback schreibt. App-Tests setzen den `DeviceStatus` direkt.

### Warte-Modus (`practice`, rein)
- `WaitPlan::build(notes)`: Notenbeginne der sichtbaren Stimmen, sortiert; ein Haltepunkt pro Gruppe von Beginnen innerhalb von `CHORD_S` = 50 ms (Song-Zeit) ab dem ersten. `Gate { time, keys: KeySet }`.
- `Waiter { plan, next, pressed, extra }`: `seek(pos)` (nächster Haltepunkt ≥ pos, nichts gedrückt), `press(key, pos, window)` (zählt nur, wenn `gate.time − pos ≤ window`; Tasten außerhalb des Haltepunkts landen in `extra` und zählen für den übernächsten), `barrier()` (Zeit des nächsten nicht freien Haltepunkts), `advance_to(pos)` (Haltepunkte < pos sind passiert, `extra` geht auf den nächsten über).
- `window = TOLERANCE_S × Tempo`, `TOLERANCE_S` = 0,25 s Echtzeit.
- `judge(notes, pos, key, window)`: richtig, wenn eine sichtbare Note auf `key` in `[pos − window, pos + window]` beginnt.

### Im Transport (Audio-Thread)
- `Transport { …, waiter, holding }`. In `render` pro Häppchen: fälligen Loop-Umbruch zuerst (`Sequencer::wrap_if_due`, dann `waiter.seek(A)`), dann `room = barrier − pos` (Haltepunkte ≥ B zählen im laufenden Durchlauf nicht).
  - `room ≤ 0`: halten. Beim Übergang `release_all` (NoteOff). Häppchen rendern (Ausklang), Position und `linear` bleiben.
  - sonst: aus dem Halten kommend `restrike_held` (Noten mit `start < pos < end`). Häppchen auf `floor(room / Schritt)` Samples kürzen. Liegt der Haltepunkt näher als ein Sample, `advance_to(barrier)` genau bis dorthin, dann halten.
  - nach jedem Schritt `waiter.advance_to(pos)`.
- `note_input(key, velocity)`: NoteOn → `waiter.press(key, pos, window)`. Seek, Pause und Loop setzen rufen `waiter.seek`.
- `until_linear()`: `linear + (barrier − pos)`, mit aktivem Loop und Haltepunkt hinter B `linear + (B − pos) + (g − A)` (g = erster Haltepunkt ≥ A), sonst ∞. Geht als `anchor.until` in `Published`.
- **Engine:** zweiter Synth `live` (Programm 0, Kanal 0) für die eigenen Töne, eigene Puffer, wird zum Song addiert. `NoteInput`: NoteOn nur mit `sound`, NoteOff immer. Plan-Ring `Option<Arc<WaitPlan>>` (Kapazität 4) und Rückgabe-Ring für den alten Plan (Kapazität 8); passt der alte nicht zurück, bleibt er in `pending_trash`, und neue Pläne warten.

### Uhren
- `ClockAnchor::until` (∞ = kein Haltepunkt): `position = fold(min(linear, until))`. Vorhergesagte Anker der `AudioClock` haben `until = ∞` (die alte Grenze gälte in anderen Koordinaten).
- `AnchoredClock` (Wand-/virtuelle Uhr) hält einen `Waiter`. Vor jeder Abfrage und Änderung `sync(now)`: Position bestimmen, war ein Loop-Umbruch dazwischen `waiter.seek(A)`, dann `advance_to(pos)`, Anker auf (pos, now) setzen und `until` neu. Ein Anschlag, der den Haltepunkt freigibt, lässt die Uhr ab diesem Moment weiterlaufen.
- `Clock::set_wait(Option<Arc<WaitPlan>>)`, `wait_plan()`, `note_input(key, velocity, sound)`. `SwitchClock::switch_to` übergibt den Plan.

### State und UI
- `State::input: InputState { status, slot, feed, wait_on, play_own, notice, … }` (`device()` = verbundenes Gerät). Wirksam ist der Warte-Modus, wenn `wait_on` und ein Gerät verbunden ist. Dann bekommt die Uhr den Plan der sichtbaren Stimmen, sonst `None`. Neu gebaut wird er bei Sichtbarkeit, neuem Song oder Umschalten.
- **W:** Warte-Modus an/aus, nur mit Gerät. **Bedienleiste:** Warte-Schalter (Icon) in der Wiedergabe-Gruppe neben Loop, ohne Gerät ausgegraut (`.disabled(true)`) mit Tooltip. Rechts vor dem Trenner das Gerät (Keyboard-Icon + Name, 11 pt, text-2, ohne Gerät gedämpft „Kein MIDI-Keyboard“, gekürzt auf 140 pt; schmal nur Icon, Name im Tooltip). Unter 820 pt (`HIDE_TOTAL_W`, Gesamtdauer weg) ist der Tempo-Regler 52 pt kurz und der Trenner fällt weg; `the_toolbar_fits_with_a_keyboard_at_every_width` prüft jede Breite ab 720 pt. Ein Klick öffnet ein natives Popup-Menü: Abschnitt „Eingabe (Keyboard)“ mit den Eingängen (verbundenes mit Haken), Trenner, „Meine Töne über die App spielen“ (Haken), dann der Abschnitt „Klangquelle“ (siehe unten).
- **Gerät weg:** Läuft die Wiedergabe mit wirksamem Warte-Modus, hält sie an, Hinweis „MIDI-Keyboard getrennt – Wiedergabe angehalten“. Er verschwindet, sobald ein Gerät verbunden ist oder Play gedrückt wird.
- **Klaviatur:** Pro Taste über dem Glow: Feedback-Fläche (`live_fill` + `live_opacity` mit `Live::pulse`, Spring) und Kontur (Ring weiß außen, dunkel innen, `live_opacity`). `LiveTargets::{key_pressed, key_feedback, key_feedback_color}` über den Tastenbereich der Timeline. Farben in `style.rs` (`FEEDBACK_OK`, `FEEDBACK_WRONG`, `PRESSED_RING_OUTER/INNER`), Kontrast ≥ 3 : 1 gegen weiße und schwarze Tasten (Test). Die Feedback-Fläche liegt über der C-Beschriftung und bringt eine eigene mit (`live_text_color`, `key_feedback_label`): Weiß oder Dunkel nach `style::label_on`, ≥ 4,5 : 1 (Test; Weiß auf Rot 4,66, Dunkel auf Grün 4,87).
- **Bibliothek:** `globals.play_own_notes` (fehlt = aus).

## Klangquelle: SoundFont-Auswahl
Begründung und Alternativen: [[0014-soundfont-auswahl]]. Externe MIDI-Geräte: siehe *Klangquelle: externes MIDI-Gerät*.

- **`soundfonts` (Dateien, sonst rein):** `list(dir)` (`*.sf2`, sortiert), `pick(files, wanted)` (gewählte, sonst erste), `import(src, dir)` (kopieren, nie überschreiben, „Name 2.sf2“), `missing_instruments(voices, presets)` (wie rustysynth ausweicht), `missing_notice`, `reveal(dir)` (`open`). In Tests `write_test_sf2` (gültige Mini-SF2 mit frei wählbaren Presets).
- **`State::fonts: FontState { dir, files, global, song, cli, loading, notice, … }`**, dazu `State::font` (geladene `LoadedFont { font, name, path, sha256 }`) und `audio_live`.
  - `dir` = `Store::dir()/soundfonts`. `wanted()` = Song, sonst global; `wanted_file()` per `pick`.
- **Laden:** `start_audio_loading` bestimmt die `FontSource`: `Import { src, dir }` (Hinzufügen), sonst `--soundfont`, sonst `wanted_file`. Ist sie schon geladen, `Reuse`.
  - Im Hintergrund (`load_audio`, mit einer Kopie von `library.fonts`) laden bzw. lesen + kopieren, dann `starter(song, font, gain)`. Im Fenster ist das `cpal_output::start`, in Tests eine Fake-Uhr, nie ein Audiogerät.
  - **Lautstärke-Ausgleich** ([[loudness]], [[0028-limiter-und-lautstaerke-ausgleich]]): Passt `font_level::stamp` (Name, Größe, Zeit) zu einem Eintrag, gilt dessen Hash; sonst `load_soundfont_hashed` (SHA-256 im selben Lesedurchgang). Kein Eintrag zum Hash oder alte `method`: `font_meter` (im Fenster `font_level::measure`: eingebettetes `assets/midi/loudness-ref.mid` offline über `adapters::offline::render`, BS.1770 mit `loudness::Meter`; TOH 1,0 s, in Tests ein Fake). Gain = `FontLevel::gain(REFERENCE_LUFS)` (GeneralUser GS = −22,96 LUFS → 0 dB), gilt vom ersten Sample an; `AudioReady::level` geht in `install_audio` per `record_font` in die Bibliothek (`library_dirty`).
  - Ergebnis `AudioReady { clock, font, missing, level, … }`. `LoadKind` sagt, wie mit Fehlern umgehen: `Start` → „Ohne Ton“; `Switch`/`Import` bei laufendem Ton → alte spielt weiter, Wahl zurück, Hinweis.
- **Umschalten:** `install_clock` gibt der neuen Uhr zuerst die Gains (≠ 100 %), dann `SwitchClock::switch_to` (gibt die alte Uhr zurück, angehalten) → `retire_clock` (Thread, 300 ms ausklingen, dann fällt der alte Stream). Die neue Uhr schlägt an der übernommenen Position an, was gerade gehalten wird (siehe *Feinschliff Teil 2*).
- **Hinweis** `fonts.notice` (fehlende Instrumente, Fehler) verschwindet nach `FONT_NOTICE_S` = 6 s (in `poll`).
- **UI:** Menü am Gerät (`ui::device_menu`, Ids `font:N`, `font-add`, `font-folder`, `font-song`, `font-cli`), Dialog `add_soundfont_dialog`, Drop-Ziel nimmt `DROP_EXTENSIONS` (MIDI + `sf2`).
- **Anzeigename** einer SoundFont: `INAM` aus dem `INFO`-Block (`soundfonts::sf2_name`, liest höchstens 64 KB), sonst der Dateiname ohne Endung.

## Klangquelle: externes MIDI-Gerät
Begründung, Alternativen und Abweichungen vom Entwurf: [[0013-externes-midi-geraet-als-klangquelle]].

```
Audio-Callback: Engine ── Transport (Sequencer::with_channel_volume) ── OutSink (Stille, Zeitstempel)
                                                                           │ rtrb Timed { at, bytes }
MIDI-Sende-Thread „midi-out“: peek → wartet bis at (Uhr des Streams) → midir send ◀── live: OutSink (sofort)
```
- **`midi_out`:** `device_song(song) -> (Song, Kanäle)` (Stimme → eigener Kanal, Schlagzeug 10, Regler aufgefächert, Stimmen unverändert), `live_channel` (höchster freier Kanal für die eigenen Töne), `OutSink` (`Synth`: `begin_buffer` merkt Stream-Zeit des Puffers, `midi` stempelt `start + frames / rate`, `render` = Stille; `Reset` → CC121, CC123, Bank 0 (nicht auf 10), Program 0, CC7 100, Pan 64 pro benutztem Kanal; `Chase` → Bank + Program, wie zuletzt gesendet; `AllNotesOff` → CC123; voller Ring → verwerfen und zählen), `spawn_sender` (Thread, `Port`-Trait, beim Ende CC123 auf alle Kanäle; `Sender::drop` wartet), `safe` (Filter für Prüfläufe, `MYPIANO_MIDI_SAFE=1`), `FakePort` (Tests).
- **`cpal_output::start_midi(song, port, open)`:** derselbe Stream wie `start` (`open_stream`), aber Engine mit `OutSink`s; die `AudioClock` hält den Sende-Thread (`keeping`). Die Uhr des Streams (`StreamNow`) teilen sich `AudioClock` und Sende-Thread.
- **Latenz-Ausgleich:** `Clock::set_display_delay(s)`; die `AudioClock` rechnet „jetzt“ = Stream-Zeit − Ausgleich, überall (Position, Pause, Vorhersage).
- **Sequencer:** `MidiEvent::Chase` beim Loop-Umbruch (vor der Wiederherstellung), `MidiEvent::AllNotesOff` bei Pause und Haltepunkt; rustysynth ignoriert beide. **Haltende Pedale** (CC64, CC66) führt er pro Kanal mit (Stand des Songs und Gesendetes): `release_all` (Pause, Haltepunkt, Loop-Umbruch) löst sie nach den NoteOffs, `restrike_held`, der Umbruch (Stand bei A) und `seek` stellen sie wieder her; Stummschalten löst das Pedal eines ganz stummen Kanals. Beim Sprung pro Regler nur der letzte Wert, RPN/NRPN-Folgen vollständig ([[0027-pedal-beim-anhalten]]). Der SoundFont-Adapter stellt ein Treten direkt nach einem Lösen um einen Block (64 Samples) zurück (`PedalDefer`), weil rustysynth das Lösen erst beim Rendern prüft. `Sequencer::with_channel_volume`: Gains über CC7 (`CC7 des Songs × Gain`, nach `Reset` für Kanäle mit Gain < 1 nachgeschickt), Velocity unverändert, Gain 0 = keine Noten.
- **State:** `FontState { global_out, song_out, latency_ms }`, `wanted_sound()` = Ausgang, sonst `--soundfont`, sonst SoundFont. `State::output` = spielender Ausgang. Laden über denselben Hintergrund-Weg (`FontSource::Midi`, `midi_starter`, in Tests `fake_midi_start`). Öffnen gescheitert oder Ausgang verschwindet aus `DeviceStatus::outputs` → Pause, `drop_output`, SoundFont laden, `output_notice` (bis Play oder neue Wahl). `on_quit` → `silence_output` (Uhr sofort fallen lassen → All Notes Off).
- **Menü:** Abschnitt „Eingabe (Keyboard)“ (`input-header`, `device:N`, `play-own`) und „Klangquelle“ (`font-header`, `font:N`, `out:N` „Name (MIDI-Ausgang)“, mit gewähltem Ausgang Untermenü „Latenz-Ausgleich: N ms“ mit `latency-minus`, `latency-plus`, `latency:MS` für 0–200 ms; mit spielender, gemessener SoundFont Untermenü „Lautstärke: Messwert [±N dB]“ (`ui::level_menu`: `level-info` mit dem gemessenen Ausgleich, `level-minus`, `level-plus` je 1 dB bis ±12 dB, Stufen `level:DB` −6…+6; `State::set_font_trim` → `Clock::set_output_gain`, 50 ms Rampe, gespeichert in `trim_db`), dann `font-add`, `font-folder`, `font-song`).
- **Sync-Test:** `--sync-test` lädt jetzt auch die Bibliothek (Klangquelle, Ausgleich); der Bericht druckt den Ausgleich mit. ↑/↓ verstellen den Ausgleich des spielenden Ausgangs um 1 ms (Shift: 10 ms), groß über der Roll angezeigt (`on_key_capture`, damit der fokussierte Tempo-Regler die Pfeile nicht nimmt) und gespeichert wie über das Menü.

## Module
**Kern** (`crates/mypiano-core`, in der App per `pub use mypiano_core::{…}` unter denselben Pfaden): `song`, `theory`, `bars`, `keys`, `playback`, `engine`, `input`, `midi_out`, `practice`, `hands`, `aids`, `library`, `soundfonts`, `timeline`, `ports`. **App** (Wurzelpaket): `app`, `adapters`, `display`, `ui`, `menu`, `style`, `icons`, `perf`.

| Modul | Inhalt | Abhängigkeiten |
|---|---|---|
| `song` | `Song { voices, notes, controls, beats, duration_s, info, keys }`, `SongInfo { meter, bpm }` (Taktart und Tempo am Songanfang, für die Infozeile), `Beat { time_s, bar, beat, per_bar }` (Schlagraster), `Song::chords`, `Voice { track, channel, name, program, note_count, mean_pitch }` (nur Stimmen mit Noten), `Note { midi, start_s, duration_s, velocity, voice, channel }`, `ControlEvent { time_s, channel, kind }` (Program, Controller, PitchBend), MIDI-Import inkl. Tempo-Map (Ticks → Sekunden) und Taktart, Paarung siehe [[0004-noten-paarung]], `Song::click_track` für `--sync-test`; `song::mix`: `VoiceMix`, `suggest_mix`, `Preset`, `visible_range`; `song::gm`: deutsche GM-Namen; `song::dynamics`: `Dynamics` (Stufen, flach); `song::pedal`: `PedalSpan`, `sustain_spans` | `midly`, `keys`, `theory` |
| `theory` | Namenstabelle (C, C#, D, Es, …, B, H), `note_label`; `theory::key`: `Spelling`, `Key`, `KeyMap`, `estimate` (Krumhansl-Schmuckler); `theory::chords`: `Chord`, `ChordKind`, `Profile`, `recognize`, `chord_in`, `BeatMark`, `ChordTimeline` (`build` geglättet, `per_beat`) | – |
| `bars` | `Bars` (Taktgrenzen aus `Song::beats` + Rasterende): `nearest`, `floor`, `ceil`, `next`, `prev`, `span_around` (Loop nach außen gerundet), `bar_at`, `back_target` (Ziel von ←), `bars_from` (Loop über n Takte, langer Druck auf Touch), `move_loop_edge`/`LoopEdge` (Loop-Griff rastet, mindestens ein Takt) | `song`, `playback` |
| `keys` | `KeyRange` (aus dem Tonumfang, auf Oktaven gerundet, max. A0–C8), `KeyRange::spanning` (kleinster Bereich mit weißen Rändern), `KeyLayout` (Tastenbreite aus Fensterbreite; `fit_zoomed`: mindestens 18 pt pro weißer Taste, sonst Zoom auf die Noten) | – |
| `playback` | **`Clock`-Trait** (`position`, `is_playing`, `play/pause/seek/set_speed/set_voice_gain/set_output_gain/set_loop`, `loop_span`, `is_looping`, `stalled` (Stream steht länger als `STALL_S`, Position eingefroren), alles `&self`), `LoopSpan` (`fold`, `engages_at`), `ClockAnchor` (mit aktivem Loop, `engage`), `WallClock` (ohne Ton), `VirtualClock` (headless/Tests), `SwitchClock` (Wall → Audio zur Laufzeit), `count_in` (`CountIn`, `Click`, `CountInSettings`, `pause_target`; Vorzähler, `play_counted`, `loop_passes`), `MidiEvent`, **`Sequencer`**, `Command`, `Synth`-Trait, **`Transport`** (Sequencer + Play/Pause + Tempo + lineare Position, `apply(Command)`, `render(frames)` mit Blockgrenze an B); alles rein und ohne Soundkarte testbar | – |
| `ports` | Alle Ports an einer Stelle: Re-Exporte `Clock`, `Synth`, `MidiPort`, `TimeSource` (= `engine::StreamNow`), `Wake` (= `rune::Waker`), neu `LibraryStore` (`load` → `Loaded`, `save`, `dir`, `file`; Adapter `library_file::Store`) und `KeyboardWatcher` (`spawn(feed, slot, wake)`; Adapter `midir_in::MidirWatcher`) | `playback`, `midi_out`, `engine`, `input`, `library` |
| `loudness` | `Meter`: Lautheit nach ITU-R BS.1770 (K-Filter für jede Sample-Rate, 400-ms-Blöcke, Gates −70 LUFS / −10 LU), `integrated()`; für den Lautstärke-Ausgleich der SoundFonts | – |
| `engine` | `Engine` (Inhalt des Callbacks, generisch über `Synth`, testbar mit Fake-Synth), `Master` (`soft_clip` am Ausgang), **`AudioClock`** (Clock-Implementierung: Befehle senden, Anker lesen, Vorhersage), `Published`, `StreamNow`; kein cpal, kein rustysynth | `rtrb`, `triple_buffer`, `playback` |
| `adapters` | Alles mit Gerät, Datei oder Fremdbibliothek: `cpal_output` (`start`, `start_midi` → `AudioOutput`/`MidiOutput`, Standardgerät, f32-Stream), `soundfont_synth` (`RustySynth`, `load_soundfont` → `LoadedFont`), `offline` (`render`: Song mit SoundFont über die echte Engine schneller als Echtzeit, für Messung und Tests), `font_level` (`measure`, `stamp`, `REFERENCE_LUFS`, `METHOD`), `midir_in` (Watcher-Thread), `midir_out` (`MidirPort`, `open_port`), `library_file` (`Store`: `load` mit Sicherung, `save` atomar, `default_location` nur aus `main()`; `json`: `to_json`/`from_json`, `song_key` SHA-256), `soundfont_dir` (`list`, `import`, `read_name` aus `INAM`, `reveal`), `app_files` (`copy_into`: Kopie in einen App-Ordner ohne Überschreiben), `audio_session` (nur iOS: Kategorie `Playback`) | `cpal`, `rustysynth`, `midir`, `rune-sha`, `rune-json` |
| `soundfonts` | SoundFont-Auswahl rein: `FontFile`, `pick`, `missing_instruments`, `missing_notice` (Dateizugriff in `adapters::soundfont_dir`) | `song` |
| `midi_out` | Externes Gerät: `device_song`, `live_channel`, `OutSink` (Synth mit Zeitstempeln), `spawn_sender`/`Sender` (Sende-Thread), **`MidiPort`**-Trait, `safe`, `FakePort` (midir in `adapters::midir_out`) | `rtrb`, `song`, `playback` |
| `timeline` | `Timeline` (nur sichtbare Stimmen, `note_span` = tiefste/höchste Note für den Zoom, plus geteilte `ChordTimeline`) + reine Funktion `Timeline::frame(pos) -> Frame` (Roll-Offset, Glow und Stimme pro Taste als `key_voice`, Sekunden, aktueller/nächster Akkord), `format_time`, `stop_at_end`; ohne Rune | `song`, `keys`, `theory`, `practice` |
| `display` | `LiveTargets::show` (Frame → Live-Werte, Stimme → Farbe über `VOICE_PALETTE`, inkl. Positionsmarke, `set_progress_width`), `Scrub` (Vorschau-Position beim Ziehen), `InputSide`, Thread `DisplayClock` (~120 Hz, `park` bei Pause, `wake()` nach jeder Clock-Änderung, `show(Shown)` tauscht Timeline und Live-Ziele, zeigt beim Ziehen die Vorschau) | `rune::Live`, `timeline`, `style` |
| `library` | Reines Modell: `Library`, `SongEntry`, `SongSettings`, `SongKey`, `VoiceId`, `Globals`, `SidebarChoice`, `FontLevel`/`FontStamp` (`font_by_stamp`, `font_by_hash`, `record_font`, `set_font_trim`, `gain_db`), `restore_mix`, `fitting_loop`/`fitting_position`, `Debounce`, `ago` (Datei und JSON in `adapters::library_file`); in Tests `test_support::TempDir` | `song`, `playback` |
| `input` | `parse`, `NoteMsg`, `Devices` (rein: Auswahl, Hot-Plug), `StatusSlot`, `InputFeed` (Ring der aktuellen Verbindung, Fake für Tests), `DeviceStatus` (Watcher-Thread in `adapters::midir_in`) | `rtrb` |
| `hands` | `Hand`, `Hands`, `HandSource`, `separate` (beim Import: Hand-Spuren oder eine Klavierstimme teilen), `split_auto` (Gedächtnis, Spannweite, Akkorde zusammen, Vorausschau um eine Gruppe), `report`, `Song::set_hand_split`, `suggest_split`; `hands::edits`: `HandEdits`, `SectionSplit`, `NoteHand`, `set_section_split`, `clear_section`, `toggle_note_hand`, `set_hand_edits`, `suggest_split_in`, `changed_by_split`; `color_slots`, `HandMode` (`apply`, `waits_for`, `accompanies`); rein | `song` |
| `aids` | `RampSettings`, `TempoRamp` (Tempo steigern, reine Zustandsmaschine: `pass_done`, `adopt`, `configure`), `RampStatus::text` | – |
| `practice` | `KeySet`, `Gate`, `WaitPlan::build` (Akkorde ≤ 50 ms), `Waiter` (Freigabe, Fenster, Übertrag), `judge` (Feedback); rein | – |
| `menu` | Menü Ablage (`items`: „Öffnen…“, „Zuletzt geöffnet“, „Liste leeren“) und Hilfe („Erste Schritte“, „Tastenkürzel…“), `set_german_labels` | `rune` |
| `app` | `State` und alles, was ihn ändert: `hooks` (Rune-Hooks), `scenes`, `transport`, `voices`, `open_song`, `persist`, `keyboard`, `sound` (Klangquelle, Laden im Hintergrund), `help` (Tooltips, Chip-Zustand, Info-Boxen, Erster Start), `shortcuts` (`SHORTCUTS`), `aids` (`AidsState`, Vorzähler/Tempo steigern bedienen, `poll_passes`, `aids_context`), `roll_window` (`RollWindow`: welcher Ausschnitt der Roll gemountet ist; die Items baut `ui::roll::RollItems`), `touch` (`TouchState`: Panel, Popover, Lautstärke per Tipp, Loop-Griffe, Tastatur erkannt, Unterbrechung, Hintergrund, Speicherwarnung, Songs nach `Documents/Songs`, `open_url`; alles nur mit `State::touch`); `main.rs` nur Start und Verdrahtung | alle Kernmodule, `adapters`, `rune` |
| `ui` | `ui/`: `view` mit `Metrics` (`mod.rs`), Teilmodule `toolbar`, `menus`, `progress`, `sidebar`, `roll`, `start_screen`, `keyboard`, `hint` (Tooltip/Info-Box), `welcome` (Erster Start), `shortcuts` (Übersicht), `aids` (Abschnitt „Übe-Hilfen“: Schalter, Stepper), `touch` (iPad-View nach [[ipad-touch]]: Leiste in Stufen `TouchBar`, Fortschrittsleiste mit Griffen, Panel, Tempo-Popover, `big_slider`; gemeinsame Bausteine über `Ctl::DESK`/`Ctl::TOUCH`); `view` mit `Metrics` (alle Maße aus Fenstergröße), `toolbar` (Gruppen Datei, Wiedergabe, Ansicht; Icon-Buttons, „Aa“, Seitenleisten-Toggle), `progress_row`/`progress_bar` (Taktstriche, Loop-Bereich, gespielter Teil, Positionsmarke, „Loop T. a–b“, `on_drag`), `voice_panel` (Zähler, Presets als Segment-Control, scrollende Liste mit Farbpunkt, gekürztem Namen + Tooltip, Icon-Schaltern Sehen/Hören, Lautstärke-Regler), `voice_rail` (eingeklappt: Farbpunkte), `note_roll` (Führungslinien, Balken, Streifen ab Stimme 17 via `stripe_bands`, Notennamen ab 22 × 24 pt, Akkord-Markierungen, Hinweise), `start_screen`/`recent_row` (statt der Roll ohne Song), `chord_bar`, `keyboard`, Drop-Ziel fürs ganze Fenster; nur Aufbau, keine Logik | `rune`, `rune-kit`, `style`, `icons` |
| `style` | Design-Tokens: Farben (`u32`), Radien, Schriftstile, Maße, `VOICE_PALETTE` (16), `voice_rgb`, `is_striped`, `bar_rgb`, `note_label_rgb`, `note_name_fits`, `is_narrow`, WCAG-Kontrast | `rune` (nur `Color`, `TextStyle`) |
| `icons` | SVG-Icons (16-pt-Raster): Ordner, Zum Anfang, Play, Pause, Loop, Auge (durchgestrichen), Lautsprecher (durchgestrichen), Seitenleiste | `rune` |
| `perf` | Messpunkte für `scripts/perf.sh`, nur mit `MYPIANO_PERF=DATEI` aktiv (JSON-Zeilen): `CallbackStats` (Histogramm im Audio-Callback, allokationsfrei, `StreamProbe` meldet beim Stream-Ende), `frame` (für `App::on_frame_encoded`), `display_tick`, `event`, 1-Hz-Sampler, `quit`; siehe [[performance]], [[0021-messpunkte-und-budgets]] | `rune` (nur `FrameEncoded`) |

## Headless & Tests
- **Kommandozeile (`cli`):** `main` prüft zuerst: `--help`/`-h` und `--version`/`-V` direkt aus `std::env::args` (sonst beantwortete Rune `--help` in Debug-Builds selbst), dann alles, was Rune nicht kennt (`rune::extra_args()`), gegen die eigenen Schalter (`--song PFAD`, `--soundfont PFAD`, `--sync-test`, `--chords`, `--hands`; `-psn_…` von macOS wird ignoriert). Unbekannt oder Wert fehlt → Meldung mit der Liste auf stderr, Exit-Code 2, kein Fenster (Test `tests/cli.rs` startet die echte Binary, mit Temp-Bibliothek und Abbruch nach 10 s). Im Release ohne `rune/tooling` sind auch Runes Schalter (`--snap` …) unbekannt und brechen ab, statt ein Fenster zu öffnen.
- Rune ruft `poll(state, t, tx)` mit **virtueller Zeit** auf, wenn headless gerendert wird (`--snap … --at 2`). Headless (`rune::is_headless()`) nutzt der State einen `VirtualClock`, `poll` setzt dessen Zeit auf `t` und ruft dieselbe reine Funktion wie der Thread. So bleiben Snapshots und Tests deterministisch. Im Fenster gibt `poll` immer `false` zurück.
- `Clock` als Trait: `AudioClock` (mit Ton), `WallClock` (ohne Ton) und `VirtualClock` (Tests, Snapshots). `WallClock` und `VirtualClock` sind derselbe `ClockAnchor` mit anderer Zeitquelle. Die `AudioClock` wird mit Fake-Uhr und Fake-Synth getestet (`engine::tests`), ohne Soundkarte.
- `cargo test` testet beide Crates (`default-members`). Test-Helfer des Kerns, die App-Tests brauchen (`Song::load`, `Voice::for_test`, `FakeKeyboard::up`, `library::tests`, `timeline::tests`), stehen hinter dem Feature `test-support`, das die App nur in `[dev-dependencies]` einschaltet. Test-Assets im Kern: `concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/…")`.
- Bibliothek in Tests: immer `TempDir` (`test_support`) oder gar kein Store. `Store::default_location()` ruft nur `main()` auf (Test `library_location_is_only_decided_in_main`). Die Test-Runtime ruft `poll` nach `rt.update` erst im nächsten Frame (im Fenster im selben Frame), deshalb folgt in den Tests jeder Änderung ein `rt.frame(0.0)` (`change`).
- Scenes: `start` (Startbildschirm mit Beispielen), `hands` (Übemodus „Rechte Hand“, pausiert bei 20 s; mit `--song "assets/midi/bohemian rhapsody piano solo.mid"`), `review` (1:41, Loop um die Position an; für Bohemian Rhapsody, siehe [[ui-redesign]]), `later` (pausiert bei 2 s), `chords` (pausiert bei 17 s, in test.mid mitten in C-Dur), `playing` (spielt ab 0), `slow` (50 %), `no-audio` (Hinweis ohne SoundFont), `loop` (Loop 4–8 s an, Position 5 s); Schritt 14: `welcome` (Erster Start), `info` (Rechte Hand mit offener Info-Box; mit Piano-Solo), `shortcuts`, `hint` (Tooltip an der Sanduhr), `chip-presskey`, `chip-loading`, `chip-lost`; Schritt 15: `count-in` (Vorzähler 1 Takt, spielt, Position −2 s), `aids` (Loop T. 1–2, Vorzähler je Durchlauf, Tempo steigern bei Durchlauf 3 · 70 %), `aids-noloop` (Tempo steigern ausgegraut, Tooltip); Schritt 16 (mit `--song "assets/midi/bohemian rhapsody piano solo.mid"`): `marks` (Rechte Hand bei 7 s, drei Akkordwechsel), `volume-hover` (Regler in der Zeile unter der Maus, Seitenleiste auch schmal offen; z. B. mit `--size 960x640`), `no-marks`; Schritt 18 (mit `--song "assets/midi/Queen - Bohemian Rhapsody.mid"`): `hand-section` (Rock-Teil im Loop mit Trennpunkt G3, eine Note umgesetzt, Rechte Hand, 3:50). Anderer Song: `--song PFAD`. Beispiel: `cargo run -- --snap target/b.png --scene playing --at 30 --song "assets/midi/….mid"`. Fenstergröße: `--size 1440x900`. Die Test-Runtime läuft mit 1440×900 (breit, Seitenleiste offen); Resize im Test mit `rt.set_viewport`.
- Mit echter SoundFont/Gerät (ignorierte Tests): `MYPIANO_SOUNDFONT=… cargo test -- --ignored --nocapture` rendert offline (`real_soundfont_makes_sound`) und misst die AudioClock am echten Gerät, **stumm** (leerer Song, `real_device_clock_runs_in_real_time`).
- **Sync hören:** `cargo run -- --sync-test [--soundfont PFAD]` spielt statt des Songs einen Klick pro Sekunde (Woodblock, jeder vierte höher) und druckt jede Sekunde Puffergröße, Latenz und Latenz-Ausgleich. Klick und Aufleuchten der Taste müssen zusammenfallen. Mit einem MIDI-Ausgang als Klangquelle (Menü) den Latenz-Ausgleich nach Gehör mit ↑/↓ (Shift: ±10 ms) einstellen; der Wert steht groß im Fenster. Snapshot: `--snap target/sync.png --scene sync`.
- **Echtes MIDI-Gerät (hörbar):** `MYPIANO_MIDI_SAFE=1 MYPIANO_MIDI_OUT="MB PRO.DX" cargo test -- --ignored --nocapture real_midi` schickt vier Klicks (nur mit Sicherheitsfilter) und zählt Echos am gleichnamigen Eingang.
- **Loop am echten Gerät (hörbar):** `MYPIANO_SOUNDFONT=… cargo test --release -- --ignored --nocapture real_device_loop` spielt die Klick-Spur mit Loop 2–4 s, 10 Durchläufe bei 100 %, 3 bei 25 %, und tastet die `AudioClock` mit ~500 Hz ab: nie hinter B, rückwärts nur beim Umbruch, größte Abweichung vom gleichmäßigen Lauf gemessen 0,02 ms (MacBook-Lautsprecher, 512 Frames, 14 ms Latenz).
- Test `playback_does_not_rebuild_the_view` zählt `view()`-Aufrufe während 2 s Wiedergabe: müssen 0 sein. `toggling_a_voice_while_playing_keeps_the_position` prüft, dass ein Schalter die Uhr nicht anfasst und die neue Roll sofort an der Position steht.
- Testdateien aus `examples/make_test_mid.rs`: `test.mid` (Format 1, ohne Program Changes, am Ende eine Akkordfolge C – Am – F – G7) und `test-format0.mid` (Format 0, vier Kanäle inkl. Schlagzeug). Aus `examples/make_dynamics_mid.rs`: `test-dynamics.mid` (Klavier mit Crescendo, Decrescendo, betonten Noten, pp und Pedal inkl. Nachtreten und Halbpedal, dazu flache Streicher; [[dynamics]]).
- Noten außerhalb von A0–C8 haben keine Taste und werden (mit Log-Zeile) nicht gezeichnet; alle anderen liegen im Bereich, weil er aus den Noten folgt.

## Offene Punkte
- Ob die Display-Clock ein eigener Thread bleibt oder an Runes Frame-Takt hängen kann (`App::on_frame_drawn`). Eigener Thread umgesetzt; Rendering-Messung siehe [[rune-notes]] (kein `memo` nötig).
- ~~SoundFont: Auswahl und Lizenz~~ → [[0005-soundfont]]. Im App-Bundle weiter aus Application Support, nicht mitgeliefert ([[0010-app-bundle]]). Offen: beim ersten Start laden, falls die App einmal weitergegeben wird.
- „Lädt Klänge…“ stand mit Rune `16f6bb7` bis ~1 s zu lange (verspäteter Wake beim Start); mit `4434ae9` nachgemessen 0–50 ms (einmal 116 ms) zwischen „Laden fertig“ und `poll`, also erledigt (siehe [[rune-notes]]).
- Die SoundFont lädt im Hintergrund, der Song in `init` bzw. beim Öffnen synchron im UI-Thread (bisher schnell, Bohemian Rhapsody 51 KB). ~~Song wechseln per Command an den Audio-Thread~~ → neuer Stream mit gecachter SoundFont, siehe *Stimmen & Spurwahl*.
- Gerätewechsel (Kopfhörer ab/an): cpal folgt beim Standardgerät selbst, die Latenz wird pro Callback neu gemeldet. Fällt der Stream ganz aus (keine Puffer mehr), friert die Position nach `STALL_S` = 0,25 s ein, statt stumm weiterzulaufen, und `Clock::stalled` meldet es; auf allen Plattformen ([[0025-ton-waechter-stehender-stream]]). Auf dem iPad hält die App dann an und zeigt einen Hinweis; am Mac/Windows noch kein Umschalten auf `WallClock` und kein Hinweis (offen).
- ~~Tasten-Glow einfarbig~~ → Farbe der Stimme (`live_fill`).
- ~~Spuren in Melodie/Begleitung aufteilen, Format 0 nach Kanal~~ → Stimmen, siehe *Stimmen & Spurwahl*. ~~Hände einer Klavierstimme trennen~~ → *Hände trennen*. Offen: mehrere Klavierstimmen ohne Hand-Namen (z. B. Format 0 mit RH/LH auf zwei Kanälen ohne Namen) werden nicht als Hände erkannt.
- Melodie-Regel (höchste mittlere Tonhöhe) kann an kurzen hohen Effekt-Stimmen scheitern; bisher nicht beobachtet (Bohemian Rhapsody hat ein Klavier, dort greift sie nicht).
- Spielen zwei sichtbare Stimmen dieselbe Taste gleichzeitig, liegen ihre Balken übereinander (die später gezeichnete Stimme oben).
