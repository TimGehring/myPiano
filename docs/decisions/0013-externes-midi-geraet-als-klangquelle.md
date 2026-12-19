# 0013 – Externes MIDI-Gerät als Klangquelle (Entwurf)

**Datum:** 2026-12-19 · **Status:** vorgeschlagen (Grundlage für Roadmap-Schritt 11b, noch nicht umgesetzt)

## Kontext
Bisher klingt myPiano nur über eine SoundFont (`rustysynth` im Audio-Thread), und der Audio-Thread ist die Master-Clock ([[0003-zeitachse-live-bindings]]): Die Position folgt aus gerenderten Samples, cpal meldet, wann sie zu hören sind. Ein externes Soundmodul (z. B. GM2-Modul) soll als zweite Art Klangquelle wählbar werden, neben mehreren SoundFonts ([[0014-soundfont-auswahl]]).

### Testgerät: MB PRO.DX (geprüft 2026-12-19)
- USB: „MB PRO.DX“, Hersteller „MB Music“, Vendor 0x2486, Product 0x4330, Full Speed, 300 mA. Laut Nutzer ein GM2-Soundmodul.
- USB-Schnittstellen: Audio Control + 2 × Audio Streaming (2 Ein-, 2 Ausgänge, 48 kHz), USB-MIDI (1 Ein-, 1 Ausgang), eine herstellereigene Schnittstelle „MB PRO.DX(RPC)“ (vermutlich für eine Hersteller-App).
- midir sieht **einen Eingang** „MB PRO.DX“ (sendet nichts: 3 Minuten Mitschnitt bei Bedienung leer) und **zwei Ausgänge**:
  - **„MB PRO.DX“ = eingebaute Klangerzeugung.** Geprüft: Program Change 0 auf Kanal 1, C4–E4–G4 je 0,5 s mit Velocity 60, All Notes Off → Klavierklang im Kopfhörer.
  - **„MB PRO.DX (1)“ = vermutlich die MIDI-Buchse** (DIN-Ausgang), nicht geprüft.
- Für Schritt 10 (MIDI-Keyboard) taugt es nicht: Es sendet keine Noten. myPiano würde es trotzdem als „MIDI-Keyboard“ verbinden (jeder Eingang zählt), der Warte-Modus würde dann ewig warten.

## Vorschlag
- **Takt: Der Audio-Stream läuft weiter und bleibt die Uhr.** Mit externer Klangquelle gibt er Stille aus. `Transport` (Sequencer, Loop, Warte-Modus) bleibt unverändert, denn er hängt nicht davon ab, wer klingt. Keine zweite Uhr.
- **Senden:** Statt an den Synth gehen die Ereignisse mit Sample-Zeitpunkt über einen eigenen Ring an einen **MIDI-Sende-Thread**. Aus dem Audio-Callback zu senden ist nicht echtzeitsicher.
  - Erste Stufe: midir sendet „sofort“. Das Zittern liegt bei etwa der Weckgenauigkeit des Threads (~1 ms), zum Üben genug.
  - Später, falls nötig: CoreMIDI-Zeitstempel (`MIDIPacket` mit Host-Zeit) und etwas Vorlauf. Das braucht direkten CoreMIDI-Zugriff statt midir.
- **Latenz:** USB-MIDI (1-ms-Rahmen) + Klangerzeugung des Geräts + seine Audio-Ausgabe ≈ grob 3–15 ms (Annahme, nicht gemessen). Weder CoreMIDI noch das Gerät melden sie.
  - Einstellung **„Latenz-Ausgleich“ in ms pro Gerät** (Bibliothek). Um diesen Wert läuft die Anzeige hinterher, damit Roll und Klang zusammenpassen.
  - Messen ließe sie sich mit einem Kabel vom Ausgang des Moduls in seinen eigenen Eingang: Klick senden, Zeit bis zur Aufnahme. Das wäre ein eigener, ausdrücklich freizugebender Test.
- **Eine Klangquelle pro Song** im ersten Wurf. Gemischt (Begleitung intern, Melodie extern) müsste die schnellere Quelle um den Unterschied verzögert werden: später.
- **Was extern anders ist:**
  - Lautstärke und Stummschalten: Stimmen-Gain geht nicht. Stumm = nicht senden, leiser über Controller 7/11 pro Kanal.
  - Kanäle: Stimmen sind Spur × Kanal. Teilen sich zwei Spuren einen Kanal, braucht es eine Neuzuordnung auf ≤ 16 Kanäle, mit Kanal 10 für Schlagzeug.
  - Programme: Nach Start, Sprung und Loop-Umbruch Program Change + Bank Select (Controller 0/32) der Stelle neu senden („chase“). Bei Pause, Sprung, Haltepunkt und Beenden All Notes Off.
  - Gerät weg: pausieren, Hinweis, zurück auf die SoundFont (wie beim MIDI-Keyboard).
  - „Meine Töne über die App spielen“: an das Gerät durchreichen.
- **Auswahl:** im Menü „Klangquelle“ neben den SoundFonts die MIDI-Ausgänge. Gewählt per Portname, global, optional pro Song wie die SoundFont.

## Alternativen
- **Eigene MIDI-Uhr statt stillem Audio-Stream:** z. B. Wanduhr + Sende-Thread mit Vorlauf. Ginge auch ohne Audiogerät, bräuchte aber eine zweite Implementierung von Transport-Takt, Loop und Warte-Modus. Verworfen.
- **Senden direkt im Audio-Callback:** einfacher, aber CoreMIDI-Aufrufe sind nicht garantiert echtzeitsicher. Verworfen.

## Folgen
- Kleinere Teile zuerst: SoundFont-Auswahl (11a, [[0014-soundfont-auswahl]]), dann 11b.
- Vor 11b wäre nur die Latenzmessung als eigener Test sinnvoll.
