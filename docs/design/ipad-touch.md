# iPad: Touch-Bedienung (Schritt 20, Teil 2)

> Stand 20.12.2026, abgestimmt im Chat. Mockup (privat): https://claude.ai/artifact/EEgndJGxXDWeHUFsjLh56W, Seite „iPad“ (Artboards „iPad quer – Üben“ und „iPad quer – Stimmen & Üben geöffnet“).
> Zielgerät: iPad Pro 11" (4. Gen.), **Hauptnutzung: Querformat auf dem Notenständer** (1194 × 834 pt). Hochformat und Split View: funktionsfähig, aber nicht optimiert (siehe unten).
> Tokens/Farben: unverändert aus [[ui-redesign]] / `style.rs`. Diese Datei beschreibt nur, was auf Touch anders ist. Mac und Windows ändern sich nicht.

## Grundregeln Touch
1. **Trefferflächen ≥ 44 × 44 pt** für alles Bedienbare (Apple HIG). Sichtbare Icons dürfen kleiner sein, die Fläche nicht.
2. **Nichts hängt an Hover.** Alles, was am Mac beim Überfahren erscheint, ist auf dem iPad per Tipp erreichbar.
3. **Tooltips per langem Druck** (~0,5 s) im bestehenden Hinweis-Stil (ux-pass-2), verschwinden beim Loslassen. Ausgegraute Elemente zeigen ihren Grund ebenfalls per langem Druck.
4. **Sicherer Bereich:** Inhalte beginnen unter der Statusleiste (`Cx::safe_area()`); kein eigener Statusbalken.
5. **Tastenkürzel** nur, wenn eine Hardware-Tastatur angeschlossen ist (dann wie am Mac, inkl. ?-Übersicht). Ohne Tastatur keine Hinweise auf Kürzel (z. B. „Drück ?“ im Willkommensbildschirm ausblenden).

## Layout quer (1194 × 834 pt)
Von oben nach unten: sicherer Bereich (24 pt) · Bedienleiste 64 pt · Fortschrittsleiste 56 pt · Hauptbereich (Innenabstand 12/16/16, Abstände 6): Roll (Rest) · Akkordzeile 52 pt (Akkord 40 pt fett, nächster 20 pt) · Klaviatur 170 pt (schwarze Tasten 104 pt). **Keine feste Seitenleiste** – Roll und Klaviatur nutzen die volle Breite; bei C2–C6 ergibt das ~40 pt pro weiße Taste.

### Bedienleiste (64 pt, Knöpfe 44 pt, Radius 10)
- **Links:** ☰-Knopf „Stimmen & Üben“ (öffnet das Panel; aktiv = Akzentfläche) · Songtitel 15 pt fett (max. 260 pt, „…“) · darunter 12 pt Tonart/Takt/BPM.
- **Mitte (fest):** Zum Anfang · **Play/Pause rund 56 pt** · Loop · Warte-Modus · Zeit 15 pt (Gesamtzeit in text-3).
- **Rechts:** **Tempo-Knopf** („75 %“ mit Tacho-Icon) – Tipp öffnet ein Popover mit großem Regler (Griff 28 pt) und den Übe-Hilfen „Tempo steigern“ · Keyboard-Chip (44 pt hoch, Zustände wie Mac) · „Aa“-Knopf (Menü wie Mac).
- Öffnen/Zuletzt geöffnet/Erste Schritte: über das Menü wie unter Windows (`platform.rs`), erreichbar über einen Eintrag im ☰-Panel oder im Willkommensbildschirm.

### Fortschrittsleiste (56 pt)
- Spur 28 pt hoch, Radius 8, Taktstriche wie Mac.
- **Loop mit Griffen:** an A und B je ein Griff (18 × 34 pt sichtbar, Trefferfläche 44 pt), beschriftet „A“/„B“, Akzentfarbe; mit dem Finger ziehen, rastet auf Takte. Ersetzt Shift+Ziehen. Ohne Loop: langer Druck auf die Leiste setzt einen Loop über den gedrückten Takt (2 Takte), danach Griffe ziehen.
- Tippen = springen (Seek beim Loslassen, wie Mac).

## Panel „Stimmen & Üben“ (statt Seitenleiste)
- Schwebt über der Roll: links 12 pt, oben unter der Fortschrittsleiste, unten 12 pt Abstand, **380 pt breit**, Radius 16, Fläche `#16181d`, Rand `#2a2e36`, Schatten. Dahinter Abdunklung `rgba(0,0,0,.45)`; Tipp darauf oder × schließt.
- Inhalt wie die Mac-Seitenleiste (Übemodus-Segment 40 pt hoch, Kontext-Satz, Trennpunkt mit 44-pt-Knöpfen, Übe-Hilfen, Stimmenliste, Presets), Schrift eine Stufe größer (Namen 15 pt).
- **Stimmen-Zeile 56 pt:** Farbquadrat 12 pt · Name + Notenanzahl · DU/APP · Auge (44 pt) · **Lautstärke-Knopf mit Wert** („100“, 56 × 44 pt).
- **Lautstärke per Tipp:** Tipp auf den Wert klappt unter der Zeile einen großen Regler auf (Griff 28 pt, Lautsprecher-Icons links/rechts), Zeile bekommt Akzentrand. Tipp auf den Wert erneut oder auf eine andere Zeile klappt zu. Stumm: Doppeltipp auf den Wert (oder Regler auf 0).
- Während der Wiedergabe darf das Panel offen sein; Änderungen wirken sofort (wie Mac).

## Hochformat und Split View
- **Hochformat (834 × 1194):** gleiche Struktur; Roll wird höher, Klaviatur bleibt 170 pt; Bedienleiste: Tempo-Knopf zeigt nur „75 %“, Keyboard-Chip nur Punkt + Icon.
- **Split View / Stage Manager:** ab 590 pt Breite reduzierte Leiste (Titel ausgeblendet, Zeit nur aktuell); darunter: nur Play/Pause, Zeit, ☰ – Rest im Panel. Nicht optimieren, nur nichts überlappen lassen.

## Plattform-Verhalten iOS (aus ipad-port.md)
- AVAudioSession „Wiedergabe“ (Stummschalter ignoriert), Unterbrechung (Anruf, andere App) → **anhalten** statt stumm weiterlaufen; nach Ende nicht automatisch weiterspielen.
- Songs aus der Dateien-App in den App-Ordner kopieren, damit „Zuletzt geöffnet“ funktioniert; SoundFonts ebenso.
- Speicherwarnung: während der Wiedergabe nie entladen; im Stand große SoundFont freigeben → kleine; nie zwei große gleichzeitig.
- „Öffnen in…“ / Teilen von .mid an myPiano.
