# 0012 – MIDI-Keyboard, Warte-Modus im Audio-Thread

**Datum:** 2026-12-19 · **Status:** angenommen

## Kontext
Schritt 10: Ein MIDI-Keyboard (E-Piano per USB) wird angeschlossen. Die App zeigt die gespielten Tasten live, gibt pro Anschlag Feedback (richtig/falsch) und hat einen **Warte-Modus**: Vor dem nächsten Notenbeginn der sichtbaren Stimmen hält alles an, bis die Töne gedrückt sind. Dabei gilt:
- Der Ton ist die Master-Clock ([[0003-zeitachse-live-bindings]]). Der Sequencer ist dem Gehörten um Latenz + Puffer voraus (~25 ms). Würde die UI den Halt erkennen und `Pause` schicken, hätte der Sequencer die Noten am Haltepunkt (Melodie und Begleitung) schon angeschlagen. Sie wären kurz zu hören und dann abgerissen.
- Der MIDI-Callback (CoreMIDI-Thread) darf nicht blockieren, der Audio-Callback ohnehin nicht.
- An- und Abstecken im Betrieb muss gehen, ohne Neustart.
- Viele E-Pianos haben einen eigenen Klang. Spielt die App die Töne zusätzlich, klingt es doppelt (mit Latenz).

## Entscheidung
- **`midir` 0.11** für den Eingang (CoreMIDI auf macOS). Ein **Watcher-Thread** fragt alle 500 ms die Eingänge ab (Name + eindeutige ID). Automatisch verbunden wird das erste Gerät. Bei mehreren Geräten wählt man in einem Popup-Menü an der Gerätanzeige, die Wahl gilt bis zum Beenden. Verschwindet das verbundene Gerät, wird die Verbindung geschlossen, und ein anderes (das erste vorhandene) übernimmt. Kommt das gewählte zurück, wird wieder umgeschaltet. Die Logik dahinter (`input::Devices::step`) ist rein und mit Fake-Portlisten getestet.
- **CoreMIDI-Client im Main-Thread anlegen:** CoreMIDI meldet neue Geräte über die Run-Loop des Threads, der den ersten Client angelegt hat. Deshalb legt `setup` (Main-Thread, AppKit-Run-Loop) den Scan-Client an und gibt ihn an den Watcher. Ob das reicht, wird im echten Bundle mit An-/Abstecken geprüft (Checkliste).
- **MIDI-Callback → Ringpuffer → Display-Clock-Thread → Command an den Audio-Thread.** Der Callback zerlegt die Bytes (`input::parse`: Note On mit Velocity 0 ist Note Off, alle Kanäle). Er legt jeden Ton in einen eigenen `rtrb`-Ring (einer pro Verbindung) und weckt die Display-Clock (`Thread::unpark`). Beides blockiert nicht. Die Display-Clock (im Headless-Test: `poll`) holt die Töne ab. Sie setzt die Live-Werte (gedrückte Tasten, Feedback) und schickt `Command::NoteInput { key, velocity, sound }` über den bestehenden Command-Ring der `AudioClock`. Der Umweg über die Display-Clock kostet unter 1 ms; der Audio-Thread holt Befehle ohnehin nur einmal pro Puffer ab (≤ 11,6 ms). Den Ring der `AudioClock` direkt aus dem Callback zu füllen ginge nicht: `rtrb` hat genau einen Schreiber, und der sitzt hinter dem Mutex der `AudioClock`. Ein eigener Ring pro Verbindung, weil `MidiInput::connect` das mitgegebene Datenobjekt bei einem Fehler verwirft.
- **Warte-Modus im `Transport`, sample-genau** (wie der Loop, [[0008-loop-und-fortschrittsleiste]]):
  - **Haltepunkte** (`practice::WaitPlan`): Notenbeginne der sichtbaren Stimmen. Beginne innerhalb von 50 ms (Song-Zeit) gelten als ein Akkord, der Haltepunkt liegt am ersten. Pro Haltepunkt die Menge der Tasten (`KeySet`, 128-Bit-Maske). Den Plan baut der UI-Thread (beim Einschalten, bei geänderter Sichtbarkeit, bei neuem Song) und gibt ihn der Uhr (`Clock::set_wait`).
  - **Freigabe** (`practice::Waiter`, rein): Jede Taste des nächsten Haltepunkts muss einmal angeschlagen sein. Die Reihenfolge ist egal, falsche Töne zählen nicht und schaden nicht. Ein Anschlag zählt ab 0,25 s (Echtzeit, also 0,25 s × Tempo in Song-Zeit) vor dem Haltepunkt. Wer pünktlich spielt, hält nie an. Was nach einem Haltepunkt schon für den übernächsten angeschlagen wurde (innerhalb des Fensters), wird mitgenommen.
  - **Halten:** Der `Transport` kürzt den Render-Block bis zum Haltepunkt und rückt nicht weiter, solange er nicht frei ist. Klingende Noten bekommen ein NoteOff (Ausklang bleibt, nichts läuft weiter). Beim Weiterlaufen werden gehaltene Noten neu angeschlagen (wie bei Play), die Noten am Haltepunkt kommen regulär. Die Begleitung wartet also mit.
  - **Anzeige:** Der Anker bekommt `until` (lineare Position des nächsten Haltepunkts, sonst ∞). Die Extrapolation endet dort: `fold(min(max(linear, floor), until))`. Die Roll bleibt genau am Haltepunkt stehen und läuft weiter, sobald der Audio-Thread freigibt. Die Noten am Haltepunkt leuchten dabei schon (Glow bei `start ≤ pos`), das zeigt, was zu spielen ist.
  - **Loop:** Ein Umbruch setzt den `Waiter` auf A zurück, die Haltepunkte im Loop gelten in jedem Durchlauf neu. `until` rechnet über den Umbruch hinaus.
  - **Plan zum Audio-Thread** als `Arc<WaitPlan>` über einen eigenen `rtrb`-Ring, der alte kommt über einen zweiten Ring zurück und wird im UI-/Display-Thread freigegeben, nie im Callback.
  - **Ohne Ton** (Wanduhr) und headless (virtuelle Uhr) gilt dieselbe Logik: Die Anker-Uhr hält ihren `Waiter` und hebt bei jeder Abfrage die Position an den nächsten Haltepunkt nach. Der Warte-Modus geht also auch ohne SoundFont, wenn das E-Piano selbst klingt.
- **Eigene Töne über die App** („Meine Töne über die App spielen“, global in `library.json`, Standard **aus**): Ein **zweiter Synthesizer** im Audio-Thread (dieselbe SoundFont, Klavier) spielt die Tasten. Ein eigener, weil `Reset` bei jedem Seek alle Stimmen des Song-Synths abschneidet und Kanäle des Songs belegt sein können. NoteOff geht immer an ihn (auch wenn der Schalter inzwischen aus ist), damit nichts hängen bleibt.
- **Feedback** (rein, `practice::judge`): Ein Anschlag ist richtig, wenn eine Note der sichtbaren Stimmen auf dieser Taste höchstens 0,25 s (Echtzeit) vor oder nach der Position beginnt. Bewertet wird nur während der Wiedergabe (auch beim Warten). Angehalten zeigt die App nur die gedrückte Taste.
- **Live-Anzeige ohne Rebuild:** Pro Taste drei weitere Live-Werte: Kontur (gedrückt, Deckkraft 0/1), Feedback-Farbe und Feedback-Deckkraft per `Live::pulse` (kurz an, dann ausblenden, ohne Timer-Thread).
- **Kontur statt Füllung:** Ein weißer Rahmen ist auf weißen Tasten unsichtbar. Deshalb ein Ring aus Weiß (außen) und Dunkel (innen). Er ist auf weißen und schwarzen Tasten und über dem Glow sichtbar. Der Song-Glow (Füllung in Stimmenfarbe) bleibt unberührt.
- **Gerät weg während des Warte-Modus:** Wiedergabe anhalten, Hinweis über der Roll. Der Warte-Modus bleibt eingestellt und gilt wieder, sobald ein Gerät da ist. Ohne Gerät ist der Schalter ausgegraut (mit Tooltip), Taste W tut dann nichts.

## Alternativen
- **Warten in der UI** (Display-Clock sieht den Haltepunkt, schickt `Pause`): einfach, aber die Noten am Haltepunkt wären ~25 ms zu hören und würden abgerissen. Die Roll liefe außerdem ein Stück über den Haltepunkt.
- **Midir-Callback schreibt direkt in den Command-Ring:** bräuchte den Mutex der `AudioClock` im Callback, und `try_lock` könnte einen NoteOff verlieren (hängender Ton).
- **Plan im Audio-Thread aus einer Sichtbarkeitsmaske bauen** (Command `SetVoiceVisible`): kein Arc über Threads, aber dann gäbe es dieselbe Logik zweimal (Audio und Wand-/virtuelle Uhr), mit Sequencer-Daten, die die UI-Uhren nicht haben.
- **Eigene Töne auf Kanal 16 des Song-Synths:** ein Synth weniger, aber Seek (`Reset`) schneidet gehaltene Tasten ab, und Songs mit 16 Kanälen kollidieren.
- **Hot-Plug über CoreMIDI-Benachrichtigungen** statt Abfrage: `midir` reicht sie nicht durch. 500 ms Abfrage kosten nichts Messbares.

## Folgen
- `Clock` bekommt `set_wait`, `wait_plan`, `note_input`. `ClockAnchor` bekommt `until`.
- Wer im Warte-Modus pünktlich spielt, merkt ihn nicht. Wer zu früh spielt (mehr als 0,25 s), muss am Haltepunkt nochmal anschlagen.
- Ein Ton geht vom Gerät zum Audio-Thread über zwei Ringpuffer und einen Thread-Wechsel. Die Anschlag-Latenz der App-Töne bestimmt der Audio-Puffer (≤ 11,6 ms + Ausgabelatenz), nicht dieser Weg.

## Prüfung mit echtem Keyboard (erledigt 2026-12-19)
**Erledigt 2026-12-19:** mit echtem MIDI-Keyboard getestet, Ring, Feedback und Warte-Modus funktionieren sehr gut.

Vorher nur mit Fake-Eingabe (`FakeKeyboard`) und Tests geprüft. Ein USB-Audio-Interface/Soundmodul ohne Tasten (MB PRO.DX) wird als Gerät verbunden, sendet aber keine Noten: Damit gehen nur 1, 2, 11 und 12.

Start mit eigenem Bibliotheksordner (nie die echte `library.json`):
`open --env MYPIANO_LIBRARY_DIR=$PWD/target/pruef-library target/bundle/myPiano.app`

1. Keyboard vor dem Start angesteckt: Name neben „Aa“, Sanduhr aktiv.
2. Ohne Keyboard starten: „Kein MIDI-Keyboard“, Sanduhr ausgegraut mit Tooltip, W wirkungslos. Im Betrieb anstecken: Name erscheint nach ≤ ½ s.
3. Tasten spielen (pausiert): Ring sofort, weg beim Loslassen. Akkord halten: alle mit Ring, auch schwarze Tasten.
4. Während der Wiedergabe: passender Ton kurz grün, falscher kurz rot; „C4“ usw. bleibt dabei lesbar.
5. W, Play: hält vor der nächsten Note, nach dem Spielen weiter. Akkord in beliebiger Reihenfolge: erst weiter, wenn alle gedrückt. Begleitung und Roll stehen still, kein Ton hängt.
6. Pünktlich mitspielen: läuft ohne Stocken durch.
7. Warte-Modus mit Loop (A/B/L): wartet in jedem Durchlauf neu; bei 50 % Tempo ebenso.
8. Sichtbare Stimmen wechseln (z. B. „Alles“): wartet auf die Noten aller sichtbaren Stimmen.
9. Menü am Gerätenamen: „Meine Töne über die App spielen“ an → eigenes Spiel auch aus der App; aus → nur E-Piano. Nach Neustart wie zuletzt gesetzt.
10. Zwei Geräte: beide im Menü, das andere wählbar.
11. Im Warte-Modus bei laufender Wiedergabe abziehen: Pause, Hinweis, keine Taste hängt. Wieder anstecken: Hinweis weg.
12. Ohne Warte-Modus abziehen: Wiedergabe läuft weiter.
