# UI-Redesign (Schritt 7)

> Stand 18.12.2026, abgestimmt im Chat. Mockup (privat, nur Tim): https://claude.ai/artifact/EEgndJGxXDWeHUFsjLh56W
> Artboards: „Hauptfenster breit“ (1440×900), „Schmales Fenster“ (960×640), „Details“.

## Stil
Dunkel, ruhig, Mac-App-artig. Ein zurückhaltender Akzent (Blau) **nur** für UI-Zustände (Loop aktiv, Tempo-Regler), damit er nicht mit Stimmenfarben konkurriert. Kein heller Modus vorerst.

## Tokens
| Token | Wert | Verwendung |
|---|---|---|
| bg | `#0e0f12` | Fenster |
| surface | `#121418` | Bedienleiste, Seitenleiste, Roll-Fläche |
| surface-2 | `#1a1d22` | Buttons, ausgewählte Zeile |
| border | `#1d2026` / Controls `#2a2e36` | Trennlinien / Button-Rahmen |
| text | `#e8eaed` | Primärtext |
| text-2 | `#9aa0a6` | Sekundärtext (≥ 4,5:1 auf surface) |
| text-3 | `#858b94` | Notenanzahl, Nebeninfos |
| muted-icon | `#6f757e` | ausgeschaltete Icons |
| accent | `#9db8ff`, Fläche `#1b2a47`, Rand `#3a5ea8` | Loop aktiv, Tempo-Füllung |
| primary-btn | `#f2f3f5` auf Text `#0e0f12` | Play/Pause |
| Weiße Taste | `#f4f2ee`, Rand `#c9c6bf` | |
| Schwarze Taste | `#1b1c20` | |
| Radius | 8 px Controls, 6 px Segmente, 5 px Notenbalken | |
| Schrift | Runes Inter (nicht SF Pro, siehe [[0023-windows-port]]), Windows: Segoe UI, 13 px Standard, 11 px klein, Zahlen tabellarisch | |

### Stimmenpalette (16, Reihenfolge = Zuweisung)
`#5b9bff #ff9f43 #2ec4b6 #ff6b9a #f7d154 #a78bfa #6bcb77 #ff7a6b #4fd1e8 #c4e05a #e36bff #ffc08a #8ab4ff #7fe0c2 #ffa3c7 #d4b8ff`
Ab Stimme 17: Farbe wiederholen + Balken diagonal gestreift. Balken auf schwarzen Tasten: dieselbe Farbe ~35 % dunkler. Notenname auf Balken: `#0e0f12`, 11 px, fett.

## Layout (von oben nach unten)
1. **Bedienleiste, 52 px**, drei Gruppen:
   - links (flex 1): „Öffnen“ (Icon + Text; schmal: nur Icon) · Songtitel 13 px fett mit „…“ + Tooltip, darunter 11 px „15 Stimmen · 4/4 · 120 BPM“
   - Mitte (fest): Zum Anfang (36 px Icon) · **Play/Pause rund 40 px, hell** · Loop-Toggle (36 px, aktiv = accent) · Zeit „1:41 / 4:06“ (Gesamtzeit in text-3)
   - rechts (flex 1, rechtsbündig): „Tempo“ (schmal: weg) · Regler 140 px (schmal 80) · „75 %“ · Trenner · „Aa“-Toggle Notennamen · Seitenleiste-Toggle
   - **Fensterknöpfe (Ampel):** Die Bedienleiste ist die Titelleiste des Fensters (`App::titlebar`, 52 pt). Die nativen Knöpfe bleiben und sitzen vertikal zentriert in der Leiste (Rune zentriert sie selbst). Links bleibt so viel Platz frei, wie macOS meldet (`Cx::chrome_insets().leading` = rechte Kante des grünen Knopfs, gemessen 77 pt), plus 14 pt Abstand vor „Öffnen“. Der Freiraum liegt innerhalb der linken Gruppe, damit die Mitte zum Fenster zentriert bleibt.
   - **Vollbild:** keine Ampel, kein Freiraum („Öffnen“ am 16-pt-Rand). Blendet macOS oben Menü- und Titelleiste ein (Maus am oberen Rand), rückt der ganze Inhalt um deren Höhe nach unten (`chrome_insets().top`), statt die Bedienleiste zu verdecken.
   - **Wie eine native Titelleiste:** An freien Stellen der Bedienleiste zieht man das Fenster, ein Doppelklick zoomt (bzw. minimiert, je nach Systemeinstellung „Doppelklick auf Titelleiste“). Buttons und Regler behalten ihre Klicks (`.window_drag()`).
2. **Fortschrittsleiste, 44 px**: Spur 24 px hoch, Taktstriche (jeder 4. volle Höhe, sonst untere Hälfte), gespielter Teil leicht aufgehellt, Loop-Bereich accent 18 % + 2 px Ränder, Positionsmarke 2 px hell. Rechts daneben 11 px „Loop T. 24–30“, wenn aktiv.
3. **Körper**: Seitenleiste | Hauptbereich.
   - **Seitenleiste 288 px** (eingeklappt 56 px): Kopf „Stimmen“ + „2 sichtbar · 14 hörbar“; Presets als **Segment-Control** (3 gleich breite Segmente). Liste scrollt. **Zeile 44 px**: Farbquadrat 10 px · Name (13 px, eine Zeile, „…“ + Tooltip) über Notenanzahl (11 px) · **Icon-Buttons 👁 und 🔊** (32 px, Auge/Auge-durchgestrichen, Lautsprecher/durchgestrichen). Seit Schritt 16 rechts neben dem Lautsprecher: beim Überfahren der Zeile ein Lautstärke-Regler (52 px, 0–100 %), sonst klein der Wert in text-3 (11 px, Ziffern tabellarisch), nur wenn ≠ 100 % und nicht stumm (z. B. „50 %“). So bleiben die Namen voll lesbar. Sichtbare Stimme: Zeilenhintergrund surface-2, Name text; ausgeblendet: transparenter Hintergrund, Name text-2, Farbpunkt 55 % Deckkraft.
   - **Eingeklappt**: Aufklapp-Button + Farbpunkte der sichtbaren Stimmen (Tooltip mit Name). Unter ~1100 px Fensterbreite automatisch eingeklappt.
   - **Hauptbereich**, 16 px Innenabstand, 8 px Abstände: **Roll** (Rest der Höhe, surface, Radius 8) · **Akkordzeile** 64 px (schmal 48) · **Klaviatur** 150 px (schmal 112; schwarze Tasten 62 % Höhe, 60 % Breite).
4. **Roll**: Führungslinie an jeder weißen Taste `rgba(255,255,255,0.035)`, an jedem C `0.10`. Notenname nur, wenn Balken ≥ 22 px breit **und** ≥ 24 px hoch, unten im Balken.
5. **Akkordzeile**: zentriert, aktueller Akkord 44 px fett (schmal 32), daneben → nächster Akkord 22 px in text-3.
6. **Klaviatur**: Tastenbereich = sichtbare Stimmen (auf Oktaven gerundet), weiße Taste **mindestens 18 px**; reicht die Breite nicht, Bereich auf die sichtbaren Noten zuschneiden. Beschriftung nur an C („C4“), 10 px. Tasten-Glow in Stimmenfarbe.

## Responsive
- < ~1100 px: Seitenleiste automatisch eingeklappt, „Öffnen“ und „Tempo“ nur als Icon/ohne Label, Titel max. 150 px.
- Bedienleiste darf nie umbrechen oder abschneiden; was nicht passt, fällt in dieser Reihenfolge weg: Tempo-Label → Infozeile unter dem Titel → Zeitangabe Gesamtdauer.

## Umsetzung (Schritt 7, 18.12.2026)
Tokens in `src/style.rs`, Icons in `src/icons.rs`, Aufbau in `src/ui.rs`. Begründung der Struktur: [[0009-ui-tokens-und-responsive]]. Wo die Spezifikation nichts sagt, wurde im selben Stil entschieden:

- **Balken auf schwarzen Tasten:** Abdunklung pro Farbe statt fest 35 %: Faktor möglichst nah an 0,65 (0,64 für Orange und Grün, 0,66 für Rosa, sonst 0,65), sodass der Notenname überall ≥ 4,6 : 1 erreicht (`style::BLACK_KEY_PALETTE`, Test streng ≥ 4,5). Mit fest 0,65 kam Grün nur auf 4,499 : 1.
- **Notenname auf schwarzen Tasten:** #0e0f12 hätte auf den dunkleren Balken nur 3,3–5,6 : 1. Dort gilt die kontrastreichere von #0e0f12 und Weiß. Auf weißen Tasten immer #0e0f12.
- **Beschriftung „C4“** auf weißen Tasten: `#5f646c` statt muted-icon (dieses hätte nur 4,2 : 1 auf `#f4f2ee`). Sichtbar wie die Notennamen nur mit „Aa“.
- **Streifen ab Stimme 17:** diagonal „/“, 3 pt breit alle 8 pt, schwarz mit 28 % Deckkraft über der Stimmenfarbe (auch im Farbpunkt).
- **Loop aus** (gesetzt, aber nicht aktiv): Bereich weiß 7 % mit Rändern in muted-icon. Akzent bleibt dem aktiven Loop vorbehalten.
- **Taktstriche:** muted-icon mit 55 %; zu enge Takte zeigen nur jeden 2./4./8./… Takt (Zweierpotenz, damit die Takte 1, 5, 9 mit voller Höhe bleiben). „Loop T. a–b“ steht in Akzentfarbe, bei einem Takt „Loop T. a“.
- **Hover** auf Icon-Buttons: weiß 5 % über der Fläche; Play: schwarz 8 %.
- **„Aa“ an:** surface-2 mit Rahmen, Text in text; aus: transparent, muted-icon. Seit Schritt 16 ein Menü (Notennamen, Akkorde in der Roll), „an“ heißt: mindestens eins davon an. Seitenleisten-Toggle: Icon in text-2, Zustand nur für Bedienungshilfen (`checked`).
- **Segment-Control:** Spur in bg mit Rahmen, gewähltes Segment surface-2. Gewählt ist ein Preset nur, wenn die aktuelle Auswahl genau ihm entspricht (der Vorschlag beim Laden ist meist keins).
- **Akkordzeile:** Der aktuelle Akkord steht genau in der Mitte, „→ nächster“ links bündig rechts daneben. So wandert der aktuelle nicht, wenn der nächste breiter wird. Schmal: 32 pt und 18 pt.
- **Zeit:** aktuelle Zeit live, Gesamtdauer statisch in text-3.
- **Infozeile:** Taktart und Tempo am Songanfang (spätere Wechsel zählen nicht, Bohemian Rhapsody zeigt „2/4 · 78 BPM“). Ohne Tempo-Event 120 BPM, SMPTE-Dateien ohne BPM.
- **Seitenleiste:** Eine Wahl per Button gilt, bis das Fenster die 1100-pt-Schwelle überquert; danach wieder automatisch.
- **Wegfallen in der Bedienleiste:** Tempo-Label unter 1100 pt, Infozeile unter 860 pt, Gesamtdauer unter 820 pt (darunter auch Tempo-Regler 52 pt, ohne Trenner vor „Aa“; seit Schritt 10 mit Warte-Schalter und Keyboard-Icon). Mindestgröße des Fensters 720 × 560 pt, Startgröße 1280 × 800 pt.
- **Klaviatur:** höchstens 56 pt pro weißer Taste (bei wenigen Oktaven stehen Roll und Klaviatur zentriert). Reicht die Breite bei 18 pt nicht, Zoom auf die sichtbaren Noten plus so viel Umgebung, wie bei 18 pt passt. Passen die Noten allein nicht, werden die Tasten schmaler.
- **Hinweise** über der Roll („Lädt Klänge…“, Fehler): gedämpftes Bernstein, weder Akzent noch Stimmenfarbe.

