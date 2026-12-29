# Dynamik und Pedal

> Stand 29.12.2026: Teil 1 (Wiedergabe) umgesetzt, siehe [[0027-pedal-beim-anhalten]]; Teil 2 (Testdatei) umgesetzt; Teil 3 (Anzeige) umgesetzt, Abweichungen vom Plan in Abschnitt 4 unter „Umgesetzt“. Tests: `crates/mypiano-core/src/playback/tests/dynamics.rs`, `crates/mypiano-core/src/song/dynamics.rs`, `crates/mypiano-core/src/song/pedal.rs`, `src/adapters/tests.rs`, `src/app/tests/dynamics.rs`.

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
| Sprung (spielend oder im Stand), Play | `Reset` löst das Pedal (rustysynth `Channel::reset`, am Gerät CC121 vor CC123), danach die Regler der Stelle hergestellt: Das Pedal steht an der Zielstelle richtig | ✅ | `seek_restores_the_pedal_at_the_target` |
| Loop-Umbruch, Pedal ändert sich in [A, B) | Noten los, dann CC64 auf den Stand vor A | ✅ | `loop_wraps_cleanly_at_b` (bestehend) |
| **P1** Pause, Haltepunkt im Warte-Modus | War: NoteOff + All Notes Off, CC64 blieb unten, getretene Töne klangen in der Pause weiter (rustysynth: `Voice::release_if_necessary` wartet auf `hold_pedal`; am Gerät gilt All Notes Off wie NoteOff). **Jetzt:** nach den NoteOffs Pedal 0, Play bzw. Weiterspielen stellt es vor dem Anschlag wieder her | ✅ | `pause_lifts_the_pedal_and_play_restores_it`, `hold_lifts_the_pedal_and_release_restores_it` |
| **P2** Loop-Umbruch, Pedal über den ganzen Loop unten | War: kein CC64, die an B losgelassenen Töne klangen in den Loop-Anfang. **Jetzt:** lösen, dann Stand bei A. rustysynth sah „hoch, sofort runter“ nicht (Pedal erst beim nächsten Block geprüft): Der Adapter stellt das Treten um einen Block zurück (`PedalDefer`) | ✅ | `wrap_lifts_a_held_pedal_and_restores_it_at_a`, `real_soundfont_wrap_releases_pedalled_notes` (mit SoundFont) |
| **P3** Stimme stumm schalten | War: CC64 blieb, gehaltene Töne klangen aus. **Jetzt:** Ist der Kanal ganz stumm, Pedal 0 und kein Treten mehr; beim Einschalten der Stand der Stelle | ✅ | `muting_a_voice_lifts_its_pedal_and_unmuting_restores_it` |
| **P4** Sprung | Schickt **jedes** Treten seit dem Anfang, nicht nur den letzten Wert. Bei Dateien mit vielen Reglern (Pedal, CC11-Kurven, Halbpedal) ist das ein Schwall an Nachrichten; am MIDI-Ausgang kann der Ring (16 384) überlaufen (`OutSink::dropped`) | ✅ jetzt nur der letzte Wert pro Regler, RPN/NRPN-Folgen vollständig | `seek_restores_the_pedal_at_the_target`, `seek_keeps_parameter_sequences_whole` |
| **P5** CC66/CC67 mit SoundFont | rustysynth wertet nur CC64 aus, 66 und 67 ignoriert es (`synthesizer.rs`, `process_midi_message`). Am MIDI-Ausgang kommen sie an. **Bleibt so** (Entscheidung 29.12.2026): Sostenuto und Leise-Pedal sind in Dateien selten; mit SoundFont klingen sie nicht | dokumentiert | `pedal_controllers_are_played` (Ausgang) |
| Prüfläufe mit `MYPIANO_MIDI_SAFE=1` | Der Filter lässt nur CC 0/7/11/32/123 durch, das Pedal also nicht | Absicht? | – |

Das Keyboard-Pedal (CC64 vom MIDI-Keyboard) geht jetzt an den eigenen Synth, wenn „Meine Töne über die App spielen“ an ist (`keyboard_sustain_reaches_the_live_synth_only_when_wanted`, `keyboard_sustain_pedal_reaches_the_clock`).

### Testdateien: keine hat ein Pedal, keine hat echte Dynamik
Ausgewertet mit dem Import der App (Velocity pro Stimme: p10–p90, Streuung):

| Datei | Velocity | CC64 |
|---|---|---|
| `test.mid` | je Stimme ein einziger Wert (60–90) | – |
| `test-format0.mid` | je Stimme ein einziger Wert (70–100) | – |
| Bohemian Rhapsody (voll, privat) | Klavier rechts 114–123, links 116–123 (24 Werte, einzelne Ausreißer bis 18); fast alle Stimmen 110–125 | – |
| Bohemian Rhapsody Piano Solo (privat) | alle 754 Noten genau 50 | – |

Dafür gibt es seit Teil 2 die eigene Testdatei `assets/midi/test-dynamics.mid` (`cargo run --example make_dynamics_mid`, 16 Takte, 32 s): eine Klavierspur „Piano“ mit beiden Händen (die App trennt sie automatisch) mit Crescendo (Takt 1–4, rechts 30 → 110), Decrescendo (5–8), betonten Einsen (9–12, 115 gegen 60) und pp (13–16, 34/36); Pedal mit Nachtreten an jedem Taktstrich (1–8), ohne Pedal (9–12), lang mit schnellem Nachtreten (31 ms) und Halbpedal 70 (13–16). Dazu eine flache Streicherspur (immer 80). Tests: `test_dynamics_mid_*` in `playback/tests/dynamics.rs`. Für die Feinabstimmung der Flach-Erkennung bleibt eine private echte Klavieraufnahme (Disklavier-/E-Piano-Mitschnitt) wünschenswert.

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

## 3. Wiedergabe richtigstellen (Teil 1, umgesetzt)
Klein, alles im Kern (`playback::Sequencer`/`Transport`), echtzeitsicher (feste Arrays):
1. **Pedal-Stand pro Kanal mitführen** (CC64 und CC66, Song-Stand und Gesendetes, gesetzt in `control`, bei `Reset` zurück). CC67 hält nichts und läuft normal mit.
2. **P1:** `release_all` in Pause und Haltepunkt schickt danach für jeden Kanal mit Pedal ≥ 64 (bzw. 66/67 ≠ 0) den Wert 0. Play macht ohnehin `seek` und stellt das Pedal wieder her. `restrike_held` schickt vor dem Anschlag den Pedal-Stand der Stelle.
3. **P2:** Der Umbruch stellt das Haltepedal **immer** her: erst CC64 = 0 (Noten aus, wie ein Pianist, der beim Zurückspringen abhebt), dann der Wert bei A, dann der neue Anschlag.
4. **P3:** Gain → 0: Hat der Kanal keine hörbare Stimme mehr, CC64 = 0; zurück auf > 0: Pedal-Stand der Stelle schicken.
5. **P4:** Beim Sprung pro Regler-Slot nur den letzten Wert schicken (die Slot-Tabelle aus `set_loop` gibt es schon); RPN/NRPN-Folgen (`is_parameter_controller`) weiter vollständig in Reihenfolge.
6. **P5:** nicht umgesetzt, nur dokumentiert (siehe Tabelle).
7. Offen: Den Filter von `MYPIANO_MIDI_SAFE` um CC64 erweitern (sonst hört man das Pedal im Prüflauf nicht).
8. Dazu: CC64 vom MIDI-Keyboard an den eigenen Synth (siehe oben).

Tests: die vier Befund-Tests umgedreht, dazu je ein Test mit echtem Ablauf (Play → Pause → Play, Halten → Weiter).

## 4. Anzeige (Teil 3, umgesetzt)

### Umgesetzt (Abweichungen vom Plan unten)
- **Stufen:** 5 Stufen (`LEVELS`), Lage zwischen p5 und p95 der Gruppe in dB, gemessen am **Takt-Median** der Note. Nur wer ≥ 3 dB (`OWN_LEVEL_DB`) vom Takt-Median abweicht, bekommt seine eigene Stufe. Grund: Im pp-Teil der Testdatei (34 gegen 36) sprangen Nachbarnoten sonst zwischen Stufe 0 und 1 und flackerten.
- **Flach:** Streuung der Takt-Mediane p90 − p10 < 3 dB **und** weniger als 5 % betonte Noten (≥ 6 dB über dem Takt-Median). Die Akzente sind damit schon im ersten Wurf dabei, sonst gälten die betonten Einsen (Takt 8–11) als flach. Alle vier vorhandenen Dateien sind flach, außer „Streicher 1“ in Bohemian Rhapsody (Test `real_files_without_dynamics_are_flat`).
- **Farben (OKLCH, entschieden 29.12.2026):** `style::dynamic_bar_rgb` verschiebt pro Stufe Helligkeit (`DYNAMIC_LIGHTNESS`, −0,17 … +0,10) und Buntheit (`DYNAMIC_CHROMA`, × 0,45 … × 1,5) in OKLCH (`style::Oklch`), der Farbton der Stimme bleibt fest. Außerhalb des sRGB-Bereichs sinkt nur die Buntheit. Leise Stufen halten ≥ 1,35 : 1 Abstand zu „blass“ (`DYNAMIC_FADED_MIN_CONTRAST`, sonst heller), danach sinkt die Helligkeit, bis der Notenname ≥ 4,5 : 1 hat. Tests: `dynamic_levels_stay_readable_and_apart_from_faded` (Lesbarkeit, Abstand zu blass, Farbton ± 4°, leise dunkler als laut), `oklch_round_trip_keeps_the_color`.
  - Verworfen (EN-Snapshots am 29.12.): Mischen zu Fläche/Weiß in sRGB (erste Fassung, laut bei hellen Farben kaum zu sehen), Sättigung in RGB (Hellblau kippte ins Türkis), leise Noten durchsichtiger (auf dem dunklen Grund kaum Wirkung), weißer Rand für laute Noten (verwechselbar mit „von Hand gesetzt“).
- **Pedal:** `song::pedal::sustain_spans(song, voices)` statt eines eigenen `PedalTimeline`-Typs. Halbpedal (64–126) ist eine eigene Spanne, Spur und Zeichen zeigen es schwächer (`PEDAL_HALF_ALPHA`, Deckkraft des Zeichens 0,5). Die Spur sind gefüllte, halbtransparente Segmente in Bernstein (`PEDAL_RGB`, 12 pt) mit einem Schild „Ped.“ am unteren Ende, dem Pedalbeginn (ab doppelter Schildhöhe). Vorher: ein schmaler weißer Balken (sah aus wie eine Scrollleiste), dann eingefasste Segmente mit Schild oben. Das Zeichen ist der Text „Ped.“ rechts in der Akkordzeile über der Klaviatur (`ui::keyboard::pedal_mark`, `LiveTargets::pedal`, gesetzt aus `Frame::position_s`).
- **Menü:** wie geplant; EN „Dynamics (velocity)“. Die Hervorhebung des Aa-Knopfs zählt die neuen Schalter nicht mit.
- **Szenen:** `dynamics` (4 s, Crescendo mit Nachtreten), `dynamics-off` (beide Schalter aus), `dynamics-late` (26 s, pp und Halbpedal), je DE und EN. `dynamics-flat` entfällt: Flache Dateien zeigen nichts Neues, das prüfen die 74 bestehenden Snapshots (bitgleich vor/nach Teil 3).
- **Tests App:** `src/app/tests/dynamics.rs` (Menü, Speichern, flache Datei, Pedal-Zeichen ohne View-Neubau bei der Wiedergabe).

### Offen
- Bei sehr hellen Stimmfarben (rechte Hand) bleibt der Schritt nach oben (f, ff) mäßig: Sie liegen nah am Rand des sRGB-Bereichs, mehr ginge nur mit anderem Farbton.
- `scripts/perf.sh` mit der neuen Anzeige noch nicht im Fenster gegengemessen.

### Plan (Stand vor der Umsetzung)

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
1. ~~Teil 1 (P1–P4), Tests~~ erledigt.
2. ~~Testdatei `test-dynamics.mid` erzeugen~~ erledigt.
3. ~~Kern `dynamics` + `pedal`, Helligkeit, Menü, Texte, Bibliothek, Snapshots~~ erledigt.
4. ~~Pedal-Spur und Pedal-Zeichen, Snapshots~~ erledigt; Prüflauf im Fenster und Perf-Messung offen.

## 5. Ausblick: Rückmeldung zur Anschlagstärke (nur Skizze)
- **Grundlage ist da:** `input::parse` liefert die Velocity des Keyboards schon (`NoteMsg { key, velocity }`), der Warte-Modus kennt die Zielnote. **CC64 vom Keyboard** wird heute nicht gelesen: Die eigenen Töne über die App klingen ohne Pedal. Erster Schritt also: CC64 vom Eingang parsen und an den eigenen Synth geben.
- **Vergleich relativ, nicht absolut:** Die Spieler-Velocity wird wie der Song normiert (Stufe 0–4) und mit der Stufe der Zielnote verglichen. Rückmeldung pro Note an der Taste/Note (zu leise · passt · zu laut, ±1 Stufe gilt als „passt“), pro Durchlauf eine kleine Kurve „Soll gegen gespielt“ über die Takte. Nur bei nicht flachen Songs. Im Warte-Modus nie als Bedingung (die Wiedergabe wartet nicht auf die richtige Lautstärke), nur als Anzeige.
- **Kalibrierung pro Keyboard:** Keyboards liefern für denselben Anschlag sehr verschiedene Werte (Anschlagkurve, oft am Gerät umschaltbar: leicht/normal/schwer). Kurzer Ablauf: je 8 Anschläge „so leise wie möglich“, „normal“, „kräftig“ → p10/p50/p90 des Spielers → stückweise lineare Abbildung auf die normierte Skala. Gespeichert pro Gerätename in `globals` (wie `keyboard`), mit „Neu kalibrieren“ im Menü Eingabe. Ohne Kalibrierung: Standardkurve und ein Hinweis, dass die Rückmeldung ungenau ist.
- **Pedal-Rückmeldung:** In der Pedal-Spur neben dem Soll eine zweite, schmale Spur „du“. Abweichungen (zu spät nachgetreten, vergessen zu lösen) als Markierung.
- Kern: `practice::dynamics` (rein: Normierung, Vergleich, Kalibrierung), App: Kalibrier-Dialog, Anzeige. Erst angehen, wenn Teil 2 mit echten Aufnahmen überzeugt.
