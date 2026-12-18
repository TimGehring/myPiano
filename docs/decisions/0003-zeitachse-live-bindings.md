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
