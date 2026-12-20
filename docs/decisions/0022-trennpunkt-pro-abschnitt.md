# 0022 – Trennpunkt pro Abschnitt und Hand einzelner Noten

**Datum:** 2026-12-20 · **Status:** angenommen (Schritt 18)

## Kontext
Seit Schritt 13 ([[0016-haende-trennen]]) gibt es pro Song genau eine Korrektur der Händetrennung: einen festen Trennpunkt für den ganzen Song. Im Rock-Teil von „Queen – Bohemian Rhapsody“ (etwa 3:30–4:30) gibt die Automatik Oktav-Riffs in der Mitte der linken Hand ([[haende-trennen-bericht]]); ein fester Trennpunkt für den ganzen Song korrigiert das, verschlechtert aber Ballade und Opernteil. Gebraucht wird eine Korrektur für einen Bereich und, für einzelne Ausreißer, für eine einzelne Note. Nach [[0015-ports-und-adapters]] gehört die Logik in den Kern.

## Entscheidung
- **Drei Ebenen, die genauere gewinnt:** Einzelnote > Abschnitt > global. Global bleibt `HandSource::Auto | Split(key)`. Neu im Kern: `HandEdits { sections, notes }` in `Song::hand_edits`.
  - `SectionSplit { start, end, split: Option<u8> }` (Song-Sekunden, `[start, end)`; `None` = Automatik in diesem Abschnitt, `Some(key)` = Töne ab `key` rechts). Sortiert, ohne Überlappung.
  - `NoteHand { midi, start_s, hand }`: feste Hand einer Note, erkannt an Taste und Beginn (±1 ms).
- **Eine Note gehört zum Abschnitt, in dem sie beginnt** (`start_s` in `[start − 1 ms, end − 1 ms)`): Lange Noten über eine Grenze wechseln nicht mitten im Klang, und die Bibliothek rundet auf Millisekunden, ohne dass eine Note genau auf dem Taktstrich in den falschen Abschnitt rutscht.
- **„Auto“ in einem Abschnitt heißt: das Ergebnis der globalen Automatik**, nicht eine eigene Automatik nur über den Abschnitt. `split_auto` läuft einmal pro Song über alle Noten der Klavierstimme, das Ergebnis liegt pro Note im Song (`hand_auto`). Damit:
  - **ist das Ergebnis deterministisch** und hängt nur vom gespeicherten Stand ab (globale Regel + Abschnitte + Einzelnoten), nicht von der Reihenfolge der Änderungen;
  - **wird nur der betroffene Abschnitt neu zugeordnet:** Eine Änderung eines Abschnitts ordnet nur die Noten neu zu, die darin beginnen (die Automatik läuft nicht erneut), alle anderen Noten bleiben unverändert, auch Zähler und Reihenfolge außerhalb;
  - hätte eine Automatik nur über den Abschnitt am Rand kein Gedächtnis und gäbe andere Hände als vorher, obwohl sich dort nichts geändert hat.
- **Neuer Abschnitt überlagert alte:** Wer einen Abschnitt setzt, der alte schneidet, kürzt oder teilt die alten (der neue gilt in seinem Bereich, die alten behalten den Rest). Einzelnoten im Bereich bleiben, sie sind die genauere Korrektur.
- **Bedienung:** Ist ein Loop an, wirken − / + und „Auto“ am Trennpunkt nur auf den Loop, nach außen auf Takte gerundet (`Bars::span_around`). Darunter „gilt für T. X–Y“ und „Zurücksetzen“ (Abschnitt und Einzelnoten im Bereich weg, er folgt wieder der globalen Regel). Startwert für −/+ im Abschnitt: der Trennpunkt, der der Zuordnung im Abschnitt am besten entspricht (`suggest_split_in`). Ohne Loop wie bisher global; gibt es Abschnitte, sagt die Zeile „gilt für den ganzen Song außer N Abschnitten“. Abschnitte mit eigenem Trennpunkt: Strich unten in der Fortschrittsleiste, deckend in text-2 und über dem Loop-Bereich (zuerst Weiß 35 % darunter: auf dem Loop nur 2,8 : 1, kaum zu sehen; jetzt ≥ 3,6 : 1 überall).
- **Einzelne Note (Stufe 2):** Bei Pause wechselt ein Klick auf eine Note der Klavierstimme in der Roll ihre Hand. Ein zweiter Klick nimmt die Korrektur zurück (die Note folgt wieder Abschnitt/global). Geänderte Noten haben einen hellen Rand. Treffer: Die Roll rechnet aus Klickpunkt, Position, Tastenlayout und Maßstab die Note unter der Maus (reine Funktion, oberste zuerst), statt jedem Balken einen Handler zu geben: Die Items aus `El::virtual_items` bleiben ohne State-Zugriff, und während der Wiedergabe gibt es nichts zu treffen.
- **Ton und Anzeige wie beim globalen Trennpunkt:** neuer `Song`, Roll und Warte-Plan neu (`rebuild_view_data`, setzt die Live-Werte vor dem Binden auf die Position), Ton startet mit dem neu geteilten Song an derselben Stelle (`restart_sound`, `LoadKind::Switch`). Die Roll bekommt eine neue `RollItems`-Quelle, Rune baut die Items im selben Bild neu: kein Sprung, kein leeres Bild.
- **Bibliothek:** pro Song `hand_sections` (`[{ "start", "end", "split": 57 | "auto" }]`) und `hand_notes` (`[{ "midi", "start_s", "hand": "left" }]`), nur geschrieben, wenn nicht leer. Alte Einträge ohne die Felder: keine Korrekturen. Ungültige Einträge (Ende ≤ Anfang, Taste außerhalb A0–C8, unbekannte Hand) fallen beim Lesen weg.

## Alternativen
- **Abschnitte in Takten statt Sekunden speichern:** robust gegen Rundung, aber der Kern bräuchte für jede Zuordnung das Taktraster; die Toleranz von 1 ms löst die Rundung auch. Die UI rundet ohnehin auf Takte.
- **Automatik pro Abschnitt neu rechnen (mit Gedächtnis ab Abschnittsbeginn):** spart nichts Erkennbares und macht „Auto“ im Abschnitt anders als außerhalb.
- **Abschnitt per eigenem Ziehen auf der Fortschrittsleiste:** noch eine Geste; der Loop markiert den Bereich schon, den man gerade übt.
- **Handler pro Notenbalken:** Rune-Closures in `VirtualItems::build`, die den Song kennen müssten; Hit-Test aus der Geometrie ist eine kleine reine Funktion und testbar.
- **Einzelnote per Index speichern:** Indizes ändern sich nicht, solange die Datei gleich ist, aber Taste + Beginn ist lesbar und übersteht eine andere Reihenfolge beim Import.

## Folgen
- `Song::notes` wird nach einer neuen Zuordnung **nicht mehr umsortiert** (nur `voice` ändert sich, die Reihenfolge nach Beginn und Taste bleibt). So bleiben Indizes in `hand_auto` gültig.
- Ein globaler Trennpunkt-Wechsel lässt Abschnitte und Einzelnoten stehen.
- Ändert man den Loop nach einer Korrektur, bleibt die Korrektur auf ihrem alten Bereich; die Anzeige gilt dann für den neuen Loop.
