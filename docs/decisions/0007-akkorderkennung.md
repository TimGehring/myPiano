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

## Nachtrag: Stabilisierung (2026-12-18)
**Anlass:** Mit Bohemian Rhapsody wechselte die Anzeige oft für einen einzelnen Schlag: As → As7 → As, B ↔ B6, dazu Fehlgriffe wie Gsus2 mitten in Gm, wenn ein Melodieton einen ganzen Schlag klingt. Das liest sich beim Spielen wie Flackern.

**Entscheidung:** Die Erkennung pro Schlag bleibt, wie sie ist. Danach glättet eine zweite reine Stufe die Folge (`ChordTimeline::build`; ungeglättet weiter als `ChordTimeline::per_beat`):
- Gleiche Schläge in Folge bilden einen **Lauf**. Ein Lauf mit einem anderen Ergebnis als dem gezeigten Akkord **gilt nur**,
  - wenn er **≥ 2 Schläge** dauert **oder auf Schlag 1** eines Takts beginnt;
  - bei **gleichem Grundton** (nur Erweiterung oder Bass anders: As ↔ As7, B ↔ B6, C ↔ C/E), wenn er **≥ einen halben Takt** dauert (aufgerundet: 4/4 und 3/4 → 2 Schläge). Hier hilft Schlag 1 nicht.
- Gilt ein Lauf nicht, klingt der bisherige Akkord in der Anzeige weiter.
- **„Kein Akkord“ ist ein Ergebnis wie jedes andere:** Ein einzelner unklarer Schlag mitten in einem Akkord unterbricht die Anzeige nicht. Eine Lücke entsteht erst ab 2 Schlägen oder ab Schlag 1.
- Weil die Zeitleiste vorab berechnet wird, gilt ein angenommener Akkord **ab dem Beginn seines Laufs**. Die Anzeige hinkt also nicht nach.
- Dafür kennt die Zeitleiste pro Schlag seine Stelle im Takt: `BeatMark { time, beat, per_bar }` (aus `Song::beats`).

**Alternativen:**
- **Melodietöne geringer gewichten** (z. B. die höchste Stimme): hilft gegen Durchgangstöne, aber nicht gegen As ↔ As7, wenn die Sept wirklich klingt. Und die Melodie ist oft Teil des Akkords.
- **Größere Fenster** (halber Takt statt Schlag): glättet auch, verschiebt aber echte Wechsel auf Schlag 2 oder 4 und mischt dort zwei Akkorde.
- **Hysterese im Score** (neuer Akkord braucht Vorsprung): schwer zu erklären und an die Schwellen gekoppelt. Regeln über Schläge und Takte sind musikalisch lesbar.

**Folgen:**
- Ein echter Akkord, der nur einen Schlag mitten im Takt dauert (Durchgangsakkord), wird nicht angezeigt. Das ist gewollt.
- Ein Wechsel nur der Erweiterung auf der letzten Viertel eines Takts (z. B. C → C7 vor F) erscheint nicht.
- Die ungeglättete Folge bleibt über `per_beat` erreichbar (Tests, Vergleich).
- Die Regeln hängen an der Taktart **der Datei**. „Queen - Bohemian Rhapsody.mid“ deklariert 2/4 (das Original steht in 4/4): Dort ist jeder zweite Schlag ein Schlag 1, und ein halber Takt ist ein Schlag. Die Glättung greift hier also schwächer (254 → 192 Wechsel, im 4/4-Solo 66 → 24).

## Nachtrag 2: Regeln in Schlägen, unabhängig von der Taktart (2026-12-18)
**Anlass:** „Queen - Bohemian Rhapsody.mid“ ist als 2/4 notiert. Mit den Regeln aus Nachtrag 1 war dort jeder zweite Schlag ein Schlag 1, und ein halber Takt nur ein Schlag: kaum Glättung (254 → 192 Wechsel), während das 4/4-Solo ruhig wurde (66 → 24).

**Entscheidung** (weiterhin in Schlägen, nicht in Sekunden, damit das Tempo keine Rolle spielt):
- Neuer Akkord: ≥ 2 Schläge in Folge **oder** Beginn auf Schlag 1, die Schlag-1-Ausnahme aber **nur in Takten mit ≥ 3 Schlägen**.
- Gleicher Grundton (nur Erweiterung oder Bass anders): ≥ **max(2 Schläge, halber Takt)**.
- Damit verhalten sich 2/4 und 4/4 gleich, 3/4 bleibt wie bisher. **6/8 zählt in punktierten Vierteln (2 Schläge pro Takt) und verhält sich deshalb wie 2/4**, nicht wie bisher. Gewollt: Ein 6/8-Takt hat dasselbe Problem wie 2/4.

**Ergebnis:** Queen-Datei 192 → 81 Wechsel (ungeglättet 254), Solo (4/4) unverändert 24.

**Folge:** Wechselt die Harmonie mehrere Schläge lang **jeden Schlag** (z. B. chromatische Folgen), gilt keiner dieser Akkorde, und der letzte angenommene bleibt stehen. In der Queen-Datei steht dadurch Esm von T17 bis T25 (2/4-Takte), obwohl ab T19 As, As7, H, B, A … klingen.

## Nachtrag 3: Grundton zuerst, veraltete Akkorde begrenzt (2026-12-18)
**Anlass:** Nach Nachtrag 2 blieb in der Queen-Datei Esm von T17 bis T25 stehen (2/4-Takte), obwohl ab T19 pro Schlag As, As7, As, dann H, B, A, B, … klingen. Kein einzelner dieser Akkorde hielt 2 Schläge, also galt keiner, und der veraltete Akkord blieb. Das widerspricht „lieber nichts als falsch“.

**Entscheidung:**
1. **Grundton zuerst.** Hält derselbe Grundton ≥ 2 Schläge in Folge, aber die Varianten wechseln (As, As7, As), gilt er als Akkord. Angezeigt wird die **einfachste gemeinsame Form**: die gemeinsame Grundform (7, maj7, 6 → Dur; m7 → m; m7b5, dim7 → dim), der Bass nur, wenn alle Varianten ihn teilen (As/Es + As7 → As). Ohne gemeinsame Grundform (C und Cm, C und Csus4) gibt es keine und die Schläge gelten als abgelehnt. Hält danach eine Variante allein lang genug nach der bestehenden Regel (max(2 Schläge, halber Takt)), gilt sie selbst.
2. **Veraltete Akkorde begrenzt.** Der gezeigte Akkord überbrückt höchstens **einen** abgelehnten Schlag. Ab dem zweiten abgelehnten Schlag in Folge ist die Anzeige leer, bis wieder ein Akkord gilt. Als abgelehnt zählen Schläge mit anderem Grundton oder ohne Akkord. Eine andere Variante desselben Grundtons zählt nicht (dieselbe Harmonie).

**Ergebnis:**

| Datei | ungeglättet | Nachtrag 2 | jetzt |
|---|---|---|---|
| Queen (2/4) | 254 | 81 | 101 |
| Klavier-Solo (4/4) | 66 | 24 | 24 |

Mehr Wechsel bei Queen sind hier gewollt: Statt eines veralteten Akkords stehen jetzt die richtigen (As ab T19) und Lücken (T21–T25, schnelle chromatische Folge).
- Queen ab T17: vorher Esm 24,6 s bis Es bei 36,9 s; jetzt Esm (24,6–27,7 s), As (27,7–30,8 s), leer bis Es (36,9 s).
- Solo: B beginnt einen Schlag früher (T18:4, B7/D → B), Cm endet bei T18:2 (danach ein leerer Schlag, Eaug, As/Es je einzeln), sonst gleich.

**Alternativen:**
- **Häufigster Akkord im Fenster der letzten Schläge:** glättet auch schnelle Folgen, zeigt dort aber einen Akkord, der nur zum Teil klingt.
- **Grundton-Läufe ohne gemeinsame Grundform als „C?“ zeigen:** wäre eine neue Anzeigeform. Lieber nichts.

