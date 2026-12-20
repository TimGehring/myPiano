# Bericht: Hände trennen an den echten Dateien

**Stand:** 2026-12-19 (Schritt 13, [[0016-haende-trennen]]). Erzeugt mit `cargo run -- --snap target/x.png --scene later --song "…" --hands` (`hands::report`).

Beide Dateien haben genau **eine Klavierstimme**, also greift die automatische Trennung. Eine Datei mit zwei Hand-Spuren liegt nicht vor; diesen Weg prüfen die Tests mit einer erzeugten Datei („Piano Right Hand“ / „Piano Left Hand“, „Piano 1/2“).

## bohemian rhapsody piano solo.mid (Electric Piano, 754 Noten, 1:27)

| Hand | Noten | Umfang | auf der anderen Seite von C4 | Griffe > 14 Halbtöne |
|---|---|---|---|---|
| rechts | 437 (58 %) | As2–D6 | 88 (20 %) | 1 |
| links | 317 (42 %) | C1–Es5 | 23 (7 %) | 0 |

- Passender fester Trennpunkt: F3, davon weichen 82 Noten (11 %) ab.
- **Plausibel:** Die linke Hand spielt Bass-Oktaven (Es1/Es2, C1/C2) und Mittelstimmen, die rechte Akkorde um B3–Es4 mit der Melodie darüber. Dass 20 % der rechten Noten unter C4 liegen, passt zum Satz: die Akkorde der rechten Hand liegen tief (G3, As3, B3 unter einer Melodie um Es5). Ein fester Trennpunkt bei C4 hätte diese Akkorde zerrissen.
- Snapshot Übemodus „Rechte Hand“ bei 0:20: `target/hands-right.png` (`--scene hands`): linke Hand blass (Bass B1 und Mittelstimme), rechte kräftig (Akkorde ab B2 und Melodie bis C5). Die Balken sind bei 1440 pt Fensterbreite schmaler als 22 pt, deshalb ohne „R“/„L“.

## Queen - Bohemian Rhapsody.mid (Akustischer Flügel, 1 920 Noten, 5:29)

| Hand | Noten | Umfang | auf der anderen Seite von C4 | Griffe > 14 Halbtöne |
|---|---|---|---|---|
| rechts | 1 287 (67 %) | F3–C7 | 163 (13 %) | 1 |
| links | 633 (33 %) | F1–B5 | 146 (23 %) | 0 |

- Passender fester Trennpunkt: A3, davon weichen 279 Noten (15 %) ab.
- **Plausibel** in Ballade und Opernteil: Bass und Begleitung links, Akkorde und Melodie rechts. Bei 3:35 spielen beide Hände Oktaven (links As3/As4, rechts As5/As6), richtig getrennt.
- **Fraglich:** Der Rock-Teil (etwa 3:50–4:30) hat Oktav-Riffs in der Mitte (G3–C5), oft nur eine Hand gleichzeitig. Das Gedächtnis gibt sie der linken Hand, weil die rechte zuletzt hoch (B5–C6) spielte. Das ist spielbar, aber ein Pianist nähme vermutlich die rechte. Daher stammen die meisten der 146 linken Noten über C4 (104 davon zwischen 3:30 und 4:30). Ein fester Trennpunkt korrigiert das hier nicht gut, weil er dann den Rest des Songs verschlechtert; eine Korrektur pro Abschnitt gibt es (noch) nicht.

## Schritt 18: eigener Trennpunkt für den Rock-Teil
Test `hands::tests::rock_part_of_bohemian_rhapsody_with_its_own_split` (`cargo test -p mypiano-core rock_part -- --nocapture`), Queen-Datei, Abschnitt 3:29–4:31 = T. 137–203 (2/4-Takte der Datei, `Bars::span_around(210, 270)`), 370 Noten der Klavierstimme beginnen darin. Die Automatik gibt dort der linken Hand 104 Noten ab C4, der rechten nur 4 unter C4 (Vorschlag aus der Zuordnung: E4).

| Abschnitts-Trennpunkt | Noten wechseln die Hand |
|---|---|
| C4 | 108 |
| H3 | 114 |
| A3 | 138 |
| **G3** | **149** |

- **Passend: G3.** Die Riffs reichen bis G3 hinunter; ab G3 spielt die rechte Hand alles, die linke behält den Bass (F1–F3). Alle 149 Wechsel gehen von links nach rechts, außerhalb des Abschnitts ändert sich keine Note.
- Zum Vergleich: G3 als globaler Trennpunkt verschöbe außerhalb des Abschnitts **159 weitere** Noten (Ballade und Opernteil), das war der Grund für die Korrektur pro Abschnitt.
- Snapshot: `cargo run -- --snap target/hand-section.png --scene hand-section --song "assets/midi/Queen - Bohemian Rhapsody.mid"` (Rechte Hand, Loop T. 137–203, Trennpunkt G3, eine Note umgesetzt).

## Messgrößen
- *Griffe > 14 Halbtöne:* Anschlag-Gruppen, deren neue Töne in einer Hand weiter als eine None auseinanderliegen (unspielbar). Zum Vergleich die erste, rein gierige Fassung (ohne Vorausschau, gehaltene Töne bis zu ihrem Ende bindend), gemessen mit gehaltenen Tönen: Solo 101 rechts + 16 links, Queen 40 + 33.
- *Andere Seite von C4:* nur ein grober Hinweis, keine Fehlerzahl; Akkorde der rechten Hand unter C4 sind normal.
