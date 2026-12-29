# 0027 – Pedal beim Anhalten lösen, beim Weiterspielen wiederherstellen

Stand: 29.12.2026. Plan und Befunde: [[dynamics]].

## Kontext
Die Wiedergabe schickte Haltepedal (CC64) und Sostenuto (CC66) aus der Datei mit, ließ sie beim Anhalten aber unten. Pause, Haltepunkt im Warte-Modus, Loop-Umbruch und Stummschalten schicken nur NoteOff (und am Gerät All Notes Off). Beides hält ein getretenes Pedal laut MIDI-Norm weiter: Die Töne klangen in der Pause und über den Loop-Anfang hinweg weiter. Beim Sprung spielte der Sequencer außerdem jedes Treten seit dem Songanfang nach.

## Entscheidung
- Der Sequencer führt pro Kanal den Stand der haltenden Pedale (CC64, CC66) mit, getrennt nach „wie der Song es will“ und „was der Synth hat“. Doppelte Werte schickt er nicht.
- **Anhalten** (`release_all`: Pause, Haltepunkt, Loop-Umbruch): erst NoteOff, dann die Pedale auf 0. **Weiter:** Play geht über `seek` (Reset, Stand der Stelle), der Warte-Modus über `restrike_held` (erst Pedal, dann Anschlag), der Umbruch stellt nach den Reglern den Stand bei A her.
- **Stummschalten:** Ist ein Kanal ganz stumm, wird sein Pedal gelöst und Treten dort nicht mehr gesendet; beim Wiedereinschalten kommt der Stand zurück.
- **Sprung:** pro Regler nur der letzte Wert vor der Stelle (Bank vor Program); RPN/NRPN-Folgen vollständig in Reihenfolge, weil die Reihenfolge dort zählt.
- **rustysynth:** Lösen und sofortiges Treten im selben Augenblick sieht es nicht (es wertet das Pedal erst beim nächsten 64-Sample-Block aus). Der Adapter stellt ein Treten nach einem Lösen auf demselben Kanal deshalb um einen Block zurück (`PedalDefer`, ~1,3 ms). Gemessen mit echter SoundFont (`real_soundfont_wrap_releases_pedalled_notes`): ohne das klingt der Ton nach dem Umbruch unverändert weiter, mit ihm ist er nach 0,1–0,4 s auf ~20 % abgeklungen.
- Das Leise-Pedal (CC67) hält nichts und läuft unverändert mit. rustysynth wertet CC66 und CC67 nicht aus (nur am MIDI-Ausgang wirksam); wir bilden sie nicht nach.
- Das Haltepedal des MIDI-Keyboards geht an den eigenen Synth („Meine Töne über die App spielen“): Treten nur mit dem Schalter, Lösen immer, beim Trennen des Geräts gilt es als gelöst.

## Folgen
- Ein Loop mit durchgehend getretenem Pedal klingt an B kurz „trocken“, wie bei einem Pianisten, der beim Zurückspringen abhebt.
- Ein Sprung schickt höchstens einen Wert pro Regler und Kanal; der Ring zum MIDI-Ausgang kann dadurch nicht mehr überlaufen.
