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
- [ ] **7. UI/UX-Pass:** erst Design-Mockup, dann Umsetzung. Mängelliste:
  - *Fehler:* Stimmen-Schalter werden bei langen Namen aus der Spalte geschoben (Name muss umbrechen oder gekürzt werden); Songtitel ohne „…“ abgeschnitten; Notennamen-Plaketten breiter als dünne Balken; Seitenleiste scrollt nicht.
  - *Lesbarkeit:* nur 8 Farben für bis zu 15+ Stimmen (Dopplungen); keine Führungslinien in der Roll; Akkordanzeige zu klein und links; bei 7 Oktaven zu schmale Tasten (Mindestbreite, Zoom/Scroll).
  - *Struktur/Responsive:* Bedienleiste ohne Gruppen (Datei | Wiedergabe | Ansicht), Umbruch bei schmalem Fenster; Seitenleiste mit fester Breite, soll einklappbar sein und bei kleinem Fenster automatisch zugehen.
- [ ] **8. App-Bundle:** `rune bundle` (.app/.dmg), Assets und SoundFont aus dem Bundle statt `CARGO_MANIFEST_DIR`, „Öffnen mit“ (`App::on_open_files`)
- [ ] **9. Auswahl pro Song & zuletzt geöffnet:** Stimmenwahl (und Loop, Tempo) pro Song speichern und beim nächsten Öffnen wiederherstellen; Liste der zuletzt geöffneten Songs
- [ ] **10. Hände trennen:** eine Klavierstimme in linke und rechte Hand aufteilen (Tonhöhe/Split-Punkt), getrennt sichtbar und hörbar
- [ ] **11. Feinschliff:** Lautstärke pro Stimme (Regler statt nur an/aus; `SetVoiceGain` kann Werte zwischen 0 und 1 schon), Akkordnamen als Markierungen in der Roll (am Beginn jeder Akkordspanne), Tonart aus MIDI (Key-Signature-Meta) für Kreuz-/b-Schreibweise (z. B. Des statt C# in As-Dur, Ais in Fis-Dur)

## Danach (Backlog)
- [ ] MIDI-Keyboard (`midir`): Tasten live anzeigen, Modus „Warten auf richtige Taste“
- [ ] Vorzähler vor A: ein Takt Klick vor jedem Loop-Durchlauf (oder nur vor dem ersten)
- [ ] „Langsam steigern“: Tempo pro Loop-Durchlauf um 5 % erhöhen, bis ein Zieltempo erreicht ist
- [ ] (vielleicht) Audio → Noten per Transkription
