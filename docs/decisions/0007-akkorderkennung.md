# 0007 – Akkorderkennung per Schablonen, pro Schlag vorab berechnet

**Datum:** 2026-12-18 · **Status:** angenommen

## Kontext
Schritt 5 soll über der Klaviatur den Akkord zeigen, der gerade klingt, und den nächsten. Die Quelle sind MIDI-Noten aller Stimmen: Begleitung, Bass, Melodie, oft mit Durchgangstönen, Arpeggien und Umkehrungen. Eine falsche Anzeige schadet beim Üben mehr als eine fehlende.

## Entscheidung
- **Schablonen statt Regeln.** Zwölf Akkordtypen als Intervallmengen über dem Grundton: Dur, m, dim, aug, sus2, sus4, 7, maj7, m7, m7b5, dim7, 6. Jede Schablone wird auf alle 12 Grundtöne gelegt und bewertet. Der beste Treffer gewinnt.
- **Eingabe pro Fenster:** pro Tonklasse, wie lange sie im Fenster klingt, als Anteil am Fenster, **auf 1 gekappt**. Oktavverdopplungen zählen nicht mehrfach, sonst zieht ein Bass in drei Oktaven die Bewertung zu sich. Die Gewichte werden auf Summe 1 normiert.
- **Bewertung:** Summe der Gewichte in der Schablone − Summe außerhalb − 0,1 je fehlendem Ton + 0,05, wenn der Grundton der Bass ist.
  - *Vorhanden* heißt: klingt mindestens 20 % des Fensters (eine Sechzehntel im Viertel reicht, eine Zweiunddreißigstel nicht).
  - Fehlen darf nur die reine Quinte eines Vierklangs (C7 als C–E–B ist üblich). Dreiklänge müssen vollständig sein.
  - Der Bass-Bonus entscheidet die symmetrischen Fälle: C–E–G–A mit C im Bass ist C6, mit A im Bass Am7; C–D–G ist Csus2 oder Gsus4/C je nach Bass.
- **Gleichstand** (nach Bonus, auf 1e-9 genau): der einfachere Akkord gewinnt (Reihenfolge Dur, m, sus4, sus2, dim, aug, 7, m7, maj7, 6, m7b5, dim7), danach der tiefere Grundton (nur für Determinismus).
- **Lieber nichts als falsch:** kein Akkord bei weniger als 3 vorhandenen Tonklassen oder bei einer besten Bewertung unter 0,4.
- **Umkehrung:** Bass = tiefste Note, die mindestens 20 % des Fensters klingt. Ist der Bass ein Akkordton, aber nicht der Grundton → „C/E“. Ist er gar kein Akkordton (Durchgang im Bass, Orgelpunkt), bleibt der Schrägstrich weg.
- **Fenster = ein Schlag** aus der Tempo-Map. Schlag = Nenner der Taktart (ohne Taktangabe 4/4, also Viertel). Zusammengesetzte Takte (6/8, 9/8, 12/8) zählen in punktierten Vierteln. SMPTE-Dateien ohne Tempo bekommen ein Raster von 0,5 s.
- **Vorab beim Laden** für den ganzen Song, aus allen Stimmen außer Schlagzeug, **unabhängig von der Sichtbarkeit**: Was man hört, bestimmt den Akkord, nicht was man gerade übt. Gleiche Nachbarn werden zusammengelegt. Ergebnis: sortierte Spannen `{ start, end, chord, name }`, reine Funktion.
- **Anzeige:** zwei `LiveText` (aktueller und nächster Akkord), gesetzt von der Display-Clock per Binärsuche in der Zeitleiste. Namen liegen fertig als `Arc<str>` in der Zeitleiste, das Setzen allokiert nicht. Kein View-Rebuild.
- **Namen:** eine Tabelle für Tasten, Balken und Akkorde: C, C#, D, Es, E, F, F#, G, As, A, B, H (B = Bb). Kreuz bei C#, F#, b-Schreibweise bei Es, As, B, also die üblichste Schreibweise ohne Tonart.

## Alternativen
- **Live aus den gerade klingenden Noten** (wie in der ersten Architektur-Skizze): springt bei jedem Durchgangston und jedem Arpeggio-Ton, kostet Arbeit pro Tick und ist schwer zu testen. Vorab pro Schlag ist ruhiger und eine reine Funktion.
- **Feste Zeitfenster** (z. B. 0,5 s) statt Schlägen: Akkordwechsel liegen fast immer auf Schlägen. Feste Fenster schneiden Akkorde mitten durch und erzeugen Mischakkorde.
- **Nur sichtbare Stimmen:** Übt man nur die Melodie, gäbe es fast nie drei Tonklassen, also nie einen Akkord.
- **Gewichtung nach Velocity oder Tonhöhe:** zusätzliche Stellschrauben ohne klaren Gewinn. Bass zählt über den Bonus, nicht über das Gewicht.
- **Regelbasiert (Terzschichtung)** oder **statistisch (Chroma + Modell)**: Terzschichtung kann sus/6 schlecht, ein Modell braucht Trainingsdaten und ist nicht erklärbar. Schablonen sind einfach, testbar und decken die zwölf Typen ab.

## Folgen
- Die Anzeige wechselt nur auf Schlaggrenzen. Ein Akkordwechsel auf der „und“ zeigt im Schlag davor einen Mischakkord oder nichts.
- Der Sustain-Pedal-Controller (CC 64) verlängert Noten im Klang, aber nicht in `Song::notes`. Gepedalte Arpeggien wirken für die Erkennung kürzer, als sie klingen. Ein Arpeggio innerhalb eines Schlags funktioniert trotzdem, weil jeder Ton ≥ 20 % des Schlags klingt.
- Auftakte werden nicht erkannt: Takt 1 beginnt bei Tick 0. Das betrifft nur die Takt-/Schlagnummer im Log (`--chords`), nicht die Akkorde.
- Symmetrische Akkorde (aug, dim7) heißen nach ihrem Bass.
- Schwellen (20 %, 0,4, 0,1, 0,05) sind an den Tests und an Bohemian Rhapsody eingestellt. Werden sie geändert, die Tests in `theory::chords` sind der Maßstab.
- Backlog: Tonart aus MIDI (Key-Signature-Meta) für Kreuz-/b-Schreibweise, Akkordnamen als Markierungen in der Roll.
