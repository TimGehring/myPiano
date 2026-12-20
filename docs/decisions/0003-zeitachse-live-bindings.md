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

## Nachtrag (2026-12-20, Schritt 17 Teil 2): nur der Ausschnitt um die Position, Neubau an Abschnittsgrenzen
*Der Neubau an Abschnittsgrenzen (`State::roll_window`, `roll_window_moved` in `poll`) ist durch Teil 3 ersetzt, siehe den nächsten Nachtrag. Der Ausschnitt selbst (`RollWindow`) gilt weiter.*
Die Messung im Fenster ([[performance]]) zeigte, dass „Ebene mit allen Noten, einmal gebaut“ bei großen Songs nicht trägt. Rune läuft beim Paint in **jedem Frame über alle Knoten des Baums**, auch über die unsichtbaren (~0,8 µs pro Knoten und Frame, Bohemian Rhapsody mit 5925 Noten: ~3,6 ms `update` pro Bild). Gezeichnet werden zwar nur die sichtbaren Instanzen, aber das Durchlaufen bleibt. Die Roll in Abschnitte zu gruppieren hilft nicht (gemessen); nur weniger Knoten im Baum helfen. Runes neue Spatial-Nodes (`RUNE_SPATIAL_NODES=1`) gelten nur für Scroll-Bereiche ([[rune-notes]]).

Daher gilt jetzt:
- **Gemountet ist nur der Ausschnitt um die Position** (`app::roll_window::RollWindow`): Abschnitte so lang, wie die Roll gleichzeitig zeigt (Roll-Höhe ÷ px pro s); gemountet sind der aktuelle und der nächste Abschnitt, mit Rand darunter (¼) und darüber (½). Eine Note gehört dazu, wenn ihr Zeitraum den Bereich berührt (lange, noch klingende Noten bleiben). Bei aktivem Loop zusätzlich der Bereich ab dem Loop-Anfang (Rand darunter eine ganze Länge), damit der Sprung zurück nie ein Bild ohne Noten zeigt; ein Vorzähler bis eine Abschnittslänge vor dem Loop-Anfang (oder vor 0) zählt zum Abschnitt des Anfangs, sonst baute jeder Durchlauf zweimal neu.
- ~~**Neubau nur beim Abschnittswechsel:**~~ (ersetzt durch Teil 3) `view` merkt sich den gebauten Ausschnitt (`State::roll_window`, ein `Cell` wie `view_builds`), `poll` vergleicht ihn zu Beginn jedes Frames mit dem zur gezeigten Position (Vorschau beim Ziehen, sonst die Uhr) und gibt nur bei einem Unterschied `true` zurück. Seek, Loop-Sprung, Ziehen und Tempo brauchen keinen eigenen Weg: Das Tempo ändert die Song-Position nur langsamer, die Abschnitte liegen in Song-Sekunden.
- Jede Note hat einen Key (`note-{index}`), damit Rune die Knoten über Neubauten hinweg wiedererkennt.
- ~~**Leitidee 1 wird damit präzisiert:**~~ (ersetzt durch Teil 3, die Leitidee gilt wieder unverändert) Während der Wiedergabe läuft `view` nicht pro Frame, sondern einmal pro Abschnitt (alle paar Sekunden). Der Test dafür (`frames_rebuilding_only_at_sections`) prüft in jedem Frame: Neubau genau dann, wenn der Ausschnitt wechselte, sonst nie.
- **Bildrate:** Die abspielende Roll läuft mit 60 Hz (`App::ambient_fps(60.0)`) statt mit der vollen Rate des Displays; Eingaben (Ziehen) heben die Grenze auf. Der Display-Clock-Thread rechnet weiter mit ~120 Hz (kostet ~0,1 %).

*Alternative verworfen:* Abschnitte als eigene Knoten gruppieren und alle mounten (kein Effekt, siehe oben); `memo` pro Abschnitt (spart View-Arbeit, die ohnehin nicht läuft, nicht die Paint-Arbeit).

*Später möglich:* Rune hat für genau diesen Fall `El::virtual_items` ([#997](https://github.com/anomalyco/rune/issues/997)): Der Ausschnitt wechselt dann ohne `view`-Lauf, nur eintretende Noten werden gebaut (umgesetzt in Teil 3).

## Nachtrag (2026-12-20, Schritt 17 Teil 3): Ausschnitt über `El::virtual_items`, nie `view` beim Abspielen
Der eigene Neubau an Abschnittsgrenzen aus Teil 2 ist **ersetzt**: Die Roll-Ebene bekommt keine Kinder mehr, sondern eine Quelle `ui::roll::RollItems` über `El::virtual_items` (Rune, aus #997). Wir hätten das vor dem eigenen Workaround finden können; seitdem steht in `CLAUDE.md`, dass bei Rune-Problemen zuerst Issues, CHANGELOG und Beispiele durchsucht werden.

- **Welche Items:** wie bisher der Ausschnitt `app::roll_window::RollWindow` (aktueller und nächster Abschnitt mit Rand, bei aktivem Loop der Bereich ab dem Loop-Anfang, Vorzähler zählt zum Abschnitt des Anfangs). `RollItems::keys` liefert von hinten nach vorn `chord-line-{i}`, `note-{i}`, `chord-label-{i}`; `build` baut ein Item aus seinem Key.
- **Wechsel ohne `view`:** Rune fragt `version()` einmal pro Frame, vor dem Layout. Die Quelle berechnet dort den Ausschnitt zur gezeigten Position (Vorschau beim Ziehen, sonst die Uhr) und gibt seinen Abschnitt zurück. Ändert er sich, tauscht Rune nur die austretenden und eintretenden Items; bleibende behalten ihre Knoten. Seek, Loop-Sprung, Ziehen und Tempo brauchen keinen eigenen Weg. Die neuen Noten sind schon im Frame des Wechsels da (Test prüft das in jedem Frame).
- **Neubau von `view`** (Bedienung, Zoom, Notennamen, Loop setzen) bringt eine neue Quelle (`Rc`); Rune baut dann alle Items neu (`populate_rebuild` vergleicht per `Rc::ptr_eq`). Deshalb tragen Keys keinen Generationszähler, und Loop-Anfang und Zoom müssen nicht in die Version.
- **Leitidee 1 gilt wieder ohne Einschränkung:** Während der Wiedergabe läuft `view` nie, auch nicht über Abschnitte, Seek, Loop und Tempo. Der Test `frames_without_rebuild` prüft in jedem Frame: kein `view`-Lauf, und gemountet sind genau die Noten des Ausschnitts zur gezeigten Position.
- `State::roll_window` und `State::roll_window_moved` entfallen; `poll` weiß nichts mehr von der Roll.
- Kein `mount_budget`: Beim Wechsel kommen ~ein Abschnitt Noten auf einmal; gemessen in [[performance]] (Teil 3).
- **Bildrate bleibt 60 Hz:** Ohne Deckel (~96 Bilder/s) halten die Frame-Budgets, die CPU steigt aber um ~10 Punkte über das Budget; bei ~1,8 px pro Bild ist mehr als 60 Hz nicht sichtbar ([[performance]]).

