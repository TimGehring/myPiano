# 0005 – SoundFont: GeneralUser GS empfohlen, nicht im Repo

**Datum:** 2026-12-18 · **Status:** angenommen

## Kontext
Der Ton kommt aus `rustysynth`, der eine General-MIDI-SoundFont braucht. SoundFonts sind groß (30 bis 150 MB) und haben eigene Lizenzen. `rustysynth` 1.3 liest **nur SF2**: SF3 (Ogg-komprimierte Samples) lehnt es ab.

## Entscheidung
- **Empfehlung: GeneralUser GS** von S. Christian Collins (v2.0.x, `GeneralUser-GS.sf2`, ca. 31 MB, 261 Presets, 13 Drum-Kits, guter Flügel). Klein genug, um schnell zu laden (im Debug-Build ca. 90 ms).
  - Quelle: <https://www.schristiancollins.com/generaluser> (offizielle Download-Seite), Repo: <https://github.com/mrbumpy409/GeneralUser-GS>
  - Lizenz: eigene Lizenz „GeneralUser GS License v2.0“, Text: <https://github.com/mrbumpy409/GeneralUser-GS/blob/main/documentation/LICENSE.txt>
  - Kernaussagen (wörtlich): „You may use GeneralUser GS without restriction for your own music creation, private or commercial.“ und „Please feel free to use it in your software projects, and to modify the SoundFont bank or its packaging to suit your needs.“ Keine Namensnennungspflicht.
  - Einschränkungen: Weitergabe ist nicht ausdrücklich geregelt (nur „provided to the community free of charge“). Der Autor ist sich bei der Herkunft einzelner Samples „nicht 100 % sicher“ und weist darauf hin, dass das für kommerzielle Software relevant sein kann. Er bittet, **nicht direkt auf seine Download-Dateien zu verlinken**, sondern auf die Seite.
- **Alternative: FluidR3_GM** (Frank Wen, 2000–2002, 2008; Toby Smithe 2008), **MIT-Lizenz** (Copyright-Hinweis bei Weitergabe beilegen). Lizenztext: <https://metadata.ftp-master.debian.org/changelogs/main/f/fluid-soundfont/unstable_copyright>. Quelle: Debian-Paket `fluid-soundfont-gm` bzw. <http://deb.debian.org/debian/pool/main/f/fluid-soundfont/fluid-soundfont_3.1.orig.tar.gz>. Rechtlich die klarere Wahl, aber etwa 140 MB und damit langsamer zu laden.
- **Nicht im Repo:** `*.sf2` / `*.sf3` stehen in `.gitignore`. Jeder legt die SoundFont selbst ab.
- **Suchreihenfolge:** `--soundfont PFAD`, sonst die alphabetisch erste `*.sf2` in `~/Library/Application Support/myPiano/soundfonts/`. **Seit Schritt 11a:** die im Menü gewählte (global oder pro Song), erst ohne Wahl die erste, siehe [[0014-soundfont-auswahl]].
- **Fehlt sie** (oder ist sie unlesbar, oder es gibt kein Audiogerät): Die App läuft stumm mit `WallClock` weiter und zeigt den Grund als Hinweis über der Notenrolle. Kein Panic.

## Installation (GeneralUser GS)
1. Von <https://www.schristiancollins.com/generaluser> herunterladen und entpacken.
2. `mkdir -p ~/Library/Application\ Support/myPiano/soundfonts`
3. `GeneralUser-GS.sf2` dorthin kopieren. Alternativ: `cargo run -- --soundfont /pfad/zu/GeneralUser-GS.sf2`.

## Alternativen
- SoundFont ins Repo oder ins App-Bundle: bläht das Repo auf, und die Weitergabe ist bei GeneralUser GS nicht ausdrücklich erlaubt.
- Kleine GM-SoundFonts (z. B. TimGM6mb, GPL-2): klingen deutlich schlechter, und die GPL wäre fürs Bundle zu prüfen.
- Download beim ersten Start: erst mit App-Bundle sinnvoll (Backlog), dann Lizenz neu prüfen (FluidR3_GM wäre dafür unproblematischer).

## Folgen
- Ohne SoundFont gibt es keinen Ton. Der Hinweis in der UI sagt, wo sie hingehört.
- Für ein App-Bundle (`rune bundle`) muss das neu entschieden werden: mitliefern (dann eher FluidR3_GM, MIT) oder beim ersten Start laden. → [[0010-app-bundle]]: vorerst weder noch, das Bundle liest dieselbe Stelle in Application Support.
- Die SoundFont lädt im Hintergrund (`rune::task::spawn_reply`, ~90 ms Debug für GeneralUser GS); bis dahin zeigt die App „Lädt Klänge…“ und läuft mit der `WallClock`. Auch größere SoundFonts blockieren also das Fenster nicht.
