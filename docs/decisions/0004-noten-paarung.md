# 0004 – Paarung von NoteOn/NoteOff beim MIDI-Import

**Datum:** 2026-12-18 · **Status:** angenommen

## Kontext
MIDI-Dateien enthalten nur Ein- und Ausschalt-Ereignisse. Für die Roll brauchen wir Noten mit Start und Dauer. Reale Dateien sind unsauber: NoteOn mit Velocity 0 statt NoteOff, dieselbe Taste erneut angeschlagen, bevor sie losgelassen wurde, NoteOffs ohne NoteOn, Noten ohne Ende.

## Entscheidung
- NoteOn mit Velocity 0 ist ein NoteOff (MIDI-Standard).
- Gepaart wird pro Spur und (Kanal, Taste) nach **FIFO**: das älteste offene NoteOn endet mit dem nächsten NoteOff.
- Danach gilt pro Spur und Taste: **Überlappungen werden gekürzt.** Die frühere Note endet dort, wo die spätere beginnt. Eine Klaviertaste kann nur einmal gedrückt sein, und die Roll zeigt keine übereinanderliegenden Balken.
- NoteOffs ohne offenes NoteOn werden ignoriert. Offene Noten enden am Spurende. Noten ohne Länge fallen weg.
- Die Tempo-Map sammelt Tempo-Events aus **allen** Spuren. Fehlt ein Tempo, gilt 120 BPM. SMPTE-Timing wird unterstützt.

## Alternativen
- LIFO-Paarung: verlängert die erste Note über die zweite hinweg, ergibt verschachtelte Balken.
- Retrigger (neues NoteOn beendet die alte Note, überzählige NoteOffs verwerfen): kürzt die zweite Note, wenn das erste NoteOff früh kommt.

## Folgen
Überlappungen über Spuren hinweg bleiben bestehen (z. B. Melodie und Begleitung auf derselben Taste). Darum kümmert sich die Darstellung, sobald mehrere Spuren gleichzeitig sichtbar sind (Schritt 4).

## Nachtrag 2026-12-18 (Schritt 4, [[0006-stimmen-spurwahl]])
Überlappungen werden nur noch **pro Kanal und Taste** gekürzt, nicht mehr kanalübergreifend in der Spur. Seit Spuren nach Kanal in Stimmen zerfallen, kürzte sonst eine Stimme die andere, sobald beide dieselbe Taste spielen. Typisch für Format 0: Bassdrum (Kanal 10, Taste 36) und Bass auf C2 (ebenfalls 36). Das betraf auch den Ton, weil der Sequencer die gepaarten Noten spielt. Spielen zwei sichtbare Stimmen dieselbe Taste, liegen ihre Balken jetzt übereinander, jede in ihrer Farbe.
