# Rune-Notizen

Gelerntes über Rune. Rune hat kaum Doku, deshalb kommt hier **alles** rein, was wir aus Quellcode und Beispielen herausfinden.

## Pin
| Datum | rev | Notiz |
|---|---|---|
| 2026-12-18 | `16f6bb7b6fda7a6005981c8039d9f116fb24a0a1` | Projektstart |

## Grundlagen (aus `examples/hello` und `crates/rune/README.md`)
- App: `rune::run(AppSpec::new(title, (w, h), init_fn, view_fn))`; `scenes` für benannte Startzustände (headless: `--snap x.png --scene name`)
- View: `fn view(&State, &mut Cx<State>) -> El`
- Bausteine: `el()`, `row()`, `col()`, `text()`; Builder wie `.size()`, `.w_full()`, `.gap()`, `.center()`, `.px()/.py()`, `.radius()`, `.fill()`, `.hover()`, `.absolute(left, top)`, `.child()`
- Interaktion: `.on_press(|s: &mut State| …)`; A11y über `.role()`, `.label()`, `.focusable()`
- Animation: `.motion(tok::motion::SNAPPY)` animiert Änderungen per Feder
- Farben: `Color::srgb(0xRRGGBB)`, `rune::hex("#…")`, `oklch(…)`, `tok::accent(i, dark)`, `tok::theme(dark)`
- Text-Stile: `tok::type_::{BODY, LABEL, SECTION, TITLE, MONO_CAPTION}`
- Tests: `rune::Runtime::new(state, view, size, Env {…})`, dann `rt.frame(dt)`, `rt.find("key")`, `rt.pointer_down/up`, `rt.presented("key")`
- CLI: `cargo install --git https://github.com/anomalyco/rune --rev <rev> rune-cli` → `rune dev` (Hot-Reload), `rune bundle` (.app/.dmg)

## Hochfrequente Werte & Hintergrund-Threads (aus `examples/live-values`, `crates/rune/README.md`)
- `Live<T>` (`f32`, `[f32; 2]`, `[f32; 4]`, `Color`) und `LiveText`: `.set()` aus **beliebigen Threads**, ohne `view()` neu aufzurufen. Laut Doku 128-bit-atomare Snapshots, allokationsfrei, ignoriert NaN und klemmt ±inf, damit Audio-Callbacks nicht paniken.
- Binden: `.live_opacity(&l)`, `.live_offset(&l)` (additiv in Parent-Punkten), `.live_rotation`, `.live_scale`, `.live_rect([x,y,w,h])`, `.live_fill(&Live<Color>)`, `.live_text(&lt)`
- Glätten: `live.smooth(Spring::new(0.16, 0.0))`
- `AppSpec.setup: Option<fn(&mut S, Waker)>`: einmal beim Start; hier Threads starten und `Live`-Klone hineingeben. `Waker` erzwingt einen Rebuild.
- `AppSpec.poll: Option<fn(&mut S, t: f64, &mut Tx) -> bool>`: pro Frame, `true` = View neu bauen. Headless mit **virtueller Zeit** (`--snap x.png --at 2`), ideal für deterministische Snapshots.
- „Zero work at rest“: `poll` nur `true` zurückgeben, wenn sich sichtbar etwas geändert hat.
- Clipping: `.clip_soft(0.0)` oder `.clip_rounded(r)` auf einem nicht skalierten Parent-Viewport
- Off-Thread-Arbeit: `rune::Latest<T>` (latest-wins), `rune::task::spawn`
- Große Listen: `El::virtual_rows`, `rune::memo`

## Headless-Snapshots (Schritt 1)
- `--snap x.png --scene name` ruft zuerst die `init`-Funktion aus `AppSpec::new` auf (bei uns: MIDI laden), dann die Scene-Funktion, und rendert genau einen Frame. `eprintln!` aus `init` erscheint normal auf stderr, so lässt sich Lade-Logging im Snapshot-Lauf mitlesen.
- Rune schreibt nach dem Snapshot Statistiken auf stderr: `first frame … ms`, `… instances`, `layout nodes …`, `glyphs …`. Gut geeignet, um das Risiko „sehr dichte Songs“ (siehe Architektur) zu messen, ohne ein Fenster zu öffnen.
- Pfade zu Assets am robustesten über `concat!(env!("CARGO_MANIFEST_DIR"), "/assets/…")`, weil `cargo run`, `cargo test` und Snapshots nicht zwingend im selben Arbeitsverzeichnis laufen. Für ein App-Bundle (`rune bundle`) muss das später ersetzt werden.

## Zeitachse, Tasten, Fenstergröße (Schritt 2)
- **Tastatur:** `AppSpec.on_key: Option<fn(&mut S, &KeyEvent, &mut Tx) -> bool>`, `true` = verbraucht. Leertaste kommt als `Key::Text(" ")`, Modifier in `ev.mods.{cmd, ctrl, alt, shift}`. Reihenfolge laut README „Key routing“: Ohne Fokus läuft `on_key` zuerst; hat ein Button den Fokus, drückt **Space den Button** (Schritt 9), `on_key` bekommt die Taste erst danach, falls der Button sie nicht nimmt.
- **Globale Tasten (vor dem Fokus):** `App::on_key_capture(fn(&mut S, &KeyEvent, &mut Tx) -> bool)` hört jede Taste **vor** allem, was den Fokus hat (Schritt 2 im „Key routing“). Gibt es **nicht** als Feld in `AppSpec`, nur am Builder: `rune::App::new(spec).on_key_capture(f).run()` (`rune::run(spec)` ist genau `App::new(spec).run()`). Im Test: `rt.hooks.on_key_capture = Some(f)` (`hooks` ist `#[doc(hidden)] pub`). `tx.text_focused()` = ein Textfeld hat den Fokus, `tx.key_repeat()` = Auto-Repeat. Space aktiviert Buttons standardmäßig beim **Drücken** (Release nur per `press_on_space_release()`), deshalb reicht das Abfangen des Key-down.
- **Test-Helfer:** `rt.key(KeyEvent)` schickt eine Taste, `rt.elements()` liefert alle Elemente mit `key`, `rect`, `focused`; ein Klick per `pointer_down/up` in die Mitte fokussiert den Button (und drückt ihn).
- **Fenstergröße in der View:** `cx.window_size() -> (f32, f32)` bzw. `cx.window_width()`. Die View hängt dann von der Größe ab und läuft bei Resize neu; `window_width()` allein spart Rebuilds bei reinen Höhenänderungen.
- **Slider:** nicht in `rune`, sondern im Crate `rune-kit` (gleiches Repo, gleiche rev, `default-features = false`): `rune_kit::Slider::new(key, v).range(a..=b).step(s).label(..).hide_label().value_text(..).width(w).on_change(|s: &mut S, v, done| ..).build(&rune_kit::Kit::neutral(dark))`.
- **Prozess-Argumente:** `rune::extra_args()` liefert die Argumente, die Rune nicht selbst kennt (bei uns `--song PFAD`). `rune::is_headless()` sagt schon in `init`, ob `--snap/--trace/…` läuft.
- **`Waker`** = `Arc<dyn Fn() + Send + Sync>`; aus einem Thread aufrufen erzwingt `view()`-Rebuild (bei uns nur am Songende, damit der Play-Button wieder „Play“ zeigt).
- **`Live::set`** gibt `bool` zurück und weckt das Fenster nur, wenn sich das Bitmuster ändert. Man kann also jeden Tick alle Tasten-Glows setzen, ohne selbst Änderungen zu verfolgen. `LiveText::set` nimmt `Into<Arc<str>>`, also eine Allokation: nur bei echter Änderung aufrufen.
- **Große Ebene mit `live_offset`:** Eine ~36 000 pt hohe Ebene (`absolute(0, viewport_h − ebene_h)`) in einem Viewport mit `.clip_soft(0.0)` funktioniert. Gezeichnet werden nur die sichtbaren Elemente (~200–300 Instanzen statt ~8 500), Layout-Knoten bleiben aber alle im Baum.
- **Release-Build und Headless:** Ohne Feature `rune/tooling` wertet ein Release-Build **keine** Rune-Flags aus: `--snap` öffnet dann ein normales Fenster! Für Release-Messungen: `cargo build --release --features rune/tooling`.
- **`--trace datei.jsonl`** (mit `--scene`, `--frames N`): eine Header-Zeile, dann pro Frame JSON mit `quality.cpu_ms`, `animating`, `tk` (geänderte Tracks). Am Ende dieselbe Statistik auf stderr wie bei `--snap`.
- **`--snap … --at T`** rendert alle Frames von 0 bis T mit 60 fps virtueller Zeit (bei `--at 30`: 1801 Frames). Die Statistik am Ende ist damit eine echte Frame-Statistik über die Wiedergabe, nicht nur ein Frame.

### Messung Schritt 2: Bohemian Rhapsody (5925 Noten, 5:30, 84 Tasten)
Release + `rune/tooling`, 960×700 pt, Scale 2, Notennamen an, Apple Silicon:

| Lauf | Frames | CPU p50 | p95 | p99 | max | über 16,7 ms | Layout-Knoten | Instanzen |
|---|---|---|---|---|---|---|---|---|
| `--snap --scene later --at 30` (Pause) | 1801 | 0,001 ms | 0,001 ms | 0,002 ms | 21,9 ms (1. Frame) | 0 | 8567 | 193 |
| `--snap --scene playing --at 30` | 1801 | 3,51 ms | 4,02 ms | 5,23 ms | 24,4 ms (1. Frame) | 1 | 8567 | 303 |
| `--trace --scene playing --frames 240` | 240 | 3,60 ms | 3,86 ms | 4,04 ms | 13,9 ms (1. Frame) | 0 | 8567 | 199 |

- Debug-Build zum Vergleich: ~54 ms p50 beim Abspielen. Performance immer im Release messen.
- **Ergebnis:** Auch bei 120 Hz (8,3 ms Budget) bleibt genug Luft. Die Kosten pro Frame kommen vom Verschieben der großen Ebene (alle 8 567 Knoten), nicht vom `view()` (läuft während der Wiedergabe gar nicht, siehe Test `playback_does_not_rebuild_the_view`). **Kein `memo` pro 10-s-Abschnitt nötig**, erst wieder prüfen, wenn Songs deutlich dichter werden oder Namen/Akkorde dazukommen.

## Audio (Schritt 3)
Nicht Rune selbst, aber hier, weil es die Zeitachse betrifft (Details: `docs/architecture.md`).

- **Rune warnt im Debug-Build**, wenn `init` den Main-Thread blockiert: `rune: \`init\` blocked 89 ms … move IO off it with \`rune::Latest\` or a thread` und `first frame took 404 ms (… init 89 ms …): start slow work from \`on_ready\``. Abschaltbar mit `RUNE_PERF_WARN=0`. Bei uns war das das Laden der SoundFont (31 MB); seit sie im Hintergrund lädt, ist die Warnung weg.
- **Einmalige Hintergrundarbeit mit Ergebnis:** `rune::task::spawn_reply(name, Some(waker), || …) -> io::Result<Reply<T>>` (`T: Send`). Läuft auf Runes Task-Pool; ist es fertig, ruft es einmal `waker` auf. Der Waker (aus `setup`) erzwingt einen Frame, und **`poll` läuft am Anfang jedes Frames**: Dort `reply.take() -> Option<Result<T, ReplyError>>` abholen (`Err` = Panic im Task) und `true` zurückgeben, damit `view()` neu läuft. Wird `Reply` vorher fallen gelassen, verfällt das Ergebnis. `rune::task::spawn` ist dasselbe ohne Ergebnis.
- `setup` bekommt den Waker; dort Hintergrundarbeit starten, die die UI später ändern soll (bei uns: Display-Clock-Thread und SoundFont-Laden). Im Test (`Runtime`) wird `setup` nicht aufgerufen, dort `spawn_reply` mit `None` als Waker und `rt.frame()` in einer Schleife.
- `Live::set` aus dem Display-Clock-Thread bleibt der einzige Weg in die UI; der Audio-Callback setzt **keine** Live-Werte (er veröffentlicht nur den Anker).
- Headless (`--snap`, `--trace`, Tests) startet nie Audio (`rune::is_headless()` in `init`), Snapshots bleiben deterministisch.

### Messung Schritt 3: Puffer und Latenz
MacBook-Pro-Lautsprecher, Standardgerät, cpal 0.18 (CoreAudio), `BufferSize::Default`, GeneralUser GS:

| Wert | Messung |
|---|---|
| Sample-Rate | 44 100 Hz, 2 Kanäle, f32 |
| Puffer pro Callback | 512 Frames = 11,61 ms (Callback-Abstand exakt 11,61 ms) |
| Latenz `playback − callback` | 13,97 ms (Gerätepuffer + Gerätelatenz + Safety-Offset, von cpal aus CoreAudio-Properties) |
| Anker-Konsistenz | Abweichung `Δat − Δpos` zwischen aufeinanderfolgenden Puffern: 0,00 ms |
| AudioClock vs. Wanduhr | konstant −33,3 ms über 2 s (= Startweg: Befehl → nächster Puffer → Latenz), kein Driften, kein Sägezahn |
| SoundFont laden | ~89 ms (Debug) |

- Gemessen mit `MYPIANO_SOUNDFONT=… cargo test -- --ignored --nocapture real_device` (stumm, leerer Song) und `cargo run -- --sync-test --soundfont …`.
- **Erste Messung zeigte einen Sägezahn** (Δ springt zwischen −9 und −20 ms, also um einen Puffer). Ursache: `ClockAnchor::position` klemmt `now − at` auf ≥ 0, und weil die Latenz (14 ms) länger ist als ein Puffer (11,6 ms), lag `at` immer in der Zukunft. Die Position stand bis zum nächsten Puffer still. Fix: Audio-Anker ohne Klemme extrapolieren, nach unten durch `floor` (letztes Play/Seek) begrenzt. Test: `clock_is_smooth_when_latency_exceeds_a_buffer`.
- Noch offen: Bluetooth-Kopfhörer (deutlich höhere Latenz, ob CoreAudio sie korrekt meldet) und Hörtest mit `--sync-test`.

## Offen / zu erforschen
- [ ] Ob `App::on_frame_drawn` als Takt für die Display-Clock taugt (statt eigenem Thread)
- [ ] Datei-Dialog / Drag-and-drop (`examples/drop-files`)
- [x] Tastatureingaben (`KeyEvent`) für Leertaste = Play/Pause
- [ ] Wird `setup` auch headless aufgerufen? Bei uns egal (headless gibt es keinen Thread), aber unklar.
- [ ] Woher genau die ~3,5 ms pro Frame beim Verschieben kommen (Culling aller Knoten?) und ob nur sichtbare Abschnitte zu mounten sie senkt
