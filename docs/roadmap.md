# Roadmap

## MVP (Ziel: bis Neujahr 2027)
- [x] **0. Prototyp:** statische Klaviatur + fallende Demo-Tonleiter, Zeit per Button vorspulen
- [x] **1. MIDI-Import:** `.mid` laden (`midly`), Tempo-Map, Spuren auflisten
- [x] **2. Zeitachse:** echtes Abspielen (Play/Pause), flüssige Animation, Tempo-Regler
- [x] **3. Audio:** Wiedergabe über eine SoundFont (`rustysynth` + `cpal`), synchron zur UI
- [x] **4. Spurwahl:** Stimmen (Spur × Kanal) einzeln sichtbar/hörbar, Vorschlag beim Laden, Presets, Song öffnen per Dialog und Drag-and-drop ([[0006-stimmen-spurwahl]])
- [ ] **5. Notennamen & Akkorde:** Namen auf Noten und Tasten, Akkordname über der Klaviatur

## Danach (Backlog)
- [ ] MIDI-Keyboard (`midir`): Tasten live anzeigen, Modus „Warten auf richtige Taste“
- [ ] Loop-Bereich zum Üben einzelner Passagen
- [ ] Hände trennen: eine Klavierstimme in linke und rechte Hand aufteilen (Tonhöhe/Split-Punkt), getrennt sichtbar und hörbar
- [ ] Stimmenwahl pro Song speichern und beim nächsten Öffnen wiederherstellen
- [ ] Lautstärke pro Stimme (Regler statt nur an/aus; `SetVoiceGain` kann Werte zwischen 0 und 1 schon)
- [ ] Bibliothek mit zuletzt geöffneten Songs
- [ ] App-Bundle mit `rune bundle`
- [ ] (vielleicht) Audio → Noten per Transkription
