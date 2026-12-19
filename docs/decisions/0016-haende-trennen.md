# 0016 – Hände trennen: Hände als Stimmen, Trennung im Kern

**Datum:** 2026-12-19 · **Status:** angenommen (Schritt 13), getestet 2026-12-19

## Kontext
Eine Klavierstimme enthält meist beide Hände. Zum Üben will man eine Hand allein spielen, während die App die andere mitspielt, und der Warte-Modus soll nur auf die geübte Hand warten. Dazu muss jede Note einer Hand gehören. Manche Dateien liefern das schon (zwei Spuren „Right Hand“/„Left Hand“), die meisten nicht (beide Testdateien haben genau eine Klavierstimme). Nach [[0015-ports-und-adapters]] gehört die Logik ins Core-Crate, die App zeigt nur an.

## Entscheidung
- **Hände sind Stimmen.** `Voice::hand: Option<Hand>`; eine geteilte Klavierstimme wird zu zwei Stimmen mit gleicher Spur und gleichem Kanal, rechts vor links. Sehen/Hören, Gains im Sequencer, Warte-Plan, Bibliothek und MIDI-Ausgang (`device_song` gibt jeder Stimme einen eigenen Kanal) arbeiten unverändert pro Stimme. `Song::hands: Option<Hands { source, right, left }>` sagt, welche zwei Stimmen die Hände sind.
- **Drei Quellen, in dieser Reihenfolge:**
  1. **Spuren mit Hand-Namen** (`HandSource::Tracks`): genau eine Stimme mit rechtem Namen (right, rechts, rh, r.h., treble, upper …) und eine mit linkem (left, links, lh, l.h., lower …), nur Spurnamen (nie die erzeugten GM-Namen); oder zwei Klavierstimmen „Piano 1“/„Piano 2“ (gleicher Name bis auf 1/2): höhere mittlere Tonhöhe = rechts. Werden übernommen, kein Trennpunkt.
  2. **Automatisch** (`HandSource::Auto`), wenn es genau eine Klavierstimme gibt: reine Funktion `hands::split_auto` über Anschlag-Gruppen (≤ 50 ms wie im Warte-Modus). Pro Gruppe wird jede Teilung „untere k Töne links, Rest rechts“ bewertet, mit Vorausschau um eine Gruppe: Weg von der letzten Position der Hand (Gedächtnis), Strafe über der Spannweite (14 Halbtöne) und über 5 Töne, feste Strafe fürs Loslassen gehaltener Töne (gehalten = höchstens 1 s nach dem Anschlag, längere Dauern sind meist Pedal), Strafe für überkreuzte Hände, kleine Strafe für eine geteilte Gruppe (Akkorde bleiben zusammen). Die billigste gewinnt.
  3. **Manueller Trennpunkt** (`HandSource::Split(key)`) als Korrektur zu 2: Töne ab `key` rechts, darunter links. Pro Song in der Bibliothek (`hand_split`), in der Seitenleiste mit −/+ und „Auto“ verstellbar; der erste Schritt startet am Trennpunkt, der der Automatik am besten entspricht (`suggest_split`).
- **Übemodus** (`HandMode`: Beide / Rechte Hand / Linke Hand), pro Song gespeichert (`hands`). Wählen wirkt wie ein Preset: geübte Hand sichtbar, die andere sichtbar und hörbar (die App spielt sie). Danach bleiben alle Schalter frei. Dauerhaft wirkt nur: Die andere Hand ist in der Roll blass und zählt nicht für Warte-Plan und Feedback (`Timeline::practicing`).
- **Darstellung:** Beide Hände teilen die Palettenfarbe der Klavierstimme (`hands::color_slots`), rechts heller, links dunkler. „R“/„L“ auf Balken, die groß genug für eine Beschriftung sind (22 × 24 pt); mit Notennamen steht der Buchstabe oben, nur wenn der Balken für beide reicht. Kontrast der Beschriftung ≥ 4,5 : 1 (Farbe wird nötigenfalls nachgedunkelt, Test über alle Farben). Die blasse Hand trägt keine Beschriftung.
- **Migration:** `VoiceId` bekommt `hand`. Ein alter Eintrag ohne `hand` gilt für beide Hände derselben Spur/desselben Kanals; beim nächsten Speichern stehen die Hände einzeln drin. Ein Trennpunkt-Wechsel ändert nur, welcher Hand-Stimme eine Note gehört (Stimmenliste bleibt gleich), der Ton wird mit dem neuen Song neu gestartet wie beim SoundFont-Wechsel (ohne Sprung).

## Alternativen
- **Hand als Merkmal der Note statt als Stimme:** spart zwei Stimmen, aber jede Stelle mit Stimmen (Gains, Sichtbarkeit, Warte-Plan, Bibliothek, MIDI-Kanäle) bräuchte einen Sonderfall.
- **Fester Trennpunkt (C4) als Automatik:** einfach, aber Läufe über die Mitte und hohe Bassfiguren zerfallen. Bleibt als Korrektur.
- **Optimale Zuordnung über den ganzen Song (Viterbi/DP mit Fingersatz):** genauer, aber deutlich aufwendiger und schwer vorhersagbar. Rein gierig (ohne Vorausschau, gehaltene Töne bindend bis zu ihrem Ende) gab es in der Solo-Datei 101 Griffe über eine None in der rechten Hand, mit Vorausschau um eine Gruppe und Loslassen gehaltener Töne einen (Bericht: [[haende-trennen-bericht]]).
- **Gehaltene Töne bis zu ihrem Ende als bindend:** scheitert an Pedal-Dauern in MIDI-Dateien (eine 4,8 s lange Bass-Oktave schob die folgenden Töne der linken Hand nach rechts).
- **Übemodus als Überschreibung der Schalter** (die andere Hand immer hörbar, Schalter gesperrt): weniger Zustände, aber man könnte die mitspielende Hand nicht mehr stumm schalten.

## Folgen
- Songs mit genau einer Klavierstimme haben zwei Stimmen mehr in der Liste; Indizes späterer Stimmen verschieben sich (gespeichert wird per `VoiceId`, nicht per Index).
- Songs ohne erkannte Hände (kein Klavier, mehrere Klaviere ohne Hand-Namen) zeigen keinen Übemodus.
- Pedal (CC64) wird für die Trennung nicht ausgewertet, nur Notenlängen.

## Prüfung mit echtem Keyboard (erledigt 2026-12-19)
Mit der installierten App und echtem MIDI-Keyboard getestet: Übemodus „Rechte Hand“ mit Warte-Modus funktioniert gut, die automatische Trennung beim Piano-Solo passt. Die Bibliothek war nach dem Update intakt (zuletzt geöffnet, Song-Einstellungen inkl. MB PRO.DX/15 ms).
