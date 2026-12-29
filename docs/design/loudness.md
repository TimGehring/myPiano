# Lautstärke: Limiter und Ausgleich pro SoundFont

> Stand 29.12.2026: umgesetzt (Teil a und b). Entscheidung: [[0028-limiter-und-lautstaerke-ausgleich]].

## 1. Befund
Gemessen offline mit rustysynth (48 kHz, Standard-Settings wie die App, kein Zusatz-Gain), Lautheit nach ITU-R BS.1770 (K-gewichtet, gegatet, LUFS). Fünf Songs: *You Can Win If You Want*, *Geronimo's Cadillac* (2015), *With a Little Love*, *Geronimo* (Collection), *Bohemian Rhapsody* (Klavier solo, FM-E-Piano).

| SoundFont | Abstand zu GeneralUser GS je Song (dB) | Spanne | Spitzen im Bandmix |
|---|---|---|---|
| MuseScore General | +0,5 / +1,8 / +1,9 / +2,9 / +3,2 | 2,6 | bis −0,3 dBFS |
| Arachno 1.0 | +3,8 / +4,8 / +6,9 / +3,7 / +1,9 | 5,0 | bis +0,6 dBFS |
| Timbres of Heaven 3.4 | +8,7 / +12,4 / +12,6 / +11,0 / +10,9 | 3,9 | **+5 bis +18 dBFS** |

- TOH übersteuert: Die App schreibt die Samples ungebremst in den f32-Puffer, über 1,0 clippt das System hart (0,05–0,24 % der Samples).
- Ein fester Wert pro SoundFont kann die Spanne nicht aufheben: Er verschiebt alle Songs gleich. Bestmöglich wäre ±1,3 (MuseScore), ±2,5 (Arachno), ±1,9 dB (TOH). Ursache ist vor allem, dass die SoundFonts verschieden stark auf die Velocity reagieren (*You Can Win* spielt im Median mit Velocity 113, die anderen um 82) und einzelne Instrumente verschieden laut sind. Entschieden (29.12.2026): ein Wert pro SoundFont, Ziel ±3 dB zu GeneralUser.
- Nebenbefund: Das Klavier von MuseScore General (0:0 „Grand Piano“) ist in rustysynth bei Velocity 64–107 rund 25 dB zu leise (überlagerte Velocity-Zonen mit hoher Dämpfung; darunter und ab 108 normal). Nicht Teil dieses Plans.

## 2. Limiter am Master-Ausgang (Commit a)
- **Ort:** `engine::Master`, im Audio-Callback nach dem Mischen von Song- und Live-Synth, vor dem Schreiben in den cpal-Puffer. Nur für den eingebauten Klang: Der Stream für einen MIDI-Ausgang (stiller Takt) bekommt keinen.
- **Kennlinie:** gedächtnisloser weicher Clipper pro Sample. Bis zur Schwelle `T` = −2 dBFS (0,794) gilt `y = x` **bitgleich**; darüber `y = ±(T + (1 − T) · tanh((|x| − T) / (1 − T)))`: stetig mit stetiger Steigung bei `T`, nähert sich 1,0, überschreitet es nie. Nicht endliche Werte werden 0.
- **Warum kein Limiter mit Hüllkurve:** Ein Limiter mit Attack/Release dämpft nach einer Spitze auch die leiseren Samples danach; normale Pegel blieben dann nicht unverändert. Der Clipper hat keinen Zustand, kostet einen Vergleich pro Sample und braucht weder Lock noch Allokation. Preis: Bei großen Überschreitungen verzerrt er hörbar. Dagegen hilft der Ausgleich (Teil 3), der die lauten SoundFonts vorher absenkt.
- **Kosten:** offline gemessen (Release, echte Engine mit rustysynth, 512 Frames pro Puffer): 0,46–0,47 µs je Puffer (0,004 % des Budgets), ganze Engine 83,9 → 84,2 µs ([[performance]]).
- **Tests:** unter der Schwelle bitgleich (Raster über alle Beträge bis `T` und ein echtes Signal), nie über 1,0 (auch ±10⁶, ±∞, NaN), stetig und monoton; Engine mit und ohne Master; mit TOH im Bandmix (fünf Songs) kein Sample über 1,0 (ignorierter Test, braucht SoundFonts und private MIDI-Dateien).

## 3. Ausgleich pro SoundFont (Commit b)
### Messen
- **Referenzstück** `assets/midi/loudness-ref.mid` (eigenes, `examples/make_loudness_ref_mid.rs`): Klavier mit Akkorden und Melodie, dazu Band (Schlagzeug-Standardkit, E-Bass 33, Gitarre 27, Streicher 48, Pad 89, Alt-Sax 65, E-Piano 4), 16 Takte bei 120 BPM, das Ganze dreimal mit Velocity × 0,70 / 0,95 / 1,20: 96 s. Die vorhandenen Testdateien taugen nicht: `test.mid` ist nur Klavier ohne Program Change (MuseScore misst wegen des Klavierfehlers 15 dB daneben), `test-dynamics.mid` nur Klavier und Streicher, `test-format0.mid` hat nur eine Kickdrum. Verglichen: schlimmster Fehler über die fünf Songs 2,93 dB (Referenz), 3,3 (ohne Dynamikstufen), 4,4 (`test-dynamics.mid`), 18 (`test.mid`); Median über alle 128 Programme einzeln: 5,1.
- **Wie:** im Hintergrund, auf demselben Weg wie die Wiedergabe (`midi_out::mixing_sequencer` → `Transport` → `RustySynth`, 48 kHz, offline), Lautheit nach BS.1770 (`loudness::Meter` im Kern: K-Filter, 400-ms-Blöcke mit 75 % Überlappung, Gate −70 LUFS absolut und −10 LU relativ). Dauer im Fenster (Release) 1,0 s für Timbres of Heaven (gemessen 29.12.2026).
- **Ausgleich** = `REFERENCE_LUFS − gemessen`, auf ±18 dB begrenzt. `REFERENCE_LUFS` = −22,96 LUFS ist der Messwert von GeneralUser GS 2.0 mit dem Referenzstück auf dem Weg der App (Mischsequencer mit CC7 pro Stimme; ein einfacher MIDI-Player misst −23,24), als Konstante im Code: GeneralUser muss nicht installiert sein (ignorierter Test prüft die Konstante gegen die Datei). GeneralUser selbst bekommt so 0 dB.
- **Nur beim ersten Laden:** Wird eine SoundFont geladen, die die Bibliothek nicht kennt, misst der Hintergrund-Job, bevor der Stream startet (bis dahin „Lädt Klänge…“ bzw. spielt die alte weiter). Danach steht der Wert in der Bibliothek.

### Schlüssel und Bibliothek
- Schlüssel ist der **SHA-256 der SoundFont-Datei**. Gerechnet wird er beim Lesen der Datei mit (`Read`-Hülle um den Reader von rustysynth, `rune_sha::Sha256` stückweise): kein zweiter Lesedurchgang, auch bei 1,2 GB nicht.
- Damit nicht jeder Start hasht, trägt jeder Eintrag zusätzlich Dateiname, Größe und Änderungszeit. Passen die drei, gilt der Eintrag ohne Hash; sonst wird beim Laden gehasht und per Hash gesucht (umbenannt oder kopiert: derselbe Eintrag, Name und Zeit werden nachgeführt).
- `library.json`, neu oben: `"soundfonts": [ { "sha256", "file", "size", "modified", "lufs", "trim_db", "method" } ]`. `lufs` = Messwert, `trim_db` = Nachjustierung von Hand, `method` = Version von Messung und Referenzstück (ändert sich eins davon, wird neu gemessen, `trim_db` bleibt). Fehlt das Feld: keine Einträge. Schema bleibt 1.

### Anwenden
- **Master-Gain** im Audio-Thread (`engine::Master`, vor dem Limiter): `Command::SetOutputGain(g)` (ändert den Anker nicht), `Clock::set_output_gain`. Neue Werte gleiten in 50 ms linear (kein Knacken). Ein neuer Stream startet **gleich** mit seinem Gain, ohne Rampe: Beim SoundFont-Wechsel klingt die alte mit ihrem Gain 300 ms aus, die neue setzt mit ihrem ein, beide also angeglichen, kein Sprung.
- Gilt für Song und eigene Töne (beide Synths), nicht für den MIDI-Ausgang.
- Gain = 10^((Ausgleich + Nachjustierung) / 20).

### Bedienung
- Menü am Gerät, Abschnitt „Klangquelle“, wenn eine SoundFont spielt: Untermenü **„Lautstärke: Messwert“** bzw. „Lautstärke: Messwert +2 dB“. Darin eine Zeile zur Erklärung („Gemessen: −11,5 dB gegenüber GeneralUser GS“), „1 dB leiser“, „1 dB lauter“, dann feste Stufen −6 … +6 dB um den Messwert (Haken am aktuellen), Bereich ±12 dB. Ein natives Menü kann keinen Schieberegler enthalten (wie beim Latenz-Ausgleich, [[0013-externes-midi-geraet-als-klangquelle]]); gleiche Bauart wie dort.
- Texte über die Texttabelle (DE/EN).
- Wirkt sofort (Rampe 50 ms), gespeichert in `trim_db` des Eintrags.

### Tests
- Kern: Meter (K-Filter-Koeffizienten bei 48 kHz wie in BS.1770, 997-Hz-Sinus mit 0 dBFS auf einem Kanal ≈ −3,01 LUFS, Stille → kein Wert), Gain-Rampe ohne Sprung, `SetOutputGain` über die `AudioClock`, Bibliothek (Suche per Datei, per Hash, Nachführen).
- JSON: Rundreise, unbrauchbare Einträge fallen weg.
- App: Menü mit Untermenü nur bei SoundFont, Nachjustieren schickt den Gain an die Uhr und speichert, Wechsel startet die neue Uhr mit dem gespeicherten Gain, MIDI-Ausgang ohne Ausgleich.
- Ignoriert (braucht SoundFonts in `MYPIANO_SOUNDFONT_DIR` und die privaten MIDI-Dateien): die fünf Songs mit TOH, Arachno und MuseScore nach Ausgleich innerhalb ±3 dB zu GeneralUser; `REFERENCE_LUFS` passt zu GeneralUser; mit TOH kein Sample über 1,0.

## 4. Ergebnis (29.12.2026)
Abstand zu GeneralUser GS je Song nach dem Ausgleich, Reihenfolge wie in Abschnitt 1 (`loudness_compensation_brings_songs_close_to_generaluser`, Release):

| SoundFont | Ausgleich | Abstand je Song (dB) | größter |
|---|---|---|---|
| Timbres of Heaven 3.4 | −11,66 dB | −2,92 / +0,74 / +0,95 / −0,62 / −0,84 | 2,92 |
| Arachno 1.0 | −3,97 dB | −0,17 / +0,81 / +2,93 / −0,29 / −2,10 | 2,93 |
| MuseScore General | −2,77 dB | −2,23 / −1,00 / −0,89 / +0,17 / +0,39 | 2,23 |

- Alle innerhalb ±3 dB, knapp bei *You Can Win* (TOH) und *With a Little Love* (Arachno). Vorher: bis +12,6 dB (TOH).
- Mit TOH ohne Ausgleich und mit Clipper kein Sample über 1,0 (vorher bis +17,6 dBFS).
- Im Fenster geprüft (eigener Bibliotheksordner, `--soundfont` TOH): erster Start misst (1,0 s, −11,3 LUFS, Ausgleich −11,7 dB), Hash gleich `shasum -a 256`, zweiter Start misst nicht.

