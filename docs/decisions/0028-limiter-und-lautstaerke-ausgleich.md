# 0028 – Weicher Clipper am Ausgang, Lautstärke-Ausgleich pro SoundFont

**Datum:** 2026-12-29 · **Status:** Angenommen, umgesetzt

Plan und Messungen: [[loudness]].

## Kontext
SoundFonts sind verschieden laut. Timbres of Heaven 3.4 spielt die Modern-Talking-Songs 9–13 dB lauter als GeneralUser GS, Arachno 2–7 dB, MuseScore General 0–3 dB. TOH übersteuert im Bandmix (Spitzen bis +18 dBFS), und die App gibt die Samples ungebremst aus. Beim Wechsel der SoundFont springt die Lautstärke.

## Entscheidung
- **Weicher Clipper am Master-Ausgang** (`engine::Master`) im Audio-Callback, nur für den eingebauten Klang: bis −2 dBFS unverändert (bitgleich), darüber tanh-Knie bis höchstens 1,0. Gedächtnislos, ohne Lock und Allokation.
- **Ausgleich pro SoundFont:** beim ersten Laden im Hintergrund ein eigenes Referenzstück (Klavier + Band, drei Dynamikstufen) rendern, Lautheit nach BS.1770 messen, Ausgleich = Lautheit von GeneralUser GS (Konstante) − Messwert. Gespeichert in der Bibliothek, Schlüssel SHA-256 der Datei (beim Lesen mitgerechnet), dazu Name, Größe, Zeit für die schnelle Suche ohne Hash.
- **Ein Wert pro SoundFont,** Ziel ±3 dB zu GeneralUser über die fünf gemessenen Songs. Mehr geht mit einem Wert nicht (Arachno streut 5 dB zwischen den Songs).
- **Anwenden** als Master-Gain vor dem Clipper, `Command::SetOutputGain` mit 50-ms-Rampe; ein neuer Stream startet sofort mit seinem Gain (kein Sprung beim Wechsel).
- **Nachjustieren** pro SoundFont im Menü am Gerät (Untermenü mit ±1 dB und Stufen, wie der Latenz-Ausgleich), gespeichert mit dem Eintrag.

## Alternativen
- **Limiter mit Hüllkurve (Attack/Release, Lookahead):** verzerrt weniger, dämpft aber nach jeder Spitze auch leisere Samples; „normale Pegel unverändert“ hielte nicht. Abgelehnt.
- **Ausgleich pro Instrument** (128 Programme + Drums einzeln messen, per CC7 anwenden): träfe die Balance von GeneralUser besser, ändert aber die Mischung der Songs und ist deutlich mehr Aufwand. Abgelehnt (29.12.2026).
- **Vorhandene Testdateien als Referenz:** `test.mid` (nur Klavier) traf MuseScore um 18 dB daneben, `test-dynamics.mid` 4,4 dB. Ein Median über einzeln gemessene Programme 5,1 dB.
- **Lautheit pro Song** (jeden Song mit der SoundFont vorab rendern): bräuchte GeneralUser als Vergleich und kostet bei jedem Öffnen Sekunden.
- **Schlüssel Dateiname:** bricht beim Umbenennen und verwechselt Versionen gleichen Namens.

## Folgen
- Die erste Wiedergabe mit einer neuen SoundFont startet später (Messung, TOH 1,0 s; dazu das Hashen beim Lesen). Ergebnis: alle fünf Songs mit TOH, Arachno und MuseScore innerhalb ±3 dB von GeneralUser (größter Abstand 2,93 dB, [[loudness]] Abschnitt 4).
- Gemessen wird nur einmal; ändert sich Referenzstück oder Messung, zählt `method` hoch, und alles wird neu gemessen (Nachjustierung bleibt).
- Bei großen Überschreitungen ohne Ausgleich verzerrt der Clipper hörbar statt hart zu clippen.
