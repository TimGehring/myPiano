# 0025 – Wächter für einen stehenden Ton-Stream, auf allen Plattformen

**Datum:** 2026-12-20 · **Status:** angenommen (Schritt 20 Teil 2)

## Kontext
Die `AudioClock` rechnet die Position aus dem letzten Anker des Audio-Threads weiter (`pos + (now − at) × speed`, [[0003-zeitachse-live-bindings]]). Kommen keine Puffer mehr – auf dem iPad bei Anruf, Siri oder wenn eine andere App die Audio-Session übernimmt, auf allen Plattformen, wenn das Ausgabegerät wegfällt oder der Stream hängt –, lief die Roll bisher stumm weiter und sprang beim Wiederaufnehmen zurück. In [[architecture]] stand „Stream fällt ganz aus“ als offener Punkt; [[ipad-port]] Nr. 12 hat den Wächter für den Kern vorgesehen.

## Entscheidung
- **Regel im Kern, für alle Plattformen (macOS, Windows, iOS):** Spielt die Uhr, hat der Stream schon Puffer geliefert (`callbacks > 0`), ist kein Befehl unterwegs (bestätigter Anker) und liegt `now` mehr als `STALL_S` = **0,25 s** hinter `at` des letzten Puffers, dann gilt der Stream als stehend: `Published::position` läuft nicht über `at + STALL_S` hinaus (die Roll friert ein, statt stumm weiterzulaufen), `Clock::stalled()` meldet es. Kommt wieder ein Puffer, geht es an dieser Stelle weiter.
- **0,25 s** ist deutlich mehr als ein Puffer (gemessen 10–12 ms am Mac; auch 4096 Frames ≈ 85–93 ms bleiben darunter) und kürzer, als man eine stumm weiterlaufende Roll übersieht. `at` liegt um die Ausgabelatenz in der Zukunft, hohe Latenz (Bluetooth) verschiebt den Wächter also nur nach hinten.
- **Reaktion der App nur auf Touch:** Auf dem iPad hält die App dann an und zeigt „Ton unterbrochen – Play spielt weiter“ (spielt nach dem Ende der Unterbrechung nicht von selbst weiter). Am Mac und unter Windows reagiert die App nicht; sichtbar ist dort nur, dass die Position im Fehlerfall stehen bleibt.
- **Greift nicht** vor dem ersten Puffer eines neuen Streams (Start, neuer Song, neue SoundFont, MIDI-Ausgang), solange ein Befehl unterwegs ist (Play nach langer Pause, Wechsel über `SwitchClock`), in der Pause und für Uhren ohne Stream (`WallClock`, `VirtualClock`: `stalled` ist `false`).

## Belegt durch
`engine::tests`: `a_stalled_stream_freezes_the_position_and_reports_it`, `the_stall_rule_stays_quiet_while_buffers_arrive` (480 und 4096 Frames, 0/20/250 ms Latenz, Blicke zwischen den Puffern), `a_new_stream_is_not_stalled_before_its_first_buffer` (auch Play nach langer Pause), `switching_the_sound_source_does_not_trip_the_stall_rule` (neue Quelle sofort und erst nach 0,75 s); App: `touch::a_stalled_stream_pauses_with_a_notice` (iPad hält an, Mac nicht).

## Alternativen
- **Nur auf iOS:** verworfen; der Ausfall des Geräts ist am Mac und unter Windows derselbe Fehler, und dieselbe Uhr soll sich überall gleich verhalten.
- **iOS-Benachrichtigung `AVAudioSessionInterruptionNotification`:** genauer, aber nur per Objective-C-Beobachter (Block/Selektor, eigenes `unsafe` oder eine Rune-API, die es nicht gibt); deckt zudem den Geräteausfall nicht ab. Der Wächter sieht beides an seiner Wirkung.
- **Kleinere Schwelle (z. B. 3 Puffer):** hängt von der Puffergröße ab, die Geräte frei wählen; eine feste Zeit ist einfacher und robust.

## Folgen
- Hängt der Ton am Mac (Gerät weg), steht die Roll; Play/Pause und Seek gehen weiter, der nächste Puffer setzt fort.
- Wer `Published::position` liest, bekommt höchstens `STALL_S` Extrapolation nach dem letzten Puffer.
