# 0014 – SoundFont-Auswahl

**Datum:** 2026-12-19 · **Status:** angenommen (Schritt 11a)

## Kontext
Bisher lud myPiano die alphabetisch erste `*.sf2` im Ordner ([[0005-soundfont]]). Mehrere SoundFonts (z. B. ein guter Flügel und ein GM-Satz) sollen wählbar sein, ohne die Wiedergabe zu stören.

## Entscheidung
- **Ordner:** `soundfonts/` neben der Bibliothek, also `~/Library/Application Support/myPiano/soundfonts`, mit `MYPIANO_LIBRARY_DIR` dessen `soundfonts` (Prüfläufe und Tests nie im echten Ordner). Alle `*.sf2` darin, nach Namen sortiert, versteckte Dateien und SF3 nicht.
- **Wahl per Dateiname**, global in `library.json` (`globals.soundfont`). Pro Song nur, wenn „Nur für diesen Song“ an ist (`songs[].soundfont`). Fehlt die gewählte Datei, spielt die erste. `--soundfont PFAD` gilt, bis im Menü gewählt wird.
- **Menü:** im Menü am Gerät der Bedienleiste unter „Klangquelle“: SoundFonts mit Haken (beim Laden „(lädt…)“), „SoundFont hinzufügen…“, „Ordner im Finder zeigen“, „Nur für diesen Song“. Der Ordner wird beim Öffnen des Menüs neu gelesen: Im Finder Hinzugefügtes erscheint ohne Neustart.
- **Hinzufügen** per Dialog oder Drag-and-drop einer `.sf2` aufs Fenster: erst lesen (nur gültige SF2), dann in den Ordner kopieren und nehmen.
  - Kopiert wird unter einem versteckten Namen, dann umbenannt.
  - Gleicher Name mit anderem Inhalt → „Name 2.sf2“. Nichts wird überschrieben, die Quelle bleibt unverändert.
- **Wechsel ohne Unterbrechung:** Die neue SoundFont lädt im Hintergrund in einen **neuen Stream**, wie bei einem neuen Song. Bis dahin spielt die alte weiter.
  - Dann übernimmt `SwitchClock::switch_to` an derselben Position, mit Play/Pause, Tempo, Loop und Warte-Plan. Kein Sprung in der Roll.
  - Die alte Uhr hält an (Noten los, wie All Notes Off) und fällt nach 300 ms in einem eigenen Thread (`retire_clock`), damit sie ausklingt statt abzureißen.
  - Scheitert das Laden, spielt die alte weiter, der Haken geht zurück, Hinweis.
- **Fehlende Programme:** rustysynth weicht selbst aus. Zuerst auf dasselbe Programm in Bank 0, bei Schlagzeug auf Kit 128:0, sonst auf das Preset mit der kleinsten Nummer (in GM-SoundFonts Programm 0, Klavier).
  - Die App zählt die fehlenden Instrumente der Stimmen genauso (`soundfonts::missing_instruments`) und zeigt 6 s lang „N Instrumente fehlen in dieser SoundFont“. Im Log stehen die Namen.

## Alternativen
- **SoundFont im laufenden Synth tauschen** (ein Stream, neuer `Synthesizer` per Ring in den Audio-Thread): kein zweites Öffnen des Geräts. Aber das Anlegen eines Synthesizers alloziert und dürfte nicht im Callback passieren, alte und neue SoundFont müssten im Audio-Thread koexistieren, und der Rückweg zum Freigeben wäre neu. Der Weg über einen zweiten Stream gab es schon (Songwechsel, Wand-→Audio-Uhr) und ist getestet.
- **Wahl per Pfad statt Dateiname:** bräche beim Umziehen des Ordners. Verworfen.

## Folgen
- Kurz laufen zwei Streams gleichzeitig (Laden + Ausklingen). Bei großen SoundFonts liegen beide im Speicher, bis die alte fällt.
- Die Suche „erste `*.sf2`“ aus [[0005-soundfont]] gilt nur noch ohne Wahl.
