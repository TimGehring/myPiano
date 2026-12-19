# 0013 – Externes MIDI-Gerät als Klangquelle

**Datum:** 2026-12-19 · **Status:** angenommen (Schritt 11b)

## Kontext
Bisher klang myPiano nur über eine SoundFont (`rustysynth` im Audio-Thread), und der Audio-Thread ist die Master-Clock ([[0003-zeitachse-live-bindings]]): Die Position folgt aus gerenderten Samples, cpal meldet, wann sie zu hören sind. Ein externes Soundmodul (z. B. GM2-Modul) soll als zweite Art Klangquelle wählbar sein, neben mehreren SoundFonts ([[0014-soundfont-auswahl]]).

### Testgerät: MB PRO.DX (geprüft 2026-12-19)
- USB: „MB PRO.DX“, Hersteller „MB Music“, Vendor 0x2486, Product 0x4330, Full Speed, 300 mA. Laut Nutzer ein GM2-Soundmodul.
- USB-Schnittstellen: Audio Control + 2 × Audio Streaming (2 Ein-, 2 Ausgänge, 48 kHz), USB-MIDI (1 Ein-, 1 Ausgang), eine herstellereigene Schnittstelle „MB PRO.DX(RPC)“.
- midir sieht **einen Eingang** „MB PRO.DX“ (sendet nichts: 3 Minuten Mitschnitt bei Bedienung leer; auch kein Echo gesendeter Noten, siehe Prüfung) und **zwei Ausgänge**: „MB PRO.DX“ = eingebaute Klangerzeugung, „MB PRO.DX (1)“ = vermutlich die MIDI-Buchse (nicht geprüft).

## Entscheidung
- **Klangquelle = SoundFont oder MIDI-Ausgang.** Im Menü „Klangquelle“ stehen neben den SoundFonts alle MIDI-Ausgänge (Hot-Plug über den MIDI-Watcher, alle 500 ms). Gewählt per Portname, global (`globals.midi_out`) oder mit „Nur für diesen Song“ pro Song (`songs[].midi_out`). Die SoundFont-Wahl bleibt daneben gespeichert: Sie ist der Rückfall.
- **Takt: Der Audio-Stream läuft weiter und bleibt die Uhr.** Mit externer Klangquelle gibt er Stille aus. `Transport` (Sequencer, Loop, Warte-Modus) ist unverändert. Keine zweite Uhr.
- **Senden:** Der `Engine` bekommt statt rustysynth einen `OutSink` (implementiert dasselbe `Synth`-Trait). Er versieht jedes Ereignis mit dem Zeitpunkt seines Samples auf der Uhr des Streams (`playback`-Zeit des Puffers + Frames / Sample-Rate) und legt es in einen `rtrb`-Ring. Ein eigener **MIDI-Sende-Thread** (`midi-out`) schickt es genau zu diesem Zeitpunkt über midir (er schaut mindestens jede Millisekunde nach). Nie aus dem Audio-Callback.
- **Latenz-Ausgleich** pro Gerät in ms (`globals.midi_latency_ms`, Portname → ms, 0–500). Um diesen Wert läuft die **Anzeige** hinterher (`AudioClock`: „jetzt“ = Stream-Zeit − Ausgleich), sodass Roll und Klang des Geräts zusammenfallen. Die Verzögerung wirkt überall gleich (Anzeige, Pause an der sichtbaren Stelle, Vorhersage, Feedback).
- **Gerät korrekt bedienen:**
  - **Kanäle:** `midi_out::device_song` legt jede Stimme (Spur × Kanal) auf einen eigenen Kanal, Schlagzeug bleibt auf Kanal 10. Erst behält jede Stimme ihren Kanal, wenn sie die erste darauf ist, dann bekommen die übrigen freie. Gibt es keinen freien mehr (> 15 melodische Stimmen), teilt sie sich ihren Kanal aus der Datei. Regler eines Kanals werden an alle Zielkanäle der Stimmen dieses Kanals aufgefächert.
  - **Stumm = nicht senden, Lautstärke über CC7:** `Sequencer::with_channel_volume`. Die Velocity bleibt die des Songs, gesendet wird `CC7 des Songs × Gain` des Kanals; Gain 0 schickt keine Noten.
  - **Chase:** Nach Start und Sprung kommt ein `Reset`: pro benutztem Kanal Reset All Controllers (CC121), All Notes Off (CC123), Bank 0 (CC0/CC32, nicht auf Kanal 10), Program 0, CC7 100, Pan Mitte; dann spielt der Sequencer wie bisher alle Regler bis zur Stelle nach (also Bank und Program der Stelle). Beim **Loop-Umbruch** schickt der Sequencer ein neues Ereignis `Chase`: `OutSink` sendet Bank + Program jedes Kanals, wie sie zuletzt galten, danach folgt die Wiederherstellung der in [A, B) geänderten Regler.
  - **All Notes Off** auf allen benutzten Kanälen bei Pause und Haltepunkt (neues Ereignis `AllNotesOff`), bei Sprung (Teil von `Reset`), bei Quellenwechsel (die alte Uhr hält an, ihr Sende-Thread endet nach dem Ausklingen) und beim Beenden (`on_quit` lässt die Uhr sofort fallen; der Sende-Thread schickt beim Ende All Notes Off, `drop` wartet darauf).
  - **Gerät weg** (Ausgang nicht mehr in der Liste des Watchers) oder beim Start nicht zu öffnen: anhalten, Ausgang abwählen, zurück auf die zuletzt gewählte SoundFont, Hinweis über der Roll (bis Play oder zu einer neuen Wahl).
- **„Meine Töne über die App spielen“** geht an die gewählte Klangquelle. Am Gerät auf einem eigenen Kanal (dem höchsten freien, nie 10, Klavier), **sofort** statt zum Zeitpunkt des Samples, damit nichts zusätzlich wartet.
- **Keyboard-Auswahl (Teil von 11b):** Ein Eingang wird erst Keyboard, wenn er Noten geschickt hat oder von Hand gewählt wird; die Wahl wird gespeichert (`globals.keyboard`). Der Watcher hört dazu an allen anderen Eingängen mit (nur ein Flag pro Eingang, die Töne gehen nirgends hin). Der Eingang mit dem Namen des spielenden Ausgangs wird nie automatisch gewählt (Schutz vor Rückkopplung, falls ein Gerät Noten zurückschickt). Das MB PRO.DX ist damit nicht mehr als Keyboard angehakt.
- **SoundFont-Anzeigename** aus den SF2-Metadaten (`INAM`), Dateiname als Rückfall.

## Abweichungen vom Entwurf und warum
- **Latenz-Regler als Untermenü statt Schieberegler.** Das Menü am Gerät ist ein natives Popup-Menü; Rune kennt dort nur Einträge, Trenner und Untermenüs. Darum „Latenz-Ausgleich: N ms ▸“ mit „1 ms weniger“, „1 ms mehr“ und Stufen 0–200 ms. Zum Einstellen nach Gehör (Sync-Test) genügt das; ein Regler im Fenster wäre mehr UI für eine seltene Einstellung.
- **Zeitstempel statt „sofort senden“.** Der Entwurf wollte zuerst „sofort“ senden. Dann kämen alle Ereignisse eines Puffers gleichzeitig hinaus (Zittern bis 11,6 ms). Mit Zeitstempel und Sende-Thread bleibt nur die Weckgenauigkeit (~1 ms), ohne CoreMIDI-Zeitstempel.
- **Lautstärke über CC7, nicht CC7/11.** CC11 (Expression) bleibt dem Song.
- **Reset schickt auch CC121 (Reset All Controllers) und Pan.** Sonst blieben nach einem Sprung ein gehaltenes Pedal oder ein Pitch Bend am Gerät hängen; rustysynth setzt sie bei `reset` ebenfalls zurück.
- **Bei einem fehlenden Gerät wird der Ausgang abgewählt** (nicht nur für die Sitzung übersprungen): einfach vorhersehbar, das Menü zeigt immer, was spielt. Kommt das Gerät wieder, wählt man es neu.
- **Sicherheitsfilter für Prüfläufe** (`MYPIANO_MIDI_SAFE=1`): lässt nur Note On/Off (Velocity ≤ 70), Program Change und CC 0/7/11/32/123 durch. Nicht für den Alltag gedacht.

## Alternativen
- **Eigene MIDI-Uhr statt stillem Audio-Stream:** z. B. Wanduhr + Sende-Thread mit Vorlauf. Ginge ohne Audiogerät, bräuchte aber eine zweite Implementierung von Transport-Takt, Loop und Warte-Modus. Verworfen.
- **Senden direkt im Audio-Callback:** CoreMIDI-Aufrufe sind nicht garantiert echtzeitsicher. Verworfen.
- **Statt Anzeige verzögern früher senden** (Ereignis um den Ausgleich vor seinem Sample): Die Anzeige bliebe unverzögert, aber nur bis zur Ausgabelatenz des Audiogeräts (~14 ms) möglich, danach wäre es zu spät. Verworfen.
- **CoreMIDI-Zeitstempel** (`MIDIPacket` mit Host-Zeit): genauer, braucht aber direkten CoreMIDI-Zugriff statt midir. Erst, falls ~1 ms Zittern hörbar wird.
- **Gemischte Quellen** (Begleitung intern, Melodie extern): müsste die schnellere Quelle um den Unterschied verzögern. Später.

## Folgen
- `Synth` bekommt `begin_buffer` (Zeitpunkt des Puffers), `MidiEvent` die Ereignisse `Chase` und `AllNotesOff` (der interne Synth ignoriert beide), `Clock` den Latenz-Ausgleich (`set_display_delay`).
- Der Latenz-Ausgleich ist gemessen nicht bekannt; er wird nach Gehör im Sync-Test eingestellt (`--sync-test`, Klangquelle im Menü, dort ↑/↓ ±1 ms, Shift ±10 ms).
- Ein neu angeschlossenes Keyboard muss einmal eine Taste spielen, bevor es als Keyboard gilt (dieser erste Ton zählt noch nicht).

## Prüfung
- Tests mit Fake-Ausgang (`midi_out::FakePort`, Fake-Uhr): Zeitstempel = Zeit des Samples, Sende-Thread wartet darauf, eigene Töne sofort, All Notes Off bei Pause und Ende, Kanal-Neuzuordnung, Chase, CC7-Modus, Rückfall, Wahl pro Song, Keyboard-Erkennung.
- Echtes Gerät (2026-12-19, `real_midi_output_plays_clicks`, Sicherheitsfilter): Ausgang „MB PRO.DX“ geöffnet, vier Klicks gesendet, All Notes Off beim Ende. Am Eingang „MB PRO.DX“ kam dabei **kein Echo** (0 Note On). Hörbar: von Hand bestätigen.
- Hörtest am Gerät (2026-12-19, von Hand): Sync-Test ok; zwischen **10 und 20 ms Latenz-Ausgleich kein hörbarer Unterschied** → **15 ms als Standardwert für MB PRO.DX** vorgeschlagen (Mitte des Bereichs; nicht im Code voreingestellt, im Menü bzw. Sync-Test setzen). Bohemian Rhapsody über das Modul läuft sehr gut, Klang hörbar besser als GeneralUser. Pause, Sprung, Loop und Stumm ok.
- Keyboard-Erkennung mit E-Piano (2026-12-19, von Hand): erledigt, alles ok. Kein Haken bis zur ersten Taste, nach Neustart direkt verbunden, eigene Töne über MB PRO.DX ohne Rückkopplung.
