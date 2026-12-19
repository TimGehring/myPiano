# Roadmap

## MVP (Ziel: bis Neujahr 2027)
- [x] **0. Prototyp:** statische Klaviatur + fallende Demo-Tonleiter, Zeit per Button vorspulen
- [x] **1. MIDI-Import:** `.mid` laden (`midly`), Tempo-Map, Spuren auflisten
- [x] **2. Zeitachse:** echtes Abspielen (Play/Pause), flüssige Animation, Tempo-Regler
- [x] **3. Audio:** Wiedergabe über eine SoundFont (`rustysynth` + `cpal`), synchron zur UI
- [x] **4. Spurwahl:** Stimmen (Spur × Kanal) einzeln sichtbar/hörbar, Vorschlag beim Laden, Presets, Song öffnen per Dialog und Drag-and-drop ([[0006-stimmen-spurwahl]])
- [x] **5. Notennamen & Akkorde:** gemeinsame Namenstabelle (C, C#, D, Es, …, B, H) für Tasten und Balken, Akkorderkennung per Schablonen pro Schlag, aktueller und nächster Akkord über der Klaviatur ([[0007-akkorderkennung]])

## Nach dem MVP
- [x] **6. Fortschrittsleiste & Loop:** Leiste über den ganzen Song mit Taktstrichen und Positionsmarke (Live-Binding), Klick/Ziehen zum Springen, Loop A–B auf Taktgrenzen (Shift+Ziehen, Tasten A/B, L an/aus), Loop sample-genau im Sequencer, ← / → springen einen Takt ([[0008-loop-und-fortschrittsleiste]])
- [x] **7. UI/UX-Pass:** Design-Mockup und Spezifikation ([[ui-redesign]]), Umsetzung mit zentralen Tokens (`style.rs`), SVG-Icons, einklappbarer Seitenleiste und Klaviatur-Zoom ([[0009-ui-tokens-und-responsive]]). Mängelliste:
  - *Fehler:*
    - [x] Stimmen-Schalter aus der Spalte geschoben: Name wird mit „…“ gekürzt (Tooltip mit vollem Namen), Icon-Buttons haben feste 32 pt.
    - [x] Songtitel ohne „…“ abgeschnitten: „…“ + Tooltip, schmal höchstens 150 pt.
    - [x] Notennamen-Plaketten breiter als dünne Balken: Name nur auf Balken ≥ 22 × 24 pt, unten im Balken (Test `note_names_need_22_by_24_points`).
    - [x] Seitenleiste scrollt nicht: Ursache war der Scroll-Container `el()` (eine Zeile, die Liste wurde quer auf seine Höhe gestreckt), jetzt `col()` (Test `voice_list_scrolls`).
  - *Lesbarkeit:*
    - [x] Nur 8 Farben: 16er-Palette, ab Stimme 17 gestreift (Test `voices_from_17_repeat_the_palette_striped`).
    - [x] Keine Führungslinien: Linie an jeder weißen Taste, an C kräftiger.
    - [x] Akkordanzeige zu klein und links: zentriert, 44 pt (schmal 32), nächster Akkord daneben.
    - [x] Zu schmale Tasten bei 7 Oktaven: mindestens 18 pt, sonst Zoom auf die sichtbaren Noten (Test `zoomed_layout_keeps_a_minimum_key_width`). Scrollen statt Zoom nicht umgesetzt: Der Zoom reicht, Scrollen bräuchte synchrone Roll und mehr Bedienung ([[0009-ui-tokens-und-responsive]]).
  - *Struktur/Responsive:*
    - [x] Bedienleiste ohne Gruppen: Datei | Wiedergabe | Ansicht, Mitte fest zentriert, bricht nie um. Was nicht passt, fällt in der festgelegten Reihenfolge weg.
    - [x] Seitenleiste fest: einklappbar (56 pt mit Farbpunkten), unter 1100 pt automatisch zu (Tests `sidebar_collapses_automatically_in_a_narrow_window`, `sidebar_choice_holds_until_the_window_crosses_1100`).
- [x] **8. App-Bundle:** `rune bundle` (.app, Konfiguration in `Cargo.toml`), ad-hoc signiert, Demo-Song aus `Contents/Resources` statt `CARGO_MANIFEST_DIR`, SoundFont weiter aus Application Support, „Öffnen mit“ und Doppelklick (`App::on_open_files`), Platzhalter-Icon (SVG → .icns), `scripts/install.sh` ([[0010-app-bundle]])
- [x] **9. Auswahl pro Song & zuletzt geöffnet:** `library.json` in Application Support (Schlüssel = SHA-256 des Inhalts), pro Song Sehen/Hören pro Stimme (Spur + Kanal), Tempo, Loop A–B, Position; global Notennamen und Seitenleiste. Gebündelt gespeichert (1 s, beim Beenden), atomar, kaputte Datei als `.bak` gesichert. Startbildschirm mit den letzten 10 Songs statt Demo-Song, Menü Ablage → Zuletzt geöffnet ([[0011-bibliothek-pro-song]])
- [x] **10. MIDI-Keyboard:** `midir`, erstes Gerät automatisch, Hot-Plug, Gerätename und Auswahl in der Bedienleiste; gespielte Tasten live (Kontur), Feedback grün/rot, Warte-Modus (W) sample-genau im Audio-Thread (Akkorde ≤ 50 ms, Begleitung und Roll warten mit), „Meine Töne über die App spielen“ (global, Standard aus), Gerät weg → Pause + Hinweis ([[0012-midi-keyboard-und-warte-modus]]). Mit echtem MIDI-Keyboard getestet (2026-12-19): Ring, Feedback und Warte-Modus ok
- [x] **11a. SoundFont-Auswahl:** alle `*.sf2` im Ordner (neben der Bibliothek), Wahl im Menü am Gerät unter „Klangquelle“ (Haken, „SoundFont hinzufügen…“, „Ordner im Finder zeigen“, „Nur für diesen Song“), Drag-and-drop einer `.sf2` = hinzufügen + wählen; Wechsel im Hintergrund ohne Unterbrechung und ohne Sprung; global gespeichert, optional pro Song; fehlende Instrumente → rustysynth weicht aus, Hinweis „N Instrumente fehlen in dieser SoundFont“ ([[0014-soundfont-auswahl]])
- [x] **11b. Externes MIDI-Gerät als Klangquelle:** MIDI-Ausgänge im Menü „Klangquelle“ (Hot-Plug, global oder pro Song), stiller Audio-Stream bleibt die Uhr, Ereignisse mit Zeitstempel an einen eigenen MIDI-Sende-Thread, Latenz-Ausgleich pro Gerät (Untermenü, verzögert die Anzeige), eigener Kanal pro Stimme (Schlagzeug auf 10), stumm = nicht senden, Lautstärke über CC7, Chase nach Start/Sprung/Loop-Umbruch, All Notes Off bei Pause/Sprung/Wechsel/Beenden, Gerät weg → Pause + Rückfall auf die SoundFont. Dazu: Menü in „Eingabe (Keyboard)“ und „Klangquelle“ getrennt, Keyboard erst nach gesendeten Noten (Wahl gespeichert), SoundFont-Namen aus den Metadaten ([[0013-externes-midi-geraet-als-klangquelle]]). Testgerät: MB PRO.DX, Hörtest ok (Sync-Test, Bohemian Rhapsody, Pause/Sprung/Loop/Stumm; Latenz-Ausgleich 15 ms). Keyboard-Erkennung mit E-Piano getestet (2026-12-19): ohne Haken bis zur ersten Taste, nach Neustart direkt verbunden, eigene Töne über MB PRO.DX ohne Rückkopplung
- [x] **12. Architektur-Refactoring:** Cargo-Workspace mit `mypiano-core` (Domäne, Wiedergabe-Engine, Ports; ohne Rune/cpal/midir) und `mypiano-app` (Rune-UI, `State`, Adapter), `main.rs` und `playback.rs` in Module zerlegt, Grenzverletzungen bereinigt, Verhalten unverändert. Analyse und Plan: [[architecture-refactoring]], Entscheidung [[0015-ports-und-adapters]]. Umgesetzt 2026-12-19 (Phase A und B); die App blieb als Wurzelpaket, `song.rs` in Import, Tempo-Map, Paarung, Schlagraster und Stimmen geteilt. Dazu: CoreMIDI-Start wird bei Fehlschlag wiederholt
- [x] **13. Hände trennen:** Hände als eigene Stimmen (gleiche Spur/Kanal + Hand): Spuren mit Hand-Namen übernommen, eine Klavierstimme automatisch geteilt (Gedächtnis, Spannweite, Akkorde zusammen, Vorausschau um eine Gruppe), manueller Trennpunkt pro Song als Korrektur; Übemodus Rechte/Linke Hand/Beide in der Seitenleiste (andere Hand blass und hörbar, Warte-Modus nur für die geübte), Hände in zwei Abstufungen der Stimmfarbe mit „R“/„L“; alte Bibliothekseinträge gelten für beide Hände ([[0016-haende-trennen]], Bericht [[haende-trennen-bericht]]). Mit echtem Keyboard und der installierten App getestet (2026-12-19): Rechte Hand + Warte-Modus funktioniert gut, automatische Trennung beim Piano-Solo passt, Bibliothek nach dem Update intakt (zuletzt geöffnet, Song-Einstellungen inkl. MB PRO.DX/15 ms)
- [x] **14. UX-Pass 2: Erklären & Orientierung** ([[ux-pass-2]]): ein Hinweis-Stil für Tooltips und Info-Boxen (selbst gezeichnet, auch an ausgegrauten Elementen), Keyboard-Chip mit Zuständen (kein Eingang, „Taste drücken“, verbunden, Klangquelle lädt, Ausgang getrennt + „Erneut verbinden“ über der Roll), Audit aller ausgegrauten Bedienelemente (Liste in [[ux-pass-2]], Test fährt alle ab), Kontext-Satz zum Übemodus, „i“ bei Üben und Trennpunkt, Infozeilen zu Klangquelle und Latenz im Menü, Etiketten „DU“/„APP“ in der Stimmenliste, Erster Start bei leerer Bibliothek (drei Karten + Ablagefläche), Menü Hilfe → „Erste Schritte“ / „Tastenkürzel…“, Übersicht mit „?“ aus derselben Tabelle wie die Tastenbelegung ([[0017-tooltips-und-tastenkuerzel]]). Umgesetzt 2026-12-19; Chip-Zustände mit echtem Gerät noch prüfen
- [ ] **15. Übe-Hilfen:**
  - Vorzähler vor A: ein Takt Klick vor jedem Loop-Durchlauf (oder nur vor dem ersten)
  - „Langsam steigern“: Tempo pro Loop-Durchlauf um 5 % erhöhen, bis ein Zieltempo erreicht ist
- [ ] **16. Feinschliff:**
  - Lautstärke pro Stimme (Regler statt nur an/aus; `SetVoiceGain` kann Werte zwischen 0 und 1 schon)
  - Akkordnamen als Markierungen in der Roll (am Beginn jeder Akkordspanne)
  - Tonart aus MIDI (Key-Signature-Meta) für Kreuz-/b-Schreibweise (z. B. Des statt C# in As-Dur, Ais in Fis-Dur)
  - App-Icon (statt des Platzhalters aus Schritt 8)
  - Kleinkram

## Danach (Backlog)
- [ ] Beim SoundFont-/Klangquellen-Wechsel gerade gehaltene Töne im neuen Klang neu anschlagen (wie bei Loop-Anfang A).
- [ ] Trennpunkt pro Abschnitt: Hände-Korrektur für einen Bereich (z. B. Takte) statt nur global, für Stellen wie den Rock-Teil in Bohemian Rhapsody, wo ein globaler Trennpunkt den Rest des Songs verschlechtert ([[haende-trennen-bericht]])
- [x] Hand-Kennzeichnung auch bei schmalen Balken sichtbar machen (z. B. auf der Klaviatur oder als Legende R/L in der Seitenleiste): „R“/„L“ erscheint erst ab 22 pt Balkenbreite, bei normaler Fensterbreite also kaum. Erledigt mit Schritt 14: Etiketten „DU“/„APP“ in der Stimmenliste
- [ ] (vielleicht) Audio → Noten per Transkription
