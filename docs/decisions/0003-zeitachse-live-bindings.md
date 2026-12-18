# 0003 – Zeitachse über Live-Bindings, Audio als Master-Clock

**Datum:** 2026-12-18 · **Status:** angenommen (umgesetzt in Schritt 2, vorerst mit `WallClock` statt Audio)

## Kontext
Die Notenrolle muss bei 60 bis 120 Hz flüssig laufen und exakt zum Ton passen. Rune kann die View jeden Frame neu bauen (`poll` gibt `true` zurück). Das kostet aber Layout-Arbeit für jedes Noten-Element in jedem Frame.

## Entscheidung
- Bewegung läuft über `Live<T>`-Bindings (`live_offset`, `live_opacity`, `LiveText`). Sie lassen sich aus jedem Thread setzen, ohne `view()` neu aufzurufen (siehe Rune `examples/live-values`; laut Doku auch aus Audio-Callbacks panic-frei).
- Die Audio-Ausgabe bestimmt die Song-Position. Ein Display-Clock-Thread extrapoliert zwischen den Audio-Puffern.

## Alternativen
- `poll` + View-Rebuild pro Frame: einfacher, skaliert aber schlecht bei vielen Noten.
- Wanduhr als Master-Clock: driftet mit der Zeit gegenüber dem Ton.

## Folgen
Mehr Threads und etwas Synchronisation, dafür eine flüssige Roll ohne Rebuilds. Tests laufen über einen `VirtualClock`.

## Nachtrag (2026-12-18, Schritt 3 umgesetzt)
Mit echtem Audio (cpal + rustysynth) ging die Entscheidung auf, an vier Stellen aber anders als zuerst geplant:

1. **Zeitbasis ist die Uhr des Audio-Streams, nicht die Wanduhr.** Der Anker sollte `wall_time` tragen. Stattdessen trägt er cpals `timestamp().playback` (wann das erste Sample des Puffers zu hören ist, inkl. Gerätelatenz), und die `AudioClock` liest „jetzt“ über `Stream::now()` auf derselben Uhr (macOS: `mach_absolute_time`). *Grund:* So ist die Ausgabelatenz eingerechnet, ohne zwei Uhren ineinander umzurechnen oder einen Versatz zu schätzen.
2. **Gleichmäßige Extrapolation ohne Klemme.** `ClockAnchor::position` klemmt `now − at` auf ≥ 0. Weil `at` um die Latenz in der Zukunft liegt und die Latenz länger ist als ein Puffer (gemessen 14 ms gegenüber 11,6 ms), stand die Position damit bis zum nächsten Puffer still: ein Sägezahn von einem Puffer, die Roll hätte im Puffertakt geruckelt. Audio-Anker werden deshalb ohne Klemme extrapoliert (`pos + (now − at) × speed`), nach unten begrenzt durch `floor` = Position des letzten Play/Seek. Danach war der Abstand zur Wanduhr über die ganze Messung konstant.
3. **Befehle mit laufender Nummer und UI-Vorhersage.** Der Audio-Thread bestätigt einen Befehl erst mit dem nächsten Puffer. Ohne Vorhersage hätte die UI direkt nach einem Klick noch den alten Zustand gelesen (Play-Button, Position nach Seek). Jeder Befehl trägt deshalb eine Nummer, der Audio-Thread veröffentlicht die zuletzt verarbeitete (`applied`), und bis dahin gilt auf der UI-Seite ein vorhergesagter Anker. Der vorhergesagte Anker setzt an der **gerade sichtbaren** Position an, damit nichts springt.
4. **Pause an der sichtbaren Position.** Der Sequencer ist dem Gehörten um Latenz + Puffer voraus. Trug der Pause-Anker die Sequencer-Position, sprang die Roll beim Anhalten um bis zu ~25 ms × Tempo nach vorn. Jetzt friert die UI an der Position ein, die sie gerade zeigt, und schickt sie mit: `Command::Pause(pos)`. Der Audio-Thread lässt die Noten los und setzt den Sequencer auf diese Position zurück; Play schlägt dort wieder an. Es entscheidet also das, was man sieht.

`rtrb` und `triple_buffer` funktionieren wie geplant: allokations- und lockfrei im Callback; nur die Leser-Seite des Triple-Buffers teilen sich UI und Display-Clock hinter einem Mutex.

Dazu kommt die Startphase: Die SoundFont lädt im Hintergrund. Bis dahin läuft die App mit der `WallClock`, danach wechselt eine `SwitchClock` an derselben Position auf die `AudioClock`.
