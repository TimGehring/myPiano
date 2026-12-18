# Roadmap

## MVP (Ziel: bis Neujahr 2027)
- [x] **0. Prototyp:** statische Klaviatur + fallende Demo-Tonleiter, Zeit per Button vorspulen
- [x] **1. MIDI-Import:** `.mid` laden (`midly`), Tempo-Map, Spuren auflisten
- [x] **2. Zeitachse:** echtes Abspielen (Play/Pause), flüssige Animation, Tempo-Regler
- [ ] **3. Audio:** Wiedergabe über eine SoundFont (`rustysynth` + `cpal`), synchron zur UI
- [ ] **4. Spurwahl:** Melodie / Begleitung / beides, nicht gewählte Spuren leiser oder stumm
- [ ] **5. Notennamen & Akkorde:** Namen auf Noten und Tasten, Akkordname über der Klaviatur

## Danach (Backlog)
- [ ] MIDI-Keyboard (`midir`): Tasten live anzeigen, Modus „Warten auf richtige Taste“
- [ ] Loop-Bereich zum Üben einzelner Passagen
- [ ] Bibliothek mit zuletzt geöffneten Songs
- [ ] App-Bundle mit `rune bundle`
- [ ] (vielleicht) Audio → Noten per Transkription
