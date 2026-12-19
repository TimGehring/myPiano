# 0020 – Tonart aus der Datei oder geschätzt, Schreibweise nach Tonart

**Datum:** 2026-12-19 · **Status:** angenommen (Schritt 16, Feinschliff Teil 2)

## Kontext
Bisher galt eine einzige Namenstabelle (C, C#, D, Es, E, F, F#, G, As, A, B, H, [[0007-akkorderkennung]]). In b-Tonarten stand dann „C#“ statt „Des“ (z. B. „C#dim7“ in B-Dur), in Kreuz-Tonarten „Es“ statt „D#“. Gewünscht: Schreibweise nach Tonart, Tonart aus der MIDI-Datei (Key-Signature-Meta, auch Wechsel), sonst geschätzt und so gekennzeichnet; Anzeige in der Infozeile ([[architecture]], *Feinschliff Teil 2*).

## Entscheidung
- **Drei Schreibweisen** (`theory::key::Spelling`), nur die fünf schwarzen Tasten unterscheiden sich:
  - Kreuz-Tonarten (1–7 Kreuze): C#, D#, F#, G#, A#.
  - b-Tonarten (1–7 b): Des, Es, Ges, As, B. H bleibt H.
  - C-Dur/a-Moll und unbekannt: die bisherige Tabelle.
  Keine Doppelkreuze, kein Eis/His/Fes/Ces auf Balken (Ausnahme: der Name „Ces-Dur“ selbst). Die Schreibweise hängt nur am Vorzeichen der Tonart, nicht an der einzelnen Note.
- **`Key { fifths, minor }`** wie im MIDI-Meta (`sf` −7…+7, `mi`). Damit bleibt z. B. Ges-Dur (−6) von Fis-Dur (+6) unterscheidbar. Namen in deutscher Tradition: Dur groß, Moll klein, Kreuz-Grundtöne mit -is („Es-Dur“, „cis-Moll“, „Fis-Dur“, „b-Moll“). Nur der Tonartname; Noten und Akkorde bleiben bei C#/F# usw. (kurz, passt auf schmale Balken).
- **`KeyMap`** = sortierte Wechsel in Song-Sekunden (über die Tempo-Map) plus Quelle (`File`, `Estimated`, `Unknown`). Alle Spuren zählen; am selben Tick gilt die letzte, gleiche Nachbarn werden eins (wie bei der Taktart). Der erste Eintrag gilt ab Songanfang, auch wenn er später steht.
- **Schätzung nur ohne jede Angabe:** Krumhansl-Schmuckler mit den Krumhansl-Kessler-Profilen, Gewicht pro Tonklasse = Klingdauer aller Noten außer Schlagzeug, Pearson-Korrelation gegen alle 24 Tonarten. **Eine** Tonart für den ganzen Song. Grundton mit den wenigsten Vorzeichen (bei 6: Kreuze).
- **Wo die Schreibweise wirkt:** Notenname eines Balkens = Tonart an seinem Beginn (`Song::note_name`, beim Bau der Roll in `RollNote::name` abgelegt). Akkordnamen: `ChordTimeline::spelled` benennt jede Spanne nach der Tonart an ihrem Beginn; Akkordzeile und Markierungen übernehmen den Namen. Die Tasten tragen nur „C“ (in jeder Tabelle gleich). Der Trennpunkt der Hände bleibt neutral (er ist eine Taste, keine Note in einer Tonart).
- **Anzeige:** Infozeile „… · Es-Dur“ (Tonart am Songanfang); geschätzt „· Es-Dur?“ mit Tooltip „Aus den Noten geschätzt“.

## Alternativen
- **Rechtschreibung pro Note** (Leitton in Moll als Kreuz, z. B. G# in a-Moll, chromatische Durchgänge nach Richtung): genauer, aber braucht Stimmführung und Harmonik; auf Balken schwer nachvollziehbar, wenn dieselbe Taste im selben Stück wechselnd heißt. Verworfen.
- **Deutsche Namen Cis/Dis/Fis auch für Noten und Akkorde:** die Vorgabe ist C#/D#/F#; bleibt kurz und passt auf schmale Balken. Nur der Tonartname folgt der deutschen Tradition.
- **Schätzung abschnittsweise** (gleitendes Fenster, Modulationen erkennen): fehleranfällig bei kurzen Abschnitten und springt; erst nötig, wenn Dateien ohne Meta mit echten Modulationen auffallen.
- **Key-Signature „C-Dur“ als Platzhalter ignorieren** (viele Sequencer schreiben sie ungefragt): nicht unterscheidbar von echtem C-Dur. Die Datei gilt; C-Dur ergibt ohnehin die neutrale Tabelle.

## Folgen
- `Song` hat ein Feld `keys`, `Song::chords` liefert die Namen schon in der Schreibweise. `--chords` druckt die Tonart mit Quelle.
- Ergebnis bei den vorhandenen Dateien (keine hat ein Key-Signature-Meta): test.mid C-Dur (geschätzt), Queen – Bohemian Rhapsody und das Piano-Solo B-Dur (geschätzt). Im Piano-Solo heißt „C#dim7“ jetzt „Desdim7“, Balken zeigen Des/Es/As/B.
- Eine falsche Schätzung ändert nur Namen, nie den Klang; das „?“ macht sie als Vermutung kenntlich.
