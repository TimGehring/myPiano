# 0008 – Loop im Sequencer, lineare Position im Anker, Fortschrittsleiste über Live-Bindings

**Datum:** 2026-12-18 · **Status:** angenommen

## Kontext
Schritt 6 soll eine Passage endlos wiederholen (Loop A–B) und den ganzen Song als Leiste zeigen, auf der man springt und den Loop aufzieht. Drei Anforderungen stehen gegeneinander:
- Der Ton ist die Master-Clock ([[0003-zeitachse-live-bindings]]). Der Umbruch an B muss also im Audio-Thread passieren, sample-genau und ohne Lücke.
- Die Display-Clock extrapoliert zwischen Audio-Puffern, auch **rückwärts** (`now < at`, die Latenz ist länger als ein Puffer). Direkt nach einem Umbruch liegt der Anker bei A, gehört wird aber noch das Ende vor B. Eine naive Extrapolation zeigte dann kurz eine Stelle vor A, eine Klemme eine stehende Roll.
- Während der Wiedergabe wird die View nicht neu gebaut, auch nicht für die Positionsmarke auf der Leiste.

## Entscheidung
- **Loop im Sequencer**, nicht in der UI. `Sequencer::set_loop(Some(LoopSpan { start, end }))`. Erreicht die Position B, gilt in dieser Reihenfolge: klingende Noten mit NoteOff loslassen (kein `Reset`, damit Ausklang und Hall bleiben), Regler auf den Stand bei A zurück, Noten mit `start < A < end` bei A neu anschlagen, Noten genau auf A kommen regulär über den Cursor. Der `Transport` teilt den Render-Block so, dass ein Block nie über B hinausgeht. Dadurch kommt der Umbruch auf das Sample genau (statt auf 64 Samples).
- **Regler bei A wiederherstellen ohne Reset:** Beim Setzen des Loops (im Audio-Thread, mit vorab angelegten Puffern, ohne Allokation) merkt sich der Sequencer für jeden Regler, der **innerhalb** von [A, B) geändert wird, seinen Wert vor A, sonst seinen Grundwert (Programm 0, Pitch Bend Mitte, Volume 100, Pan 64, Expression 127, sonst 0). RPN/NRPN und Data Entry werden nicht angefasst (Folgen, deren Reihenfolge zählt). Wichtigster Fall: das Haltepedal (CC 64), das an B noch gedrückt sein kann.
- **Lineare Position im Anker.** Der Audio-Thread veröffentlicht nicht die gefaltete Sequencer-Position, sondern die **ungefaltete** (`linear`: seit dem letzten Play/Seek einfach weitergezählt), dazu den aktiven Loop. Die Anzeige rechnet `fold(linear + (now − at) × speed)` mit `fold(x) = x` für `x < B`, sonst `A + (x − B) mod (B − A)`. So ist die Extrapolation in beide Richtungen stetig: Vor dem Umbruch läuft sie über B hinaus und faltet auf A, kurz danach rückwärts unter B und bleibt vor B. Die Roll kann an B weder zucken noch über das Loop-Ende hinauslaufen.
- **„Aktiv“ entscheidet der Beginn eines Abschnitts:** Ein Loop greift, wenn die Position beim letzten Play, Seek, Pause oder Loop-Wechsel vor B lag. Wer hinter B springt, spielt normal weiter. Sequencer, Audio-Anker und Wand-/virtuelle Uhr wenden dieselbe Regel an, sonst liefen Ton und Bild auseinander.
- **Beim Loop-Setzen zählt die sichtbare Position** (`SetLoop { span, shown }`, wie `Pause(pos)` in [[0003-zeitachse-live-bindings]]). Der Sequencer ist dem Gehörten um Latenz + Puffer voraus. Drückt man B, liegt der Takt oft zwischen Gehörtem und Sequencer; mit dessen Position griffe der Loop nicht, die UI erwartete ihn aber. Ein Test hat das gezeigt. Jetzt greift er, und der Sequencer bricht sofort um. Die schon gerenderten ~25 ms hinter B sind einmal zu hören.
- **Loop-Grenzen auf Takten.** Aus `Song::beats` (Schlag 1 jedes Takts, plus das Rasterende). Shift+Ziehen rundet nach außen (Beginn abrunden, Ende aufrunden), die Tasten A/B runden auf den nächsten Takt. Liegt die Position beim Einschalten hinter B, springt sie nach A.
- **Fortschrittsleiste:** Taktstriche und Loop-Bereich werden in `view()` gebaut (ändern sich nur mit Song oder Loop). Die Positionsmarke ist ein `live_offset`, gesetzt von der Display-Clock. Die Breite der Leiste kennt nur die View: Sie legt sie in `LiveTargets` ab (Atomic), die Display-Clock rechnet daraus Punkte.
- **Ziehen:** Während des Ziehens folgt die Anzeige der Maus (eine Vorschau-Position, die die Display-Clock statt der Uhr zeigt), der Audio-Thread bekommt erst beim Loslassen ein `Seek`. Sonst gäbe jede Mausbewegung einen `Reset` mit neu angeschlagenen Noten.

## Alternativen
- **Loop in der UI** (Display-Clock sieht B, schickt `Seek(A)`): einfach, aber der Ton käme um einen Puffer plus Latenz zu spät zurück, mit `Reset` (hörbarer Abriss) und einem Sprung im Bild.
- **Gefaltete Position im Anker** mit Sonderfall „Anker kurz nach einem Umbruch“: braucht Zusatzwissen (gab es einen Umbruch im Latenzfenster?), das die lineare Position umsonst mitbringt.
- **Seek bei jeder Mausbewegung:** Ton folgt der Maus, aber jede Bewegung schlägt alle gehaltenen Noten neu an. Kann später als Option kommen.
- **Positionsmarke per View-Rebuild:** widerspricht Leitidee 1 und kostet bei großen Songs 3–6 ms pro Frame.

## Folgen
- `ClockAnchor` trägt den aktiven Loop, `Clock` bekommt `set_loop`, `loop_span` und `is_looping`. Das Songende hält nicht an, solange ein Loop greift.
- Lange Loop-Sitzungen lassen `linear` wachsen. Mit `f64` bleibt das über Stunden genauer als ein Sample.
- Der Loop-Umbruch und die Extrapolation sind reine Funktionen und ohne Soundkarte getestet.
