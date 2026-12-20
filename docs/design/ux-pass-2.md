# UX-Pass 2: Erklären & Orientierung (Schritt 14)

> Stand 19.12.2026, abgestimmt im Chat. Mockup (privat): https://claude.ai/artifact/EEgndJGxXDWeHUFsjLh56W, Seite „UX-Pass 2“ (Artboards: Bedienleiste, Seitenleiste, Erster Start, Tastenkürzel).
> Optik: Tokens aus [[ui-redesign]] / `style.rs`. Nichts an der Grundgestaltung ändert sich.

## Leitregeln
1. **Was aus ist, sagt warum und was zu tun ist.** Kurz sichtbar (Chip, Kontext-Satz), ausführlich im Tooltip. Kein ausgegrautes Element ohne Tooltip.
2. **Erklären, wo entschieden wird.** Keine Hilfeseite, sondern ein Satz direkt an der Stelle.
3. **„i“ nur bei echten Fachbegriffen:** Trennpunkt, Latenz-Ausgleich, Klangquelle. Nicht bei Selbsterklärendem (Tempo, Play).
4. **Ein Hinweis-Stil für alles:** Fläche `#23262d`, Rand `#3a3f48`, Radius 8, Innenabstand 10/12, Schrift 12 px, Schatten `0 8 24 rgba(0,0,0,.4)`. Erste Zeile fett = *was*, zweite = *was tun*. Höchstens drei Zeilen, max. 360 px breit.

## 1. Bedienleiste: Zustände (Keyboard-Chip und Klangquelle)
| Zustand | Chip-Text | Punkt / Chip-Farbe | Sanduhr | Tooltip (fett / normal) |
|---|---|---|---|---|
| Kein Eingang vorhanden | „Kein MIDI-Keyboard – anschließen“ | grau `#6f757e`, Chip neutral | gedimmt `#4a4f57`, ohne Rahmenfarbe | **Warte-Modus braucht ein MIDI-Keyboard** / Schließ ein Keyboard per USB an und drück eine Taste. Dann wartet myPiano bei jeder Note auf dich. |
| Eingang da, noch keine Taste (11b) | „<Gerät> – Taste drücken“ | gelb `#f7d154`, Chip `#2a2614` / Rand `#5c5226` / Text `#f3e3a1` | gedimmt | **Noch nicht verbunden** / Drück eine Taste am „<Gerät>“, damit myPiano es als Keyboard nutzt. Geräte, die keine Noten senden (z. B. Soundmodule), werden so nicht verwechselt. |
| Keyboard verbunden | „<Gerät>“ (wie heute) | grün/neutral wie heute | aktiv | (Tooltip der Sanduhr: **Warte-Modus (W)** / Die Wiedergabe hält vor jeder Note, bis du sie spielst.) |
| Klangquelle lädt | „<Name> – lädt…“ (im Klangquellen-Teil des Chips bzw. Menü) | Akzent `#9db8ff`, Chip `#1b2a47` / Rand `#3a5ea8` | unverändert | **Neue Klänge werden geladen** / Bis dahin spielt die bisherige Klangquelle weiter. Die Wiedergabe läuft ohne Unterbrechung. |
| MIDI-Ausgang getrennt | „<Gerät> getrennt“ | rot `#ff7a6b`, Chip `#2c1614` / Rand `#6b2f2a` / Text `#ffc2ba` | unverändert | **MIDI-Ausgang nicht mehr erreichbar** / myPiano spielt jetzt mit „<SoundFont>“. Steck das Gerät wieder ein und wähl es unter Klangquelle. + Hinweis über der Roll mit Button „Erneut verbinden“ |

Kontrast aller Chip-Texte ≥ 4,5:1 (Test). Wenn der Platz in der Leiste knapp ist (Responsive-Regel aus ui-redesign), wird zuerst der Zusatz nach „–“ gekürzt; der Tooltip bleibt.

**Audit-Aufgabe:** Alle Stellen finden, an denen ein Bedienelement deaktiviert sein kann (Warte-Modus, Loop-Tasten ohne Song, Latenz bei SoundFont, Trennpunkt ohne Klavierstimme, „Nur für diesen Song“ ohne Song …) und jeder einen Tooltip nach Regel 4 geben. Liste in diesem Dokument ergänzen.

**Ergebnis des Audits (Schritt 14):** Native Menüs (AppKit) kennen keine Tooltips; dort steht der Grund im Eintrag selbst (Regel 1 sinngemäß). Test `every_grayed_out_control_explains_itself` fährt die Lagen ab und fährt über jedes ausgegraute Element.

| Element | Wann aus | Erklärung |
|---|---|---|
| Sanduhr (Warte-Modus) | kein Keyboard bzw. noch keine Taste | Tooltip wie Tabelle oben |
| Play, Zurück, Loop | Startbildschirm (kein Song) | Tooltip **Kein Song geöffnet** / Öffne zuerst einen Song (⌘O) oder zieh eine MIDI-Datei ins Fenster. |
| Trennpunkt − / + | am tiefsten / höchsten Wert | Tooltip **Tiefster/Höchster Trennpunkt erreicht** / Tiefer als A0 (höher als C8) geht nicht. Mit + (−) oder „Auto“ zurück. |
| „Erneut verbinden“ | Gerät noch nicht wieder da | Tooltip **„<Gerät>“ ist nicht angeschlossen** / Steck das Gerät wieder ein, dann geht es hier weiter. |
| Zeile in „Zuletzt geöffnet“ (Startbildschirm) | Datei fehlt | Tooltip **Datei nicht gefunden** / Sie wurde verschoben oder gelöscht. … |
| Abschnitt Üben / Trennpunkt | ohne Klavierstimme | nicht aus, sondern ausgeblendet (Spezifikation Abschnitt 2) |
| Übe-Hilfen: Schalter „Tempo steigern“ (Schritt 15) | kein Loop (und noch aus) | Tooltip **Setze einen Loop mit A und B** / Tempo steigern macht jeden Loop-Durchlauf etwas schneller. Ohne Loop gibt es keine Durchläufe. Dazu Kontext-Satz „Tempo steigern wirkt erst mit einem Loop …“, wenn es an ist und der Loop fehlt. |
| Übe-Hilfen: Start/Ziel/Schritt − / + | am Grenzwert (25–100 %, Schritt 1–20 %; Start ≤ Ziel) | Tooltip **Tiefster/Höchster Wert erreicht** / <Feld>: <Grenze> % ist die Grenze. |
| Übe-Hilfen: „nur wenn fehlerfrei“ | kein Keyboard verbunden | Tooltip **Braucht ein MIDI-Keyboard** / Nur mit Keyboard weiß myPiano, ob ein Durchlauf fehlerfrei war. Ohne steigt das Tempo nach jedem Durchlauf. |
| Menü Klangquelle: „Nur für diesen Song“ | kein Song / keine Klangquelle | Text „… (erst einen Song öffnen)“ bzw. „(keine Klangquelle)“ |
| Menü Klangquelle: „Ordner im Finder zeigen“ | kein SoundFont-Ordner | „… (kein Ordner)“ |
| Menü Klangquelle: gemerkter Ausgang | nicht angeschlossen | „<Port> (MIDI-Ausgang, nicht angeschlossen)“ |
| Menü Klangquelle: SoundFont per `--soundfont` | immer (nur Anzeige) | „<Name> (--soundfont)“ |
| Menü Latenz-Ausgleich: „1 ms weniger“ | bei 0 ms | „1 ms weniger (schon 0 ms)“ |
| Menü Ablage → Zuletzt geöffnet | Datei fehlt / Liste leer | „<Titel> (nicht gefunden)“, „Keine Einträge“ |

## 2. Seitenleiste
- **Kontext-Satz** unter dem Übemodus, Box `#15171b`, Radius 8, 12 px, `text-2`, wichtige Wörter fett in `text`. Texte:
  - Rechts: „Du spielst die **rechte Hand**. Die linke spielt myPiano leise mit.“ + bei Warte-Modus an: „Im Warte-Modus wartet es nur auf rechts.“
  - Links: spiegelbildlich.
  - Beide: „Du spielst **beide Hände**. myPiano spielt nur die Begleitung.“ (+ Warte-Modus: „Im Warte-Modus wartet es auf beide Hände.“)
  - Ohne Klavierstimme / ohne Hände: Abschnitt „Üben“ ausblenden, kein Satz.
- **„i“-Knopf** (22 px, rund, Rand `#3a3f48`; aktiv: Akzentfläche) neben „Üben“ und „Trennpunkt“. Klick öffnet die Info-Box direkt darunter (gleicher Stil), erneuter Klick/Esc schließt. Texte:
  - Üben: **Übemodus** / Wähle, welche Hand du spielst. Die andere Hand spielt myPiano mit und zeigt sie blass an.
  - Trennpunkt: **Trennpunkt** / Bei „Auto“ teilt myPiano die Noten nach Lage und Handspanne auf. Landen Noten in der falschen Hand, verschieb die Grenze mit − / +. Gilt nur für diesen Song. Seit Schritt 18: „… verschieb die Grenze mit − / + (mit Loop nur dort) oder klick bei Pause auf die Note. Gilt nur für diesen Song.“ Darunter die Zeile „gilt für T. X–Y“ (Tooltip **Trennpunkt nur für den Loop** / − / + ändern nur diese Takte. Ohne Loop gilt der Trennpunkt für den ganzen Song.) mit „Zurücksetzen“ (Tooltip **Abschnitt zurücksetzen** / Die Noten im Loop folgen wieder dem Trennpunkt des Songs, auch einzeln geänderte.); ohne Loop, wenn es Abschnitte gibt: „gilt für den ganzen Song außer N Abschnitten“ (Tooltip **Abschnitte mit eigenem Trennpunkt** / Sie sind auf der Fortschrittsleiste markiert. Setz dort einen Loop, um sie zu ändern.).
  - Latenz-Ausgleich (im Menü/Sync-Test): **Latenz-Ausgleich** / Externe Geräte klingen etwas später. Stell den Wert so ein, dass Klang und Aufleuchten der Taste zusammenfallen (typisch 10–20 ms).
  - Klangquelle (im Menü als Unterzeile): **Klangquelle** / SoundFonts liegen auf dem Mac, MIDI-Ausgänge schicken die Noten an ein Gerät wie das MB PRO.DX.
- **Rollen-Etiketten** in der Stimmenliste, nur bei aktivem Übemodus „Rechts“/„Links“: „DU“ (Fläche = Stimmfarbe, Text `#0e0f12`, 10 px fett, Radius 4) an der geübten Hand, „APP“ (Rand `#3a3f48`, Text `#c9ccd1`) an der mitgespielten Hand. Bei „Beide“: beide Hände „DU“. Das ersetzt die Notwendigkeit von „R“/„L“ auf schmalen Balken (Backlog-Punkt „Hand-Kennzeichnung bei schmalen Balken“ damit erledigt; „R“/„L“ auf breiten Balken bleibt).

## 3. Erster Start
- Wird gezeigt, solange **die Bibliothek leer ist** (noch nie ein Song geöffnet). Ersetzt dann den Startbildschirm; danach erscheint wieder die Liste „Zuletzt geöffnet“.
- Aufbau (zentriert, max. 1120 px): Titel „Willkommen bei myPiano“ (32 px fett) + Unterzeile; drei Karten nebeneinander (schmal: untereinander):
  1. **Song öffnen** · „jetzt“ (hervorgehoben: Fläche `#16192a`, Rand `#3a5ea8`, Nummer in Akzent) – „Eine MIDI-Datei (.mid) hier hineinziehen oder „Öffnen“ wählen. Doppelklick im Finder geht auch.“
  2. **Stimmen prüfen** · „automatisch“ – „myPiano erkennt das Klavier und zeigt es an. Die Band spielt leise mit. Links in der Seitenleiste kannst du das ändern.“
  3. **Keyboard anschließen** · „optional“ – „Mit einem MIDI-Keyboard spielst du mit: Der Warte-Modus hält an, bis du die richtige Taste triffst.“ (Ist schon ein Keyboard verbunden: Karte zeigt ✓ „verbunden“.)
- Darunter große Ablagefläche (220 px hoch, 2 px gestrichelt `#3a3f48`, Radius 14) mit Pfeil-Icon, „MIDI-Datei hierher ziehen“ und Button „Datei auswählen…“.
- Fußzeile: „Tipp: Drück [?] für alle Tastenkürzel. Diese Übersicht findest du später unter Hilfe → Erste Schritte.“

## 4. Tastenkürzel-Übersicht
- Öffnen mit **?** (auch Menü Hilfe → Tastenkürzel), schließen mit Esc oder ?. Modal über dem abgedunkelten Fenster (`rgba(8,9,11,.92)`), Karte 720 px, Fläche `#16181d`, Rand `#2a2e36`, Radius 14.
- Zwei Spalten, Gruppen mit Großbuchstaben-Überschrift (11 px, `text-3`): **Wiedergabe** (Leertaste Play/Pause; ← → einen Takt zurück/vor), **Üben** (A Loop-Anfang, B Loop-Ende, L Loop an/aus, W Warte-Modus), **Datei** (⌘O Song öffnen), **Hilfe** (? diese Übersicht).
- Die Liste wird **aus derselben Quelle** erzeugt wie die Tastenbelegung (keine doppelte Pflege; Test: jede belegte Taste steht in der Übersicht).

## 5. Menü „Hilfe“
Neu im nativen Menü: „Erste Schritte“ (zeigt den Erster-Start-Bildschirm einmalig, auch mit gefüllter Bibliothek) und „Tastenkürzel…“ (?).

## Umsetzung: eigene Entscheidungen (Schritt 14)
Wo die Spezifikation nicht reichte, im selben Stil entschieden:
- **Tooltips selbst gezeichnet** (`src/ui/hint.rs`), nicht AppKits `.help()`: nur so gilt der Hinweis-Stil, und sie erscheinen auch an ausgegrauten Elementen. Ruhezeit 0,5 s, unter dem Element, kippt am Fensterrand; ein Klick blendet ihn aus, bis die Maus das Element verlässt. Gekürzte Namen behalten den nativen Volltext-Tooltip (`help_when_truncated`).
- **Ein Zustand im Chip**, Vorrang: Ausgang getrennt > Klangquelle lädt > Keyboard. „lädt…“ nur beim Wechsel/Hinzufügen; beim ersten Laden bleibt der Hinweis „Lädt Klänge…“ über der Roll.
- **„Taste drücken“** nur für Eingänge, die nicht wie der spielende bzw. gewählte MIDI-Ausgang heißen (ein Soundmodul ist kein Keyboard).
- **„getrennt“ bleibt**, bis eine Klangquelle gewählt oder neu verbunden wird; der Hinweis über der Roll verschwindet weiter beim nächsten Play.
- **Schmale Leiste:** Der Chip zeigt nur das Keyboard-Icon in der Zustandsfarbe; der Text steht im Tooltip.
- **„DU“-Fläche** = Stimmfarbe, so weit mit Weiß aufgehellt, bis `#0e0f12` darauf 4,5:1 erreicht (die dunkleren Linke-Hand-Töne kämen sonst nur auf ~4,3:1).
- **Erster Start** ersetzt den ganzen Bereich unter der Bedienleiste (Fortschritt, Seitenleiste, Bühne), scrollt bei wenig Höhe. Über Hilfe → „Erste Schritte“ geöffnet hat er oben rechts „Schließen“ und geht mit Esc zu.
- **Info-Texte Latenz/Klangquelle** stehen im Menü als ausgegraute Zeile unter der Überschrift (native Menüs haben keine Unterzeilen).
- **Menü „Tastenkürzel… (?)“**: das „?“ steht im Titel, weil AppKit „?“ nicht als Kürzel ohne ⌘ anzeigt.
- **Esc** schließt der Reihe nach: Übersicht, Info-Box, „Erste Schritte“. Solange die Übersicht offen ist, nimmt sie alle anderen Tasten.
- **Nicht in der Übersicht:** ↑/↓ des Sync-Tests (Entwicklerwerkzeug, nur mit `--sync-test`).
- Die gemeinsame Quelle ist `SHORTCUTS` in `src/app/shortcuts.rs`: Tastenbehandlung, Übersicht und ⌘O im Menü lesen dieselbe Tabelle.

## Ergänzungen Schritt 16
- **„Aa“** ist ein natives Menü (Notennamen, Akkorde in der Roll); Tooltip nach Regel 4: **Beschriftung** / Notennamen und Akkorde in der Roll ein- oder ausblenden.
- **Lautstärke-Regler** in der Stimmenzeile (nur beim Überfahren, sonst der Wert ≠ 100 % in text-3): Tooltip „Lautstärke X %“; stumm geschaltet blass mit **Stumm (Regler auf X %)** / Klick auf den Lautsprecher oder zieh den Regler, um die Stimme wieder zu hören. Nie ausgegraut (Regel 1 greift nicht).
- **Akkord-Etiketten** in der Roll: surface-2 mit 85 % Deckkraft, 12 px fett, Text `text`, Radius 4, ≥ 4,5 : 1 über jeder Balkenfarbe (Test).
