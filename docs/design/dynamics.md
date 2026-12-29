# Dynamik und Pedal

> Stand 29.12.2026: Bestandsaufnahme und Plan, noch nichts umgesetzt außer den Belegtests in `crates/mypiano-core/src/playback/tests/dynamics.rs`. Bei der Umsetzung ein ADR schreiben (Normierung, Flach-Erkennung, Pedal beim Anhalten).

## 1. Wiedergabe heute (geprüft)

### Velocity: kommt unverändert an
- Jede Klangquelle (SoundFont und MIDI-Ausgang) bekommt ihren Sequencer aus `midi_out::mixing_sequencer` (`cpal_output.rs` beide Wege), also im CC7-Modus (`Sequencer::with_channel_volume`). `note_on` skaliert dort die Velocity mit 1.0; die Lautstärke pro Stimme geht über CC7 (`round(CC7 des Songs × Gain)`).
- Das gilt auch beim neuen Anschlag nach einem Sprung (`strike_held`), am Loop-Anfang, nach dem Vorzähler und nach dem Halten im Warte-Modus. Am MIDI-Ausgang steht die Velocity byte-genau im NoteOn (`OutSink` begrenzt nur auf 1–127).
- Velocity 0 kommt nie vor: Der Import macht aus NoteOn/0 ein NoteOff.
- Nebenbefund: Die Loslass-Velocity der Datei geht beim Import verloren, NoteOff geht immer mit 64 raus. Für beide SoundFonts egal (rustysynth wertet sie nicht aus), für manche Hardware nicht. Kein Handlungsbedarf.
- Der nicht skalierende Zweig von `Sequencer::note_on` (Gain über Velocity) läuft nur noch in Tests. Beim Umsetzen den Doc-Kommentar von `set_voice_gain` („wirkt über die Velocity“) berichtigen.

Test: `velocity_reaches_every_sound_source_unchanged` (Velocities 1–127 in zwei Stimmen, Gain 50 %, Sprung, Loop-Umbruch, Bytes am Ausgang).

### Pedal: wird gespielt, beim Anhalten aber nicht gelöst
Der Import übernimmt alle Controller 0–119, also auch CC64 (Haltepedal), CC66 (Sostenuto) und CC67 (Leise-Pedal). `device_song` verteilt sie auf die Kanäle aller Stimmen, die vom Quellkanal kommen; beide Hände einer Klavierstimme bekommen also das Pedal.

| Lage | Verhalten | Bewertung | Test |
|---|---|---|---|
| Abspielen | CC64/66/67 in Song-Reihenfolge an Synth und Ausgang | ✅ | `pedal_controllers_are_played` |
| Sprung (spielend oder im Stand), Play | `Reset` löst das Pedal (rustysynth `Channel::reset`, am Gerät CC121 vor CC123), danach alle Regler bis zur Stelle nachgespielt: Das Pedal steht an der Zielstelle richtig | ✅, aber siehe P4 | `seek_restores_the_pedal_at_the_target` |
| Loop-Umbruch, Pedal ändert sich in [A, B) | Noten los, dann CC64 auf den Stand vor A | ✅ | `loop_wraps_cleanly_at_b` (bestehend) |
| **P1** Pause, Haltepunkt im Warte-Modus | NoteOff + All Notes Off, **CC64 bleibt unten**. Getretene Noten klingen in der Pause weiter (rustysynth: `Voice::release_if_necessary` wartet auf `hold_pedal`; am Gerät gilt All Notes Off wie NoteOff, das Pedal hält auch dort). Beim Halten im Warte-Modus schlägt `restrike_held` die Töne außerdem neu an, während die alten noch klingen | ❌ | `pause_and_hold_leave_the_pedal_down_today` |
| **P2** Loop-Umbruch, Pedal über den ganzen Loop unten | Kein CC64 beim Umbruch: Die an B losgelassenen Noten klingen in den Loop-Anfang hinein | ❌ | `wrap_keeps_a_held_pedal_down_today` |
| **P3** Stimme stumm schalten | NoteOff, CC7 bleibt beim Wert des Songs (Kanal ohne hörbare Stimme), CC64 bleibt: Gehaltene Töne klingen aus, statt zu verstummen | ❌ (klein) | `muting_a_voice_under_the_pedal_lets_it_ring_today` |
| **P4** Sprung | Schickt **jedes** Treten seit dem Anfang, nicht nur den letzten Wert. Bei Dateien mit vielen Reglern (Pedal, CC11-Kurven, Halbpedal) ist das ein Schwall an Nachrichten; am MIDI-Ausgang kann der Ring (16 384) überlaufen (`OutSink::dropped`) | ⚠️ | ebd. (`len() == 4`) |
| **P5** CC66/CC67 mit SoundFont | rustysynth wertet nur CC64 aus, 66 und 67 ignoriert es (`synthesizer.rs`, `process_midi_message`). Am MIDI-Ausgang kommen sie an | ⚠️ | `pedal_controllers_are_played` (Ausgang) |
| Prüfläufe mit `MYPIANO_MIDI_SAFE=1` | Der Filter lässt nur CC 0/7/11/32/123 durch, das Pedal also nicht | Absicht? | – |

Die Tests zu P1–P4 halten das **heutige** Verhalten fest; wer es behebt, dreht die Erwartung um.

### Testdateien: keine hat ein Pedal, keine hat echte Dynamik
Ausgewertet mit dem Import der App (Velocity pro Stimme: p10–p90, Streuung):

| Datei | Velocity | CC64 |
|---|---|---|
| `test.mid` | je Stimme ein einziger Wert (60–90) | – |
| `test-format0.mid` | je Stimme ein einziger Wert (70–100) | – |
| Bohemian Rhapsody (voll, privat) | Klavier rechts 114–123, links 116–123 (24 Werte, einzelne Ausreißer bis 18); fast alle Stimmen 110–125 | – |
| Bohemian Rhapsody Piano Solo (privat) | alle 754 Noten genau 50 | – |

Für die Umsetzung braucht es eine eigene Testdatei mit Dynamik und Pedal (selbst erzeugt, z. B. `assets/midi/test-dynamics.mid`: Crescendo, Akzente, Pedal mit Nachtreten, Halbpedal-Werte), dazu eine private echte Klavieraufnahme (Disklavier-/E-Piano-Mitschnitt).

## 2. Was klanglich ankommt (Velocity-Stufen)
Ausgelesen mit rustysynth 1.3.8 (gleiche Version wie die App), Preset Bank 0/Programm 0, Tasten C2, C4, C6:

| SoundFont | Velocity-Zonen | Samples pro Zone |
|---|---|---|
| **GeneralUser GS** Grand Piano | **8**: 0–49, 50–65, 66–79, 80–91, 92–101, 102–110, 111–119, 120–127 (Bright Grand ebenso 8) | **ein** Sample pro Taste für alle Zonen; die Zonen unterscheiden sich nur in Dämpfung (0–8 dB) und Filter. Es sind also 8 Klangfarben-Stufen aus einer Aufnahme |
| **Salamander Grand Piano V3** | **16**: 1–26, 27–34, 35–36, 37–43, 44–46, 47–50, 51–56, 57–64, 65–72, 73–80, 81–88, 89–96, 97–104, 105–112, 113–120, 121–127 | eigene Stereo-Aufnahme pro Zone (`C4v1`…`C4v16`, L/R) |

Dazu rechnet rustysynth bei jeder Note die Lautstärke stufenlos: **Gain = 40·log₁₀(v/127) dB** (`voice.rs`): 127 → 0 dB, 100 → −4 dB, 64 → −12 dB, 32 → −24 dB. SF2-Modulatoren liest rustysynth nicht (`zone_info.rs` parst sie nur), auch nicht den Standard „Velocity → Filter“; die Klangfarbe ändert sich also nur über die Zonen der SoundFont.

Folgerungen:
- Unterschiede unter etwa 3 dB (z. B. 114 gegen 123: 1,3 dB) hört man kaum. Für die Anzeige genügen **5 Stufen**; feiner würde Zufallsschwankungen („Humanize“) zeigen.
- Mit Salamander klingt jede Stufe auch anders (eigene Aufnahme ungefähr alle 8 Werte), mit GeneralUser vor allem lauter/leiser und etwas dunkler/heller.
- Externes Gerät (MB PRO.DX): Zonen unbekannt, beim Hörtest prüfen.

## 3. Plan: Wiedergabe richtigstellen (Teil 1, zuerst)
Klein, alles im Kern (`playback::Sequencer`/`Transport`), echtzeitsicher (feste Arrays):
1. **Pedal-Stand pro Kanal mitführen** (`[u8; 16]` für 64, 66, 67, gesetzt in `control`, bei `Reset` zurück).
2. **P1:** `release_all` in Pause und Haltepunkt schickt danach für jeden Kanal mit Pedal ≥ 64 (bzw. 66/67 ≠ 0) den Wert 0. Play macht ohnehin `seek` und stellt das Pedal wieder her. `restrike_held` schickt vor dem Anschlag den Pedal-Stand der Stelle.
3. **P2:** Der Umbruch stellt das Haltepedal **immer** her: erst CC64 = 0 (Noten aus, wie ein Pianist, der beim Zurückspringen abhebt), dann der Wert bei A, dann der neue Anschlag.
4. **P3:** Gain → 0: Hat der Kanal keine hörbare Stimme mehr, CC64 = 0; zurück auf > 0: Pedal-Stand der Stelle schicken.
5. **P4 (danach, eigener Schritt):** Beim Sprung pro Regler-Slot nur den letzten Wert schicken (die Slot-Tabelle aus `set_loop` gibt es schon); RPN/NRPN-Folgen (`is_parameter_controller`) weiter vollständig in Reihenfolge.
6. **P5 (optional):** Leise-Pedal im SoundFont-Adapter `RustySynth` nachbilden (Velocity neuer Noten des Kanals × 0,8, solange CC67 ≥ 64). Sostenuto bleibt aus (selten in Dateien).
7. Den Filter von `MYPIANO_MIDI_SAFE` um CC64 erweitern (harmlos, sonst hört man das Pedal im Prüflauf nicht).

Tests: die vier „…_today“-Tests umdrehen, dazu je ein Test mit echtem Ablauf (Play → Pause → Play, Halten → Weiter).

## 4. Plan: Anzeige (Teil 2)

### Kern (rein, `crates/mypiano-core`)
- **`song::dynamics`**, `Dynamics::analyze(&Song) -> Dynamics`, beim Import berechnet:
  - **Gruppen:** Die Stimmen einer Klavierstimme (beide Hände) werden gemeinsam ausgewertet, sonst jede Stimme für sich. Gemeinsam, damit die meist leisere linke Hand nicht auf dieselbe Helligkeit hochgerechnet wird.
  - **Stufe pro Note** `level: Option<u8>` (0–4, etwa pp/p/mf/f/ff): relativ in der Gruppe, Grenzen aus den Perzentilen 10/30/70/90 der Velocities in dB (`40·log₁₀`). Relativ, weil Dateien sehr verschiedene Bereiche nutzen (Bohemian Rhapsody fast nur 110–125): Absolut wäre dort alles „ff“.
  - **Flach-Erkennung pro Gruppe** (dann `level = None` für die ganze Gruppe): flach, wenn die **Streuung der Takt-Mediane** (p90 − p10, in dB) unter **3 dB** liegt. Takt-Mediane statt Einzelnoten, damit „Humanize“ (zufällig ±10 pro Note) als flach gilt, ein echtes Crescendo über Takte aber nicht. Ohne Taktraster: Mediane über 2-s-Fenster. Akzente in einem flachen Stück (einzelne Note ≥ 6 dB über dem Takt-Median) als spätere Erweiterung, nicht im ersten Wurf.
  - Erwartung mit den Testdateien: alle vier flach (Bohemian Klavier p10–p90 = 1,3 dB, Piano Solo 0 dB). Schwellen mit der eigenen Testdatei und einer echten Aufnahme kalibrieren und als Tests festhalten.
- **`song::pedal`**, `PedalTimeline::from_song(&Song)`: pro Quellkanal Spannen `{ start_s, end_s }` mit CC64 ≥ 64 (Schwelle wie rustysynth). Nachtreten (hoch und wieder runter in < 150 ms) bleibt als eigene Spanne mit Lücke erhalten, damit es zu sehen ist. Werte 1–126 merken (Halbpedal), zunächst nur als „unten/oben“ zeigen. `for_voices(&[usize])` liefert die Spannen der Kanäle der gezeigten Stimmen; leer = keine Pedal-Anzeige.
- Beides allokiert nur beim Laden, nichts pro Frame.

### App und Darstellung
- **(a) Helligkeit:** `RollNote` bekommt `level: Option<u8>`. `style::dynamic_bar_rgb(fill, level)` verschiebt die Helligkeit der Stimmfarbe in OKLCH um −0,10 / −0,05 / 0 / +0,05 / +0,10 (Werte am Snapshot abstimmen). Regeln:
  - **Blasse Noten** (`look.faded`, die Hand, die die App spielt) bekommen keine Dynamik: blass bleibt das eindeutige Zeichen für „nicht du“.
  - Die dunkelste Stufe muss klar heller bleiben als „blass“ (Test: Kontrast dunkelste Stufe gegen die blasse Variante ≥ 1,3 : 1, für alle Stimmfarben und Hände, auch Schwarztasten mit `HAND_BLACK_KEY_DARKEN`).
  - Notennamen behalten ≥ 4,5 : 1 (`note_label_rgb` wählt hell/dunkel, Test über alle Stufen wie `LABEL_MIN_CONTRAST`).
  - Streifen (`is_striped`) und Rand „von Hand gesetzt“ bleiben unverändert.
- **(b) Pedal-Spur:** eine schmale Spur (≈ 6 pt) am **rechten** Rand der Roll; der linke Rand gehört den Akkord-Etiketten. Teil der Roll-Ebene als eigene Elemente in `RollItems` (wie die Akkord-Markierungen), läuft also über `virtual_items` mit, ohne `view()` pro Frame. Gezeichnet: gefüllter Balken, solange getreten, Lücke beim Nachtreten. Dazu an der Klaviatur rechts ein kleines Pedal-Zeichen, das leuchtet, solange das Pedal an der aktuellen Position unten ist (`Live`-Deckkraft, gesetzt vom Display-Clock-Thread wie die Tasten-Glows; Spannen per Binärsuche). Ohne CC64 in den gezeigten Stimmen: weder Spur noch Zeichen.
- **(c) Automatisch weglassen:** Ist eine Gruppe flach, zeigen ihre Noten die Grundfarbe. Hat der Song keine einzige nicht flache Gruppe, ist die Dynamik ganz aus.
- **Menü „Aa“**, nach „Akkorde in der Roll“, zwei globale Schalter (Standard an, gespeichert in `globals` wie `chord_marks`, alte Bibliotheken bekommen „an“):
  - „Dynamik (Anschlagstärke)“ / „Dynamics (note velocity)“
  - „Pedal“ / „Sustain pedal“
  - Ohne Wirkung im aktuellen Song bleibt der Eintrag wählbar und sagt warum (Leitregel 1 aus [[ux-pass-2]], native Menüs haben keine Tooltips): „Dynamik (in dieser Datei kaum Unterschiede)“ / „Dynamics (flat in this file)“, „Pedal (nicht in dieser Datei)“ / „Sustain pedal (not in this file)“.
  - Texte nur in `src/i18n/menus.rs` (DE und EN nebeneinander), Ids `dynamics`, `pedal` in `view_menu`/`pick_view_menu`. Prüfen, ob die Hervorhebung des Aa-Knopfs (`labels_on` in `toolbar.rs`/`touch.rs`) die neuen Schalter mitzählen soll (Vorschlag: nein, sie gilt den Beschriftungen).
- **Szenen/Snapshots:** `dynamics` (Testdatei mit Crescendo und Pedal), `dynamics-flat` (Piano Solo, privat); `scripts/snapshots.sh` um beide erweitern. Headless-Test: Menüschalter schaltet Farben und Spur, ohne dass die Roll während der Wiedergabe neu gebaut wird (`playback_does_not_rebuild_the_view` bleibt grün).
- **Kosten:** Farben entstehen beim Bauen der Roll; die Spur sind wenige Elemente pro Fenster. Im Fenster mit `scripts/perf.sh` gegenmessen.

### Reihenfolge
1. Teil 1 (P1–P3, Punkt 7), Tests, Hörtest mit SoundFont und MB PRO.DX.
2. Testdatei `test-dynamics.mid` erzeugen (Generator als Test oder Skript, eigene Noten), Kern `dynamics` + `pedal` mit Tests.
3. Helligkeit, Menü, Texte, Bibliothek, Snapshots.
4. Pedal-Spur und Pedal-Zeichen, Snapshots, Prüflauf im Fenster.
5. P4, P5 nach Bedarf.

## 5. Ausblick: Rückmeldung zur Anschlagstärke (nur Skizze)
- **Grundlage ist da:** `input::parse` liefert die Velocity des Keyboards schon (`NoteMsg { key, velocity }`), der Warte-Modus kennt die Zielnote. **CC64 vom Keyboard** wird heute nicht gelesen: Die eigenen Töne über die App klingen ohne Pedal. Erster Schritt also: CC64 vom Eingang parsen und an den eigenen Synth geben.
- **Vergleich relativ, nicht absolut:** Die Spieler-Velocity wird wie der Song normiert (Stufe 0–4) und mit der Stufe der Zielnote verglichen. Rückmeldung pro Note an der Taste/Note (zu leise · passt · zu laut, ±1 Stufe gilt als „passt“), pro Durchlauf eine kleine Kurve „Soll gegen gespielt“ über die Takte. Nur bei nicht flachen Songs. Im Warte-Modus nie als Bedingung (die Wiedergabe wartet nicht auf die richtige Lautstärke), nur als Anzeige.
- **Kalibrierung pro Keyboard:** Keyboards liefern für denselben Anschlag sehr verschiedene Werte (Anschlagkurve, oft am Gerät umschaltbar: leicht/normal/schwer). Kurzer Ablauf: je 8 Anschläge „so leise wie möglich“, „normal“, „kräftig“ → p10/p50/p90 des Spielers → stückweise lineare Abbildung auf die normierte Skala. Gespeichert pro Gerätename in `globals` (wie `keyboard`), mit „Neu kalibrieren“ im Menü Eingabe. Ohne Kalibrierung: Standardkurve und ein Hinweis, dass die Rückmeldung ungenau ist.
- **Pedal-Rückmeldung:** In der Pedal-Spur neben dem Soll eine zweite, schmale Spur „du“. Abweichungen (zu spät nachgetreten, vergessen zu lösen) als Markierung.
- Kern: `practice::dynamics` (rein: Normierung, Vergleich, Kalibrierung), App: Kalibrier-Dialog, Anzeige. Erst angehen, wenn Teil 2 mit echten Aufnahmen überzeugt.
