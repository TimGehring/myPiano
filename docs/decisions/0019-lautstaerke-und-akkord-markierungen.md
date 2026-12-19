# 0019 – Lautstärke pro Stimme im VoiceMix, Akkord-Markierungen in der Roll-Ebene

**Datum:** 2026-12-19 · **Status:** angenommen (Schritt 16, Feinschliff Teil 1)

## Kontext
Bisher kannte jede Stimme nur hörbar oder stumm (Gain 1 oder 0). Der Sequencer konnte schon Werte dazwischen (`SetVoiceGain`: bei der SoundFont über die Velocity, am MIDI-Ausgang über CC7 auf eigenen Kanälen pro Stimme). Gewünscht sind ein Regler pro Stimme, leisere Standardwerte für die Begleitung, und die Akkordnamen als Markierungen in der Roll statt nur in der Akkordzeile ([[architecture]], *Feinschliff Teil 1*).

## Entscheidung
- **Die Lautstärke gehört in `VoiceMix`** (`volume_pct: u8`, 0–100), neben `audible`. Der Lautsprecher bleibt ein eigener Schalter und merkt sich die Lautstärke; der Regler über 0 % hebt Stumm auf, 0 % klingt nicht. `gain()` leitet sich daraus ab. So bleiben Vergleich, Speichern und `send_gains` an einer Stelle, und `VoiceMix` bleibt `Copy + Eq`.
- **Lautstärke über CC7, auch bei der SoundFont.** Jede Stimme liegt intern auf ihrem eigenen Kanal (`midi_out::device_song`, dieselbe Zuordnung wie am MIDI-Ausgang, Schlagzeug auf Kanal 10), CC7 pro Kanal = CC7 des Songs × Gain; die Velocity bleibt wie in der Datei. Beide Klangquellen bauen ihren Sequencer mit `midi_out::mixing_sequencer`. Weil die Hände einer Klavierstimme eigene Stimmen sind, bekommen sie eigene Kanäle und lassen sich getrennt regeln.
- **Standardwerte:** sichtbar 100 %, nicht sichtbar 50 %, im Übemodus die mitspielende Hand 50 %. Sie gelten, wo eine Auswahl entsteht (Vorschlag, Preset, Übemodus), nicht beim Klick aufs Auge. Ob ein Preset gewählt ist, entscheiden nur sichtbar/hörbar.
- **Migration:** Alte Einträge (nur an/aus) bekommen die Standardwerte, abhängig vom gespeicherten Übemodus. Der JSON-Adapter kennt den Übemodus der Stimme nicht; deshalb meldet er nur `volumes_saved = false`, und die App wendet `HandMode::standard_volumes` an.
- **Akkord-Markierungen** sind eine reine Funktion `ChordTimeline::marks` (Wechsel = Spannenbeginn, Etikett nur mit Mindestabstand) und Kinder der vorhandenen Roll-Ebene: Sie wandern mit `live_offset` mit, die View wird während der Wiedergabe nicht neu gebaut.
- **Kollision mit Noten:** Linie unter den Balken, Etikett darüber, am linken Rand, mit 85 % deckender surface-2-Fläche. Lesbarkeit geht vor; die Noten darunter schimmern durch.
- **„Aa“ wird ein natives Popup-Menü** mit zwei Haken (Notennamen, Akkorde in der Roll), beide global.

## Alternativen
- **Lautstärke über die Velocity** (bei der SoundFont bis Schritt 16 so): verändert die Klangfarbe (SoundFonts wählen Samples und Filter nach Velocity) und staucht die Dynamik der Datei. Verworfen.
- **Lautstärke als eigene Liste neben `mix`:** zweite Quelle, die beim Preset, Übemodus und Speichern mitgezogen werden müsste.
- **Stumm = Regler auf 0:** einfacher, aber der Lautsprecher könnte den Wert nicht zurückholen.
- **Alte Einträge mit 100 % übernehmen** (klingen wie vorher): dann bekäme niemand die neuen Standardwerte, und die mitspielende Hand wäre lauter als bei neu geöffneten Songs.
- **Markierungen als eigene Ebene mit eigenem `live_offset`:** gleiche Wirkung, aber eine zweite Ebene mit derselben Höhe; die Linie läge nicht unter den Balken.
- **Etiketten in einer Randspalte neben der Roll:** keine Kollision, aber die Roll ist genau so breit wie die Klaviatur; eine Spalte hätte Platz von den Tasten genommen.
- **Etikett nur, wo keine Note liegt:** springende Position, schwer zu lesen.

## Folgen
- `VoiceMix` hat ein Feld mehr; jede Stimme schreibt `"volume"` in die Bibliothek. `Globals` hat `chord_marks`.
- Die SoundFont spielt den Song jetzt auf umverteilten Kanälen (wie das externe Gerät); Regler eines Kanals der Datei werden auf alle Zielkanäle aufgefächert. Bei mehr als 15 Stimmen ohne Schlagzeug teilen sich Stimmen wieder einen Kanal (dann gilt der größte Gain).
- CC7 wirkt als Lautstärke des Kanals; die Klangfarbe bleibt, weil die Velocity unverändert ist.
- **Stumm zählt nicht für CC7:** Eine stumme Stimme sendet keine Noten; ist auf einem Kanal keine Stimme hörbar, bleibt er beim Wert des Songs. Sonst setzte „Schlagzeug stumm“ (Standard) Kanal 10 auf 0 und verschluckte den Klick des Vorzählers. Folge: Der Klick folgt der Lautstärke des Schlagzeugs, wenn es hörbar ist.
- Der Regler erscheint nur in der Zeile unter der Maus; sonst zeigt die Zeile nur einen kleinen Wert (≠ 100 %), die Stimmennamen bleiben so lesbar wie vor Schritt 16.
- Ein Regler-Zug baut die View neu (Interaktion); während der Wiedergabe ohne Eingriff bleibt es bei 0 Rebuilds (Test).
