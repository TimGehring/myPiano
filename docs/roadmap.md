# Roadmap

## MVP (Ziel: bis Neujahr 2027)
- [x] **0. Prototyp:** statische Klaviatur + fallende Demo-Tonleiter, Zeit per Button vorspulen
- [x] **1. MIDI-Import:** `.mid` laden (`midly`), Tempo-Map, Spuren auflisten
- [x] **2. Zeitachse:** echtes Abspielen (Play/Pause), flüssige Animation, Tempo-Regler
- [x] **3. Audio:** Wiedergabe über eine SoundFont (`rustysynth` + `cpal`), synchron zur UI
- [x] **4. Spurwahl:** Stimmen (Spur × Kanal) einzeln sichtbar/hörbar, Vorschlag beim Laden, Presets, Song öffnen per Dialog und Drag-and-drop ([[0006-stimmen-spurwahl]])
- [x] **5. Notennamen & Akkorde:** gemeinsame Namenstabelle (C, C#, D, Es, …, B, H) für Tasten und Balken, Akkorderkennung per Schablonen pro Schlag, aktueller und nächster Akkord über der Klaviatur ([[0007-akkorderkennung]])

## Danach (Backlog)
- [ ] MIDI-Keyboard (`midir`): Tasten live anzeigen, Modus „Warten auf richtige Taste“
- [ ] Loop-Bereich zum Üben einzelner Passagen
- [ ] Hände trennen: eine Klavierstimme in linke und rechte Hand aufteilen (Tonhöhe/Split-Punkt), getrennt sichtbar und hörbar
- [ ] Stimmenwahl pro Song speichern und beim nächsten Öffnen wiederherstellen
- [ ] Lautstärke pro Stimme (Regler statt nur an/aus; `SetVoiceGain` kann Werte zwischen 0 und 1 schon)
- [ ] Bibliothek mit zuletzt geöffneten Songs
- [ ] App-Bundle mit `rune bundle`
- [ ] Tonart aus MIDI (Key-Signature-Meta) für Kreuz-/b-Schreibweise (z. B. Des statt C# in As-Dur, Ais in Fis-Dur)
- [ ] Akkordnamen als Markierungen in der Roll (am Beginn jeder Akkordspanne)
- [ ] (vielleicht) Audio → Noten per Transkription
