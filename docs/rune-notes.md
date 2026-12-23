# Rune-Notizen

Gelerntes über Rune. Rune hat kaum Doku, deshalb kommt hier **alles** rein, was wir aus Quellcode und Beispielen herausfinden.

## Pin
**Rune-Bumps immer mit `tools/blank-window/` gegenprüfen** (je 20 Starts minimal + echte App, Ablauf im README dort).

| Datum | rev | Notiz |
|---|---|---|
| 2026-12-18 | `16f6bb7b6fda7a6005981c8039d9f116fb24a0a1` | Projektstart |
| 2026-12-18 | `4434ae9f6e82bdee833be66cec7bae3db52e33b3` | Fix für zufällig leeres Fenster (`0762f072`, siehe *Leeres Fenster*). Toolchain unverändert 1.99.1, keine API-Anpassungen nötig |
| 2026-12-19 | `98390fee5707b65f9a311d12433aa5456f05ad9c` | Schritt 17, 422 Commits (viel `perf(...)` an Runtime/Paint, UI-Stall-Watchdog, `PopupItem`-Badge). Toolchain unverändert 1.99.1 (Rune nimmt zusätzlich das Ziel `wasm32-unknown-unknown` auf), keine API-Anpassungen. 29 Snapshots bitgleich, Tests und Clippy grün. Headless-Frame ~9 % teurer (siehe *Messung Schritt 17*). Neu im Debug-Build: Linker-Warnung „`__eh_frame` section too large (max 16MB)“ (Binary größer, harmlos, nicht abgeschaltet). Blank-Window-Zählung (2026-12-20): 20/20 gezeichnet, minimal und App. App 61 %, minimal 92 %: neuer Referenzwert, weil das Rechteck im neu erzeugten Debug-Patch fast das ganze Fenster füllt; Bild angesehen. Prüflauf im Fenster und Sync-Test ok. Im Fenster (Vorher/Nachher, je 3 Läufe): Audio, Speicher, Laden, Song öffnen gleich; Frame `update` 4–10 % teurer (p95 GeneralUser 4,25 → 4,43 ms), kein neuer Budget-Verstoß; `rune-sha` ~10× schneller. Tabelle: [[performance]] |
| 2026-12-23 | `080b6271e3f0d3e15b2d7c0a718265217a6a8084` | 1149 Commits. Toolchain unverändert 1.99.1, **keine API-Anpassungen** (alle fünf Crates inkl. `rune-objc`), `rune-cli` neu installiert (`rune 0.0.1 (080b6271e3f0)`). Tests (455) und Clippy grün auf macOS, `x86_64-pc-windows-msvc` und `aarch64-apple-ios-sim`. 37 Snapshots (29 Mac + 8 iPad) bitgleich. Blank-Window 20/20 gezeichnet (minimal 92 %, App 61 %, Bild angesehen); dafür `debug-knobs.patch` neu erzeugt (passte seit Schritt 20 nicht mehr auf `src/ui/mod.rs`). Prüflauf und Sync-Test ok. iPad-Simulator: Panel auf/zu, Loop-Griffe A/B ziehen und rasten, Verhalten gleich wie mit `98390fe` (dort gegengeprüft). Bundle: `on_quit` speichert (Änderung 0,2 s vor ⌘Q kommt an, Neustart zeigt sie). Im Fenster: CPU beim Abspielen +1–3 Punkte (24 → 25–27,5 %, Budget hält), dafür konstant 60 Bilder/s; langsame Starts unverändert. Tabelle: [[performance]] „Rune-Bump `98390fe` → `080b627`“ |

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
- **Unbekannte Argumente:** Rune ignoriert sie nur (sie landen in `extra_args()`), das Fenster geht trotzdem auf. In Builds mit Werkzeugen (Debug/`devtools`, `tooling`) beantwortet Rune `--help`/`-h` selbst (druckt seine Hilfe, `exit(0)`), sobald `extra_args()` zum ersten Mal gelesen wird; eigene `--help` deshalb vorher aus `std::env::args` lesen. Ohne Werkzeuge (Release) liefert `extra_args()` alle Argumente unverändert (`std::env::args_os().skip(1)`). Quelle: `rune-host/src/app/app_args.rs`, `tooling_hooks.rs` (Schritt 13a).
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

## Echtes Fenster prüfen (Inspect-Socket)
Headless (`--snap`) ist ein eigener Render-Pfad. Um das **echte** Fenster zu sehen, gibt es Runes Inspect-Socket (JSON-RPC 2.0, eine Zeile pro Nachricht):

```sh
cargo build --release --features rune/tooling     # ohne tooling ist der Socket aus
( sleep 4
  echo '{"jsonrpc":"2.0","id":1,"method":"window.foreground","params":{}}'; sleep 1
  echo '{"jsonrpc":"2.0","id":2,"method":"snap","params":{"path":"target/real.png"}}'; sleep 1
  echo '{"jsonrpc":"2.0","id":3,"method":"quit","params":{"confirm":true}}'
) | RUNE_INSPECT_SOCKET=stdin ./target/release/mypiano --song "…"
```
- Methoden (`hello` listet sie): `windows`, `tree`, `find`, `action`, `snap`, `input`, `wait`, `clock`, `window.resize`, `window.foreground`, `record.start/stop`, `quit`.
- `snap` liest den nächsten tatsächlich gerenderten Frame (`frame_captures`), keine Offscreen-Kopie; Antwort enthält `frame`, Pixelgröße und `scale`. `windows` meldet u. a. `occluded` (verdeckt) und `idle`.
- `quit` braucht `{"confirm": true}`, `action` braucht die aktuelle `revision` (aus `tree`/`windows`).
- `window.resize {"width", "height"}` in Punkten; Antwort sagt `presented: true/false`.
- `find {"key": "…"}` liefert das Element mit `text` (bzw. `label` bei Text mit fetten Teilen), `rect` und `revision`; gut, um Live-Texte wie die Zeit (`time`) im laufenden Fenster abzulesen. Eine `action` auf einen Schlüssel, den es in dieser Revision nicht gibt, antwortet mit Fehler `-32008` („live element key … not found“).
- Für längere Abläufe die App als Unterprozess mit `RUNE_INSPECT_SOCKET=stdin` starten und Zeilen über stdin/stdout austauschen (Antwort per `id` zuordnen); vor jeder `action` die `revision` frisch aus `windows` holen.
- Inspect-Socket, **Popup-Menü beantworten:** `{"method":"input","params":{"type":"menu-pick","id":"…"}}` (abbrechen: `"type":"menu-cancel"`), nachdem ein Klick das Menü geöffnet hat. Das native Menü erscheint dabei nicht.
- Inspect-Socket, **Regler bedienen:** `action` mit `"increment"`/`"decrement"` auf den Key eines `rune_kit::Slider` geht um einen `step`.
- `ElementInfo` (Tests) hat kein `checked`-Feld; der gewählte Zustand eines Segments lässt sich über `fill` prüfen.
- `MTL_DEBUG_LAYER=1` schaltet die Metal-Validierung ein (meldet sich mit „Metal API Validation Enabled“ auf stderr).
- Das Feature `rune/tooling` ändert nur Start/Devtools (`rune-host/src/app/start.rs`), nicht den Render-Pfad.

### Untersuchung „leeres Fenster mit Bohemian Rhapsody“ (2026-12-18, nicht reproduziert)
Verdacht: Die Roll-Ebene (~36 000 pt, ×2 ≈ 72 000 px) überschreitet das Metal-Texturlimit (16 384, `rune-gpu/src/metal`), sobald Rune sie als Textur zusammensetzt.
- Rune legt Ebenen nur mit `El::cache()` als Textur an (opt-in, nutzen wir nicht); selbst gecachte Ebenen über dem Limit werden gekachelt (`rune-render-fx/src/layers/tiles.rs`).
- Echtes Fenster, Release + `rune/tooling`, Metal-Validierung an, Apple Silicon, Retina (Scale 2): Bohemian vollständig gezeichnet, im Stand, beim Abspielen und bei 1700×1050 pt. Keine Metal-Fehler.
- Gegenprobe mit einer noch längeren Ebene: `--sync-test` (600 s → 66 000 pt ≈ 132 000 px) wird ebenfalls vollständig gezeichnet.
- **Ergebnis: Texturlimit als Ursache hier widerlegt.**

### Leeres Fenster: zufällig, Rune-GPU-Startpfad (2026-12-18, behoben mit Rune `4434ae9`)
Werkzeuge zum Nachzählen: `tools/blank-window/` (README dort). Befund mit `16f6bb7`:
- **Achtung beim Prüfen:** `snap` erzwingt selbst einen Frame, `windows` sagt nicht, was auf dem Bildschirm steht. Verlässlich ist nur eine Aufnahme des Fensters von außen: `screencapture -x -o -l<CGWindowID> datei.png` (braucht die Freigabe „Bildschirmaufnahme“ für das Terminal/VS Code; die Fenster-ID liefert `CGWindowListCopyWindowInfo` zur PID).
- Leer heißt: nur die Füllung der Wurzel ist zu sehen (mit roter Wurzel-Füllung gegengeprüft), alle Kinder fehlen. Der Inspect-Baum (`tree`) ist dabei vollständig und identisch mit dem guten Fall.
- Häufigkeit (je 8–12 Starts, Release + tooling): Standard ~30–50 % leer, auch mit `--soundfont /nicht/da.sf2`, auch mit künstlich 2 s verzögertem Laden und **auch ganz ohne `setup`** (kein Thread, kein Laden, keine Wakes). Das SoundFont-Laden ist also nicht die Ursache.
- `RUNE_CPU_FIRST=only` (nur CPU-Renderer): 0/10 leer. `RUNE_CPU_FIRST=0` (sofort GPU): 2/10. Also GPU-/Metal-Pfad.
- Auslöser in der View: schon `col().padding().fill()` mit **einem großen schlichten Kind** (920×468 pt, kein Radius, kein `live_offset`, kein `clip_soft`) ist 6/10 leer. Klaviatur allein (viele kleine Rechtecke), Bedienleiste allein und `examples/hello`: je 0/10.
- Signatur: Leere Läufe haben im Inspect `revision 2` statt 1, also einen zweiten View-Build ~60–100 ms nach dem ersten. Backtrace dieses Builds: `rune_window::macos::occlusion::imp_did_change_occlusion` → `Host::on_macos_window_uncovered_internal` → `Host::trigger_macos_launch_redraw` (`rune-host/src/window/host/create/first_frame.rs`, Zustandsautomat `rune-host/src/window/surface/launch_display.rs`): Das Start-Drawable vor dem Einblenden wurde verworfen, Rune zeichnet sofort neu. Nach diesem Redraw fehlen die Kinder **dauerhaft**: Weder ein späterer View-Rebuild (`poll` → `true`), noch eine `Live`-Änderung, noch `snap`, noch `window.resize` bringen sie zurück.
- **Behoben** durch Rune `0762f072` „fix(macos,metal): stop clearing CAMetalLayer.contents on hide and recover stale Cover::System“, enthalten in `4434ae9`. Zählung je 20 Starts, Release + tooling, Apple M5, Retina:

  | Fall | `16f6bb7` leer | `4434ae9` leer |
  |---|---|---|
  | minimal (Wurzel + großes Rechteck, ohne `setup`) | 3/20 | 0/20 |
  | echte App (Test-Song, mit SoundFont) | 13/20 | 0/20 |

  Der Start-Redraw nach „Fenster sichtbar“ kommt mit `4434ae9` weiter vor (minimal: 3/20 Starts mit zweitem View-Build), zeichnet aber jetzt vollständig.
- Nebenbefund: Ein App-Wake (`Waker` aus `setup`) in den ersten ~300 ms führt oft erst ~1,15 s nach Start zu einem `poll`. Vermutlich hängt `WakeGate` (koalesziert, `pending`) in der Startphase. Ein Wake **vor** dem Host-Start wird ausdrücklich verworfen (`rune-host/src/window/host/events/user.rs`: `if !self.started { app_woken.clear(); return; }`). Folge bei uns: „Lädt Klänge…“ bleibt bis zu ~1 s länger stehen als nötig. Gemessen mit `16f6bb7` (Laden fertig bei ~200–335 ms → `poll` erst bei ~1 157–1 176 ms; Laden fertig bei ~2,1 s → `poll` sofort). Nur notiert, nicht weiter untersucht.
  - **Nachgemessen mit `4434ae9` (2026-12-19, Schritt 16 Teil 2):** Zeitstempel „Laden fertig“ (Ende der `spawn_reply`-Closure) gegen „`poll` holt ab“, je Lauf ab Prozessstart. Release + tooling, GeneralUser GS (Laden fertig bei 115–216 ms): Abstand 13–116 ms, meist 25–46 ms (13 Läufe). Salamander (fertig bei 241–555 ms): 0 ms (8 Läufe). Release ohne tooling (wie im Bundle), GeneralUser: 21–50 ms (6 Läufe). Der Abstand ist der Weg bis zum nächsten Frame in der Startphase; nach dem ersten Frames kommt der Wake sofort. **Kein ~1-s-Hänger mehr**, vermutlich mit dem Fix des Start-Redraws (`0762f072`) verschwunden. Keine Änderung in der App nötig.

## Spurwahl, Dateien öffnen (Schritt 4)
- **Dateidialog:** `tx.open_files(FileDialogOptions { title: "…".into(), ..Default::default() }.filter("MIDI", &["mid", "midi"]), |s: &mut S, result, tx| …)`. `result: Result<Option<Vec<PathBuf>>, _>`, `Ok(None)` = abgebrochen. `open_file` gibt es auch (einzeln). Einen `Tx` bekommt man in `.on_press(|s: &mut S, tx: &mut Tx| …)`, die Variante mit zwei Argumenten geht ohne Weiteres.
  - Test: `rt.file_dialog() -> Option<(FileDialogKind, &FileDialogOptions)>`, dann `rt.resolve_file_dialog_files(Some(vec![pfad]))` und `rt.frame(…)`.
  - **Dateidialog braucht Feature `native-file-dialog`, headless nicht testbar.** Ohne das Feature (`rune = { …, features = ["native-file-dialog"] }`, wie in `examples/drop-files/Cargo.toml`) liefert `open_files` im Fenster nur `Err`: „file dialogs need Rune's native-file-dialog feature“. Die Test-Runtime (`rt.file_dialog()`/`resolve_file_dialog_files`) funktioniert auch **ohne** Feature. Deshalb waren unsere Tests grün, obwohl der Button im Fenster nicht ging.
  - Auch das echte Fenster mit Inspect-Socket (`RUNE_INSPECT_SOCKET`) zeigt **kein** natives Panel: Rune hält den Dialog intern offen (`tree` enthält `fileDialog { kind, title, filters, multiple }`) und löst ihn per `{"method":"input","params":{"type":"file-dialog","paths":["/abs/x.mid"]}}` auf (Abbruch: `"type":"file-dialog-cancel"`). Das prüft den Weg in die App, nicht das NSOpenPanel. Das Panel selbst nur von Hand prüfen.
- **Drag-and-drop:** `.on_drop_files(|s: &mut S, files: &[PathBuf], tx| …)` an der Wurzel der View deckt das ganze Fenster ab. `.accepts_extensions(&["mid", "midi"])` filtert ohne Groß-/Kleinschreibung. Trägt der Drag keine passende Datei, prallt er ab (der Handler läuft nicht). Weitere Hooks: `on_drop_hover`, `accepts_drag`, `on_drop_rejected`, `Tx::drag_paths` (Beispiel `examples/drop-files`). Im Test: `rt.drop_files(vec![pfad], rt.find("key"))`.
  - `App::on_open_files` (Datei per Finder „Öffnen mit“) gibt es auch, nutzen wir noch nicht (braucht ein App-Bundle).
- **Schalter:** `rune_kit::Switch::new(on).key(k).label(l).hide_label().on_toggle(|s: &mut S| …).build(&kit)` (Rolle `switch`, Space/Enter schalten). Ohne `hide_label` steht das Label daneben.
- **Scrollen:** `.scroll(ScrollSpec::default())` auf einem Element mit begrenzter Höhe (bei uns `.grow(1.0)` in einer Spalte mit fester `h`). Laut README kollabiert ein gewachsenes Scroll-Element in einem Vorfahren ohne feste Höhe auf 0 pt. **Der Container muss eine `col()` sein, kein `el()`** (siehe Schritt 7).
- **Zeilen in Listen:** `row()` ist so breit wie der Inhalt. Für rechtsbündige Spalten (Schalter unter Spaltenköpfen) braucht die Zeile `.w_full()` und das mittlere Kind `.grow(1.0)`; Kopfzeile und Zeilen müssen denselben `gap` haben.
- **`live_fill(&Live<Color>)`** funktioniert zusammen mit `live_opacity` auf demselben Element (Tasten-Glow in Stimmenfarbe). `Color` ist ein `Copy`-Struct `{ r, g, b, a }` (f32, linear 0–1), als `const` anlegbar.
- **Test-Runtime und direkte Zustandsänderungen:** `rt.state.foo()` gefolgt von `rt.frame(…)` baut die View **nicht** neu (nur Events, `poll → true` oder Waker tun das). Für Änderungen, die im Baum sichtbar sein sollen: `rt.update(|s, tx| …)`.
- **Inspect-Socket, `action`:** `{"method":"action","params":{"key":"play","action":"click","revision":N}}`. `revision` ist Pflicht und ändert sich mit jedem View-Build, also vorher `windows` fragen. Aktionen: `click, focus, expand, collapse, increment, decrement, scrollIntoView, contextMenu, custom`.
- **Inspect-Socket, `snap` kann fehlschlagen** (Antwort mit `error` statt `result`), z. B. direkt nach `window.foreground`. Dann wird **keine** Datei geschrieben, und eine alte Datei gleichen Namens bleibt liegen. Antworten immer prüfen und alte Snapshots vorher löschen (ist uns passiert: alte Bilder sahen aus wie eine stehende Uhr).

### Messung Schritt 4: Schalter während der Wiedergabe
Release, Test-Runtime, 960×700 pt, Scale 2, Bohemian Rhapsody: Preset „Alles“ (4810 sichtbare Noten) → Frame mit View-Rebuild 4,5–6,1 ms, nächster Frame 2,0 ms; „Nur Klavier“ (1920 Noten) → 3,0 ms, dann 0,9 ms. Zustand (Timeline, Roll-Noten, Live-Ziele) neu bauen: 0,1–0,2 ms. Im echten Fenster läuft die Roll beim Schalten nahtlos weiter (Inspect: Bass bei 0:19 eingeblendet, Anzeige 1 s später 0:21).

## Notennamen & Akkorde (Schritt 5)
- **`live_text` malt nur in die Box, die beim View-Aufbau gemessen wurde** (`rune-el/src/el/text/effects.rs`): `text("00:00")` reserviert die Größe des Platzhalters, Überlauf wird abgeschnitten. Mit Starttext `""` ist die Box 0 breit, und der Live-Text ist **unsichtbar**, obwohl `LiveText::get()` den richtigen Wert hat. Tests auf `get()` fangen das nicht, nur ein Snapshot.
  - Lösung bei wechselnder Breite: **`.live_text_reflow(&lt)`**. Misst bei jeder Änderung neu, deren Größe oder Grundlinie sich ändert, und legt das Layout neu aus, ohne `view()`. Verschobene Nachbarn animieren dabei auf ihrer Layout-Feder; `.instant_changes()` (oder `LiveText::set_instant`) lässt sie in einem Frame landen.
  - Alternative: feste Größe `.size(w, h)` oder ein Platzhalter in Maximalbreite.
- `LiveText::set` nimmt `Into<Arc<str>>`: Ein fertiges `Arc<str>` (bei uns der Akkordname aus der Zeitleiste) wird ohne Allokation übernommen.
- `TextStyle::new(size, weight)` für große Texte außerhalb der `type_`-Stufen; `.opacity(f)` auf Text funktioniert.

## Fortschrittsleiste & Loop (Schritt 6)
- **Ziehen:** `.on_drag(|s: &mut S, d: &mut Drag, tx: &mut Tx| …)` bekommt `Phase::Down`, `Move`, `Up` (auch ohne Bewegung: ein Klick ist Down + Up). `d.x`, `d.y`, `d.start_x`, `d.w`, `d.h` in **Punkten des Elements** (ab seiner linken oberen Ecke), `d.dx/dy` in Fensterpunkten. `d.press_mods()` = Modifier beim Drücken (Shift+Ziehen). `d.cancelled()` bei `Up` prüfen (Escape, Fokusverlust): dann nichts übernehmen.
- **`tx.live_only()`** im Handler: Es haben sich nur Live-Werte geändert, `view()` läuft nicht. Debug-Builds prüfen das stichprobenartig (bauen die View trotzdem und melden Unterschiede). Beim Ziehen auf der Leiste genutzt (Vorschau über `live_offset`).
- **Modifier im Test:** `rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods { shift: true, ..Default::default() }))` vor `pointer_down`; danach wieder auf `false`.
- **`on_key` im Test:** Feld direkt an der Runtime, `rt.on_key = Some(f)` (anders als `rt.hooks.on_key_capture`). `AppSpec.on_key` läuft **nach** dem fokussierten Element: Ein fokussierter `rune_kit::Slider` nimmt ← / → selbst, `on_key` bekommt sie dann nicht. Für A/B/L/← / → gewollt.
- **Inspect-Socket, Tasten:** `{"method":"input","params":{"type":"key","name":"ArrowRight"}}`. Namen sind DOM-Namen (`ArrowLeft`, `ArrowRight`, `Enter`, …), ein einzelnes Zeichen ist Text (`"a"`, Leertaste als `" "`). `"right"` oder `"space"` werden abgelehnt (`unknown key`).
- **Breite in der View, Wert im Thread:** Die Positionsmarke braucht `Anteil × Breite`, die Breite kennt nur `view()` (`cx.window_size()`). Die View legt sie in einem `AtomicU32` ab und setzt dabei die Marke neu (`Live::set` aus `view()` geht, weckt nur bei Änderung); der Display-Clock-Thread liest sie. So stimmt die Marke auch nach einem Resize im Pausenzustand.

## UI/UX-Pass (Schritt 7)
- **SVG-Icons:** `rune::icon(&ICON, größe).color(c)` mit `static ICON: rune::Icon = Icon { name: "eindeutig", view: 16.0, body: r#"<path … stroke="currentColor"/>"# }` (Beispiel `examples/cursed-settings/src/icons.rs`). `body` ist echtes SVG ohne `<svg>`-Hülle; `<g>` mit geerbten Attributen, `<circle>`, `stroke-width`, `stroke-linecap` funktionieren. `currentColor` = Farbe aus `.color()`.
- **Tooltips:** `.help("…")` (macOS: AppKit-Tooltip), `.help_when_truncated("…")` zeigt ihn nur, wenn der Text gerade gekürzt ist. Icon-only-Buttons brauchen `.label(..)` oder `.help(..)`.
- **Kürzen mit „…“:** `text(..).truncate()` (eine Zeile, setzt `flex-shrink: 1` und `min-width: 0`). Damit es greift, brauchen auch die Eltern in der Zeile `.min_w(0.0)`/`.shrink()` bzw. `.grow(1.0).min_w(0.0)`. Begrenzen mit `.max_w(..)`.
- **Bedienungshilfen:** `.checked(bool)` setzt den Zustand für `role("switch")`/`role("radio")` (eigene Icon-Schalter statt `rune_kit::Switch`). `role("radiogroup")` für das Segment-Control.
- **Einzelne Rahmenseiten:** `.border_sides([oben, rechts, unten, links], farbe)` (Trennlinie unter der Bedienleiste, rechts an der Seitenleiste, Loop-Ränder links/rechts).
- **Hover:** `.hover(farbe)` ist eine **Überlagerung** über der Füllung, kein Ersatz. Weiß/schwarz mit wenig Deckkraft passt für jede Fläche.
- **Tabellarische Ziffern:** `TextStyle { features: "'tnum' 1", ..TextStyle::new(13.0, 500.0) }` geht als `const`. `Color::srgb` ist **kein** `const fn`, deshalb Farb-Tokens als `u32`. `Color::alpha(a)` für Deckkraft.
- **Vektorformen:** `rune::canvas(Shape::new().fill(vec![[x, y], …], farbe))` zeichnet Polygone ohne eigene Ebene (bei uns: Streifen ab Stimme 17). **`.rotate()` legt pro Element eine isolierte Ebene an**, für Tausende Notenbalken ungeeignet. `linear_gradient` hat höchstens 16 Stopps, für Streifenmuster zu wenig.
- **Scrollen, zweiter Fallstrick:** Der Scroll-Container muss eine `col()` sein. Ein `el()` ist eine Zeile; darin wird die Listen-`col()` quer auf die Höhe des Viewports gestreckt, der Inhalt läuft über sie hinaus und **nichts scrollt** (Offset bleibt 0). Das war der Fehler „Seitenleiste scrollt nicht“ aus Schritt 4.
- **Test-Runtime:** `rt.set_viewport((w, h), scale)` simuliert ein Resize (View läuft neu), `rt.wheel(x, y, dy)` scrollt (`dy < 0` = nach unten), `rt.scroll_offset_f64("key")` liefert den Scroll-Versatz. **`rt.elements()` meldet Layout-Rects ohne Scroll-Versatz**, gescrollte Kinder stehen dort unverändert.
- **Fenster:** `AppSpec.min_size: Option<(f32, f32)>`. Headless-Größe: `--size 1440x900` (Punkte), z. B. `cargo run -- --snap target/x.png --scene review --size 960x640 --song …`.
- **Eigene Titelleiste (macOS):** `rune::App::new(spec).titlebar(rune::Titlebar::new(52.0))`: Inhalt bis ganz oben, Ampel vertikal in der Leiste zentriert (eigene Position: `Titlebar::traffic_lights(x, y)`, ausblenden: `.controls(false)`). `cx.chrome_insets()` liefert `leading` (rechte Kante des Zoom-Knopfs, **von AppKit gemessen**, 77 pt bei 52 pt Leiste; 0 im Vollbild), `height` und `top` (eingeblendete Menü- und Titelleiste im Vollbild; die View läuft bei Änderung von selbst neu). Headless meldet `leading` wie das Fenster, zeichnet die Ampel aber nicht. Im Test: `rt.set_chrome_insets(ChromeInsets::new(leading, trailing, height).with_top(t))`.
- **Fenster ziehen:** `.window_drag()` auf der Leiste: freie Stellen ziehen das Fenster, Doppelklick zoomt/minimiert nach Systemeinstellung, Controls behalten ihre Klicks. Inspect-Socket-Eingaben gehen nur in die App, nicht durch AppKit; Ziehen, Doppelklick und den grünen Knopf deshalb mit echten `CGEvent`s prüfen (braucht die Freigabe „Bedienungshilfen“), Fensterrahmen über `CGWindowListCopyWindowInfo`.
- **Flex-Falle:** `.grow(1.0)` setzt `flex-basis: 0`, **Padding zählt aber zur Grundgröße**. Zwei gleich wachsende Gruppen sind nur gleich breit, wenn keine eigenes Padding hat (Ampel-Freiraum deshalb in einer inneren Zeile).
- **`rune_kit::Kit`** hat öffentliche Felder: `kit.c.bg_accent = farbe` färbt die Füllung des Sliders.
- **Messung Schritt 7** (Release + `rune/tooling`, `--scene playing --at 30`, 1440×900, Bohemian Rhapsody, Vorschlag = Klavier sichtbar): p50 0,89 ms, p99 1,03 ms, 0 von 1800 Frames über Budget, 887 Instanzen.

## App-Bundle (Schritt 8)
Entscheidung: [[0010-app-bundle]].
- **`rune bundle` im Workspace (Schritt 12):** Mit der App als Wurzelpaket und `[workspace] members = [".", "crates/mypiano-core"]` baut `rune bundle` unverändert (ohne `-p`), Ausgabe weiter `target/bundle`; `Info.plist` bitgleich zu vorher. `[package.metadata.rune.bundle]` bleibt im Wurzelpaket.
- **CLI installieren:** `cargo install --git https://github.com/anomalyco/rune --rev <pin> rune-cli --locked` → `~/.cargo/bin/rune`. `rune --version` zeigt die ersten 12 Zeichen der rev (`rune 0.0.1 (4434ae9f6e82)`). Bei jedem Rune-Bump neu installieren.
- **Konfiguration** (Quellcode `crates/rune-cli/src/bundle/config.rs`, `parse_bundle_table`): Reihenfolge Defaults < `Cargo.toml` `[package.metadata.rune.bundle]` < `rune.toml` `[bundle]` < Umgebung < CLI. Schlüssel mit **Unterstrich**: `name`, `id`, `bin`, `version` (Default: Paketversion), `build_version`, `icon`, `resources`, `file_types`, `schemes`, `category`, `copyright`, `min_macos` (Default 13.0), `entitlements`, `formats` (`app`, `app-zip`, `dmg`, …), `sign_identity`, `sign`, `notarize`, `out_dir` (Default `target/bundle`), `features`, `debug`, `usage = { KEY = "…" }`. Schlüssel, die nach Geheimnis aussehen (`password`, `secret`, …), lehnt es ab. `rune bundle --dry-run` prüft die Konfiguration, ohne zu bauen.
- **`file_types`:** `"ext:mime[:uti[:role]]"`, höchstens 4 Teile (`"mid:audio/midi:::Viewer"` scheitert, richtig ist `"mid:audio/midi::Viewer"`, leere UTI = keine). Rollen: `Viewer`, `Editor`, `Shell`, `None`. Mit UTI schreibt Rune zusätzlich `LSItemContentTypes` **und** `UTExportedTypeDeclarations` (also nicht für System-Typen wie `public.midi-audio`). `LSHandlerRank` setzt es nicht.
- **`resources`:** `"quelle[:ziel]"`, relativ zum Crate, landet in `Contents/Resources/ziel`. Zur Laufzeit gibt es in `rune` keinen Helfer für den Ressourcen-Ordner: selbst über `std::env::current_exe()` → `Contents/MacOS/..` → `Contents/Resources`.
- **`icon`:** eine `.icns` wird nur kopiert (`CFBundleIconFile`). Ein `.icon`-Ordner (Icon Composer) wird mit `xcrun actool` übersetzt, das braucht Xcode. SVG → PNG geht ohne Zusatztools mit AppKit (`NSImage(contentsOfFile:)` liest SVG), dann `iconutil -c icns` (unser `scripts/make-icon.sh`). AppKits SVG-Renderer kann `clipPath`, Verläufe mit `stop-opacity`, `transform` und **`filter` mit `feGaussianBlur`** (Schatten des App-Icons, per Pixelwerten geprüft: weicher Abfall statt harter Kante). Schatten im macOS-Raster: Form 824 px in 1024, Schwarz 50 %, σ 10, 12 px nach unten → unter der Form α ≈ 0,22, nach ~40 px weg.
- **Signatur:** `sign_identity = "-"` → `codesign --force --deep --sign -` (ad-hoc). Ohne Identität signiert es auf macOS ebenfalls ad-hoc. Notarisierung mit `-` lehnt es ab. Ausgabe: `target/bundle/myPiano.app` und ein Beleg `mypiano.bundle.json` (Hashes). Gebaut wird Release **ohne** `rune/tooling`: keine Rune-Flags (`--snap`), kein Inspect-Socket.
- **`App::on_open_files(fn(&mut S, &[PathBuf], &mut Tx))`:** macOS `'odoc'` (Finder-Doppelklick, „Öffnen mit“, Datei aufs Dock-Symbol, `open -a App datei`), nie mit leerer Liste. Beim Start durch eine Datei läuft er **vor dem ersten Frame**, also auch vor `setup` (unser Waker ist dann noch `None`). Läuft die App schon, kommt die Datei in den laufenden Prozess, ohne `single_instance`. Das Fenster nach vorn holen ist laut Doku Sache der App; im Test kam es von selbst nach vorn (Launch Services aktiviert die App). Headless-Skripte: `{"t": 0.1, "open_files": ["a.mid"]}`. Im Test die eigene Funktion über `rt.update(|s, tx| on_open_files(s, &files, tx))` aufrufen.
- **Standard-App für den Doppelklick** setzt das Bundle nicht. `NSWorkspace.shared.setDefaultApplication(at:toOpen:completion:)` (Swift-Name mit `completion:`, nicht `completionHandler:`) oder Finder „Alle ändern…“. Abfragen: `urlForApplication(toOpen: UTType)` (`scripts/default-app.swift`).

### Prüfung Schritt 8 (2026-12-18, Apple Silicon, `target/bundle/myPiano.app`)
Gestartet mit `open`, also über Launch Services wie aus dem Finder (Elternprozess `launchd`, keine Terminal-Umgebung, Arbeitsverzeichnis `/`). Fenster von außen aufgenommen (`screencapture -l`).

| Prüfung | Ergebnis |
|---|---|
| Start ohne Datei | Demo-Song aus `Contents/Resources/midi/test.mid` geladen |
| SoundFont aus `~/Library/Application Support/myPiano/soundfonts/` | gefunden: kein Hinweis „Ohne Ton“/„Lädt Klänge…“, coreaudiod hält eine Audio-Assertion für den Prozess |
| Ton | Play per Leertaste (System Events): Uhr läuft auf der AudioClock (0:03 nach 3 s). Hörbar: **von Hand bestätigen** |
| „Öffnen mit“, App läuft (`open -a myPiano.app x.mid`) | Song im offenen Fenster geladen, kein zweiter Prozess, Ton danach wieder da |
| „Öffnen mit“, App läuft nicht | App startet direkt mit dem Song, Ton da (SoundFont nur einmal geladen) |
| Doppelklick (`open x.mid`, nach `scripts/install.sh -y`) | Standard-App für `public.midi-audio` jetzt `~/Applications/myPiano.app` (vorher GarageBand), ohne Rückfrage des Systems. `open x.mid` startet sie mit dem Song, Ton da. Finder per AppleScript (`tell application "Finder" to open …`) startete nichts (vermutlich fehlende Automations-Freigabe); einen echten Doppelklick im Finder von Hand prüfen |

## Bibliothek, Menü, Beenden (Schritt 9)
- **Natives Menü:** `MenuItem::new(titel, fn)`, `MenuItem::with_action(titel, closure)` (Closure `Send + Sync`, z. B. mit einem `PathBuf` pro Eintrag), `MenuItem::submenu(titel, kinder)`, `MenuItem::separator()`, `.id(..)`, `.menu("File")` (Top-Level-Menü), `.enabled(false)`, `.key_equivalent("cmd+o".parse()?)`. Zur Laufzeit ersetzt `AppHandle::set_menu(items)` **alle** eigenen Einträge (`App::handle()` vor `run`, per `App::init(move || …)` in den State).
  - **Fallstrick:** Ohne `App::menu_item(..)` beim Bauen erscheint ein per `set_menu` gesetztes Menü nie (kein Fehler). Und `set_menu` aus `init` liefert `Err(MenuError::NotRunning)`. Lösung: Startwerte per `App::menu_item` registrieren, in `setup` (oder später) `set_menu`.
  - **Reihenfolge:** Menünamen „File“, „Edit“, „Window“, „Help“ sortiert Rune wie macOS (`standard::top_index`). Ein Menü „Ablage“ landete hinter „Bearbeiten“. Deshalb intern `"File"` und übersetzen: `rune::set_labels(|l| match l { Label::Menu("File") => Some("Ablage".into()), … })` (auch `Cut`, `Quit(app)`, `About(app)` usw.; „Start Dictation…“ kommt von AppKit selbst und bleibt englisch).
  - Test: `menu.children()`, `title()`, `is_enabled()`, `is_separator()`, `invoke(&mut s, tx)` in `rt.update(|s, tx| …)`.
  - System Events: `click menu item "X" of menu 1 of menu item "Zuletzt geöffnet" of menu 1 of menu bar item "Ablage" of menu bar 1` (Prozessname `mypiano`).
- **Beenden:** `App::on_quit(fn(&mut S, &mut Tx))` läuft synchron bei ⌘Q, Dock, letztem Fenster zu, Abmelden. Dort speichern. (`on_quit_request` = Rückfrage, `on_quit_cleanup` = asynchrones Aufräumen mit Frist.)
- **Timer ohne Thread:** `tx.wake_after(Duration)` bzw. `tx.wake_at(t)` aus `poll` oder Handlern: `poll` läuft dann zur Frist (Debounce). `poll` läuft im Fenster nach jedem nicht-`live_only`-Handler im selben Frame; in der Test-Runtime nach `rt.update` erst im nächsten `rt.frame`.
- **`rune-sha`** (`sha256(&[u8]) -> [u8; 32]`, `hex_lower`) und **`rune-json`** (`parse_owned(&str) -> Value`, `Value::{Object(Vec<(String, Value)>), Array, Float, Uint, …}`, `get`, `as_f64/as_u64/as_bool/as_str`, `to_string_pretty()`) gibt es als eigene Crates im Workspace, ohne Abhängigkeiten; `rune` exportiert nur `rune::rune_json`. Als Git-Dependency mit derselben rev einbinden.
- **Echtes Fenster per Skript:** Der Bedienungshilfen-Baum ist für System Events leer (`entire contents` liefert nichts). `click at {x, y}` von System Events trifft Buttons (`on_press`), aber nicht `on_drag` (Fortschrittsleiste) und nicht die Bedienleiste (`window_drag`). Ein CGEvent-Klick mit 120 ms Haltezeit (`mouseMoved`, `leftMouseDown`, `leftMouseUp`) geht überall. Vorsicht: Ein Screenshot, den der Editor öffnet, holt den Editor nach vorn, folgende Klicks und Tasten landen dort.

### Prüfung Schritt 9 (2026-12-19, `target/bundle/myPiano.app`, per `open` gestartet)
| Prüfung | Ergebnis |
|---|---|
| Start ohne Datei | Startbildschirm, Menü Ablage → „Öffnen…“, „Zuletzt geöffnet“ (leer: „Keine Einträge“, „Liste leeren“ aus) |
| Song per „Öffnen mit“ | geladen, Menü und `library.json` ziehen nach |
| Ändern (Klicks/Tasten): Waldhorn sichtbar, E-Bass stumm, Tempo 45 %, Loop T. 40–44 an, Position 1:01, „Aa“ aus, Seitenleiste zu | 1 s danach in `library.json`; die Seitenleiste (0,3 s vor ⌘Q) über `on_quit` |
| ⌘Q, Neustart ohne Datei | Startbildschirm mit „Bohemian · 5:30 · zuletzt geübt vor 1 Minute“, „Aa“ aus, Seitenleiste zu |
| Klick auf den Eintrag | alles wieder da (Stimmen, 45 %, Loop T. 40–44 an, 1:01) |
| Anderer Song, dann Ablage → Zuletzt geöffnet → Bohemian | Liste „Etüde, Bohemian“, alles wieder da; ⌘Q schreibt ohne liegen gebliebene `.tmp` |

## MIDI-Keyboard, Popup-Menü, Pulse (Schritt 10)
- **`Live::pulse(active, rest, hold)`**: geglättete Bindungen laufen auf `active`, bleiben `hold` lang dort und gehen dann auf `rest`; `get()` und ungeglättete Bindungen lesen sofort `rest`. Wirkt also nur mit `live.smooth(Spring::new(d, b))`, Rückweg eigens per `.rest(Spring::new(…))`. `El::live_opacity` nimmt `impl Into<Binding<f32>>` (also auch eine geglättete Bindung). Farb-Bindungen (`live_fill`) springen immer, ohne Spring. Bei uns: Feedback grün/rot auf der Taste.
- **Pulse im Headless-Snapshot:** `--snap … --at T` zeigt den Puls nicht (die Haltezeit läuft offenbar nicht in virtueller Zeit), die Test-`Runtime` schon (`frame(1/60)`: 0,52 → 1,0 → abklingend). Farben prüfen: kurz `set(1.0)` statt `pulse`, rendern, zurück.
- **`El::disabled(true)`**: ausgegraut für Bedienhilfen und Tests (`ElementInfo.disabled`), ohne `on_press` ist es auch nicht klickbar. Die Optik (z. B. `.opacity(0.6)`) macht man selbst. `help(…)` bleibt als Tooltip.
- **Natives Popup-Menü:** `tx.popup_menu(PopupMenu::new().item(PopupItem::new(id, titel).checked(b).enabled(b)).separator(), "anker-key", |s, picked: Option<&str>, tx| …)`; der Anker ist der Key des Elements, unter dem es aufgeht. Tests: nach dem Klick `rt.popup_menu()` (→ `PopupMenu`, `find(id)`, `is_checked()`, `is_enabled()`), `rt.resolve_popup(Some(id))` bzw. `None` zum Schließen.
- **Flex:** Elemente schrumpfen ohne `.shrink()` nicht. `.shrink()` + `min_w(0)` an einem Chip mit Icon lässt ihn bis auf 0 zusammenfallen (Icon verschwand unter dem Nachbarn) – nur dort setzen, wo ein Text kürzen soll.
- **`thread::park_timeout`** statt `sleep` im Display-Clock-Thread: Ein Anschlag (midir-Callback) weckt ihn per `unpark`, die Kontur erscheint ohne bis zu 1 Tick Verzögerung.
- **midir 0.11 (CoreMIDI):** `MidiInput::connect` verbraucht den Client und gibt bei Fehler die Daten nicht zurück; pro Verbindung ein eigener `MidiInput`. `ignore(Ignore::All)` filtert SysEx/Clock/Active Sensing. Neue Geräte meldet CoreMIDI über die Run-Loop des Threads, der den ersten Client anlegt: den Scanner im Main-Thread erzeugen, danach in den Watcher-Thread schieben (`MidiInput` ist `Send`). Note On mit Velocity 0 = Note Off, Running Status kommt vor.
- **CoreMIDI „MIDI support could not be initialized“ beim Start (2026-12-19):** `MidiInput::new` scheiterte in den Prüfläufen von Schritt 12 einmal in ~6 Starts (danach „MIDI aus“ bis zum Neustart). Nachgezählt wie beim leeren Fenster, je 20 Starts abwechselnd, Release + tooling, Test-Song mit SoundFont, ohne Keyboard, nur MB PRO.DX per USB, Inspect-`quit` nach 3 s:

  | Stand | „MIDI aus“ |
  |---|---|
  | `fd1b857` (HEAD nach Phase A) | 0/20 |
  | `fa09bbe` (vor Schritt 4) | 0/20 |

  Nicht reproduziert, also kein Hinweis auf den Umbau; vermutlich ein seltener Zustand des MIDI-Servers (`MIDIClientCreate`). Seitdem versucht die App es erneut (`State::retry_watcher` aus `poll`, also im Main-Thread wie der erste Client: nach 0,5 s, 2 s, 5 s, dann alle 10 s), stderr: „MIDI aus: … (neuer Versuch in N s)“, bei Erfolg „MIDI: an (nach N gescheiterten Versuchen)“.

## SoundFont-Auswahl (Schritt 11a)
- **Popup-Menü ohne Überschriften:** `PopupMenu` kennt nur Einträge und Trenner. Eine Abschnittsüberschrift („Klangquelle“) ist ein deaktivierter Eintrag (`PopupItem::new(id, titel).enabled(false)`).
- **Dialog aus dem Popup-Menü:** Der Callback von `tx.popup_menu(…, |s, picked, tx| …)` bekommt ein `Tx`, damit lässt sich direkt `tx.open_files(FileDialogOptions { … }.filter("SoundFont", &["sf2"]), …)` öffnen.
- **Drop-Ziel für mehrere Arten:** `accepts_extensions(&["mid", "midi", "sf2"])` und in `on_drop_files` nach Endung verteilen. Test: `rt.drop_files(vec![pfad], Some((x, y)))` (Punkt als `Option`).
- **Hintergrundarbeit mit austauschbarer Funktion:** `rune::task::spawn_reply` nimmt eine `FnOnce + Send`; ein Funktionszeiger im State (`fn(&Song, LoadedFont) -> Result<…>`) lässt sich hineinnehmen. So laufen Tests mit Fake-Uhr statt Audiogerät, über denselben Lade-Weg und dasselbe `poll`.
- **Test-Falle:** Jeder `rt.frame()` ruft `poll`, und ein schneller Hintergrund-Job kann im nächsten Frame schon fertig sein. Zustände „lädt gerade“ direkt nach `rt.update(…)` prüfen, ohne Frame dazwischen.

## Externes MIDI-Gerät (Schritt 11b)
- **Popup-Menü mit Untermenü:** `PopupMenu::submenu(titel, PopupMenu)` (auch `submenu_enabled`). Ids müssen über Menü **und** Untermenüs eindeutig sein; die Wahl aus dem Untermenü kommt im selben Callback an wie die anderen. Einen Schieberegler kann ein natives Menü nicht enthalten. Test: `menu.entries()` liefert `PopupEntry::Submenu { title, menu, enabled }`, `menu.find(id)` sucht nur oben (im Untermenü über dessen `PopupMenu::find`).
- **midir-Ausgang:** `MidiOutput::new`, `ports()`, `port_name`, `connect(&port, name)` → `MidiOutputConnection::send(&[u8])`. Der Scan-Client für Hot-Plug der Ausgänge wird wie beim Eingang im Main-Thread angelegt und in den Watcher geschoben.
- **Latenz-Ausgleich, Erfahrungswert:** MB PRO.DX (USB, CoreMIDI) mit 44,1 kHz-Stream: 10–20 ms nach Gehör nicht unterscheidbar, 15 ms vorgeschlagen (Sync-Test, ↑/↓). Die Auflösung nach Gehör liegt also bei ~10 ms; feinere Schritte als 1 ms bringen nichts.
- **rtrb:** `Consumer::peek()` sieht das nächste Element an, ohne es zu nehmen (Sende-Thread: erst senden, wenn seine Zeit gekommen ist).

## Tooltips, Overlays, Tasten (Schritt 14)
- `.help(text)` ist auf macOS ein **nativer AppKit-Tooltip** (nicht gestaltbar, Systemverzögerung). Eigene Tooltips: `.on_hover_change(|s, inside, tx|)` (passiv, kein Trefferziel, feuert auch an `.disabled(true)`-Elementen), `.on_pressing_change(|s, pressing, tx|)` (ebenfalls passiv).
- `Tx` hat keine Uhrzeit: Verzögerungen über `tx.wake_after(dauer)` und die Zeit `t` in `poll`.
- **Overlay-Ebene:** an der Wurzel ein Kind `el().absolute(0,0).w_full().h_full().overlay_target(NAME)`, dann irgendwo `el.portal(NAME, inhalt.anchored(key, Side::Bottom, Align::Start, abstand))`. `anchored` kippt an den Rand und hält 8 pt Abstand zum Fenster. **Das Ziel braucht eine Größe:** Mit einem Ziel ohne Größe bekommt der verankerte Inhalt 0 pt verfügbare Breite, umbrechender Text steht dann ein Wort pro Zeile. Die volle Ebene fängt keine Klicks ab.
- `.shadow(y, blur, color)`, `.border_dash(strich, lücke)` (gestrichelter Rand), `.shrink_by(f)` (Flex-Shrink-Faktor; `.shrink()` = 1): ein Text mit `shrink_by(1000.0)` neben einem mit 1 wird bei Platzmangel zuerst gekürzt.
- `rich(text, vec![Span::new(a, b).bold().color(c)])` für gemischt fetten Text, mit `.wrap()` umbrechend. Ein umbrechender Text in `el()` (Zeile) bricht nicht um, in `col()` schon.
- `.modal(click_outside_schliesst, dismiss)` für Dialoge (Scrim selbst zeichnen).
- `PopupItem` hat keine Unterzeile: Infotext als `.enabled(false)`-Eintrag.
- Tests: `rt.pointer_move(x, y)` für Hover; `ElementInfo` hat `disabled`, `role`, `label`, `text`, aber kein `checked`; deaktivierte Elemente sind nicht `focusable`. Test-Runtimes brauchen `rt.hooks.on_key_capture`/`rt.on_key` gesetzt, sonst kommen Tasten nicht an. `Key::Escape`; `Key` ist `PartialEq`. `MenuItem::invoke` gibt `bool` zurück.
- Inspect-Socket `input`: `{"type":"type","text":"?"}` tippt, `{"type":"key","name":"Escape"}`, `{"type":"tap","key":"<key>"}`, `{"events":[{"type":"move","x":…,"y":…}]}`; so lassen sich Hover und Tasten im echten Fenster ohne System-Ereignisse prüfen.
- Inter zeichnet „…“ wie drei Punkte; das ist kein Kürzen.

## Messen im echten Fenster (Schritt 17)
- **Frame-Zeiten im Fenster:** `rune::App::on_frame_encoded(|f: &rune::FrameEncoded| …)` läuft im UI-Thread nach jedem Frame. Nur `f.outcome() == rune::FrameOutcome::Drawn` zählt; dann `f.update_ms()` (Events, `poll`, View, Layout, Paint) und `f.encode_ms()` (Upload, Prepare, Draw bis Submit, CPU-Wandzeit, nicht GPU). Weitere Felder: `started`, `presents_at`, `refresh_hz`, `input_to_frame`, `cache_counts`. Daneben `on_frame_presented`, `on_frame_drawn(|rt: &Runtime<S>|)`, `on_frame_stage` (Stufen-Grenzen). Laut Doku ändern sie nichts daran, wann und was gezeichnet wird. Quelle: `rune-host/src/app/observability.rs`, `rune-present/src/timing/encoded.rs`. Bei uns nur mit `MYPIANO_PERF` registriert (`src/perf.rs`).
- **Gesperrter Bildschirm:** Das Fenster gilt als verdeckt, Rune zeichnet keine Frames (`Skipped`/`Covered`). Inspect-`action` antwortet dann dauerhaft mit `-32007` „stale tree revision: runtime has uncommitted mutations or queued actions … `pendingChanges: true`“, weil der nächste Frame nie kommt. Messungen im Fenster nur bei entsperrtem Bildschirm (`ioreg -n Root -d1` → `CGSSessionScreenIsLocked`), Display mit `caffeinate -d` wach halten.
- **Inspect-`action` und „pending“:** Auch im entsperrten Fenster kann `action` `-32007 … pendingChanges` liefern (`rt.stale()`, offene Eingaben; `rune-devtools/src/tooling/inspect_socket/semantic.rs`). Während der Wiedergabe häufig (Live-Texte mit Reflow), im Stand bleibt es stehen, bis ein Frame kommt. Abhilfe in `scripts/perf.py`: Play/Pause per Taste (`input` hat keinen Revisions-Zaun), sonst eine Inspect-Mausbewegung schicken (erzwingt einen Frame) und erneut versuchen.
- **Messung Schritt 17, headless** (`--snap --scene playing --at 30 --size 1440x900`, Bohemian, Release + tooling, je 3 Läufe abwechselnd): `4434ae9` Mittel 1,18 ms, p50 1,17, p95 1,23, p99 1,26–1,33; `98390fe` Mittel 1,29 ms, p50 1,28, p95 1,34–1,36, p99 1,39–1,47. 1046 Instanzen, 23 Layout-Knoten bei beiden revs (Schritt 2 meldete 8567; warum, nicht untersucht). Im Fenster: [[performance]].
- **Paint läuft über alle Knoten, nicht nur über sichtbare** (Schritt 17 Teil 2, `98390fe`, Profil mit `sample`): Beim Abspielen geht ein Frame fast ganz in `RuntimeCore::step_motion` → `paint::build` / `keep_*` / `bank::capture_all`; `view` und Layout laufen nicht. Die Zeit wächst mit der Zahl der Knoten im Baum (~0,8 µs pro Knoten und Frame), obwohl nur die sichtbaren Instanzen gezeichnet werden: Der Offscreen-Sprung (`try_skip_offscreen_subtree_active`) prüft jeden Knoten einzeln, der Sammel-Sprung über ganze Reihen (`try_skip_deferred_cull_run`) gilt nur in Scroll-Listen mit Eager-Cull. Die Roll in Abschnitte zu gruppieren hilft daher nicht (gemessen), nur weniger Knoten im Baum. Bei uns: nur der Ausschnitt um die Position ist gemountet (`app::roll_window`). Issue-Entwurf `docs/rune-issue-live-offset-nodes.md` **nicht eingereicht**: [#997](https://github.com/anomalyco/rune/issues/997) („2D virtual windows: canvases … mount only what's in view, without re-running `view`“, geschlossen 2026-11-25) deckt genau diesen Fall ab, Ergebnis ist `El::virtual_items` (nächster Punkt).
- **`El::virtual_items(Rc<dyn VirtualItems>)`** (`rune-el/src/el/items.rs`, in `98390fe` vorhanden, aus [#997](https://github.com/anomalyco/rune/issues/997)): app-gefensterte, geschlüsselte Elemente unter `live_offset`/`live_scale`. Die App liefert `version()` (einmal pro Frame abgefragt, billig halten), `keys()` (der aktuelle Ausschnitt, hinten nach vorn) und `build(key)` (nur für neu eintretende Keys, ohne App-State). Ändert sich nur die Version, nimmt Rune den Remount-Weg: `view` läuft nicht, bleibende Elemente behalten Teilbaum, `NodeId`, Paint-Keep und `Live`-Abos, austretende fallen sofort weg (ein fokussiertes bleibt), eintretende mounten ohne Eingangs-Übergang, auf Wunsch gedrosselt (`mount_budget`, `mount_priority`). Das Element darf keine eigenen Kinder haben, nicht zusammen mit `virtualize`/`virtual_rows`. Bei uns seit Schritt 17 Teil 3 für die Roll genutzt (`ui::roll::RollItems`, [[0003-zeitachse-live-bindings]]). Gelernt dabei:
  - Trait `rune::VirtualItems`, im Prelude nicht enthalten. `build` bekommt nur den Key; was es braucht (Noten, Layout, Uhr), hält die Quelle selbst (`Arc`/Klone). Die Quelle lebt bis zum nächsten `view`, also nichts darin, was sich ohne `view` ändern muss, außer über geteilte Handles (Uhr, `Scrub`).
  - `version()` läuft vor dem Layout desselben Frames: Wechselt der Ausschnitt, sind die neuen Items schon im selben Bild da (im headless Test pro Frame geprüft). Die Version muss nur „anders“ sein, nicht steigen; wir geben den Abschnitt (`i64 as u64`) zurück.
  - Läuft `view` neu, kommt eine neue Quelle; `VirtualItemsState::populate_rebuild` (`rune-runtime/src/runtime/virtual_items/mod.rs`) vergleicht per `Rc::ptr_eq` und baut dann **alle** Items neu (`force_refresh`). Ein Generationszähler in den Keys ist darum unnötig; geänderte Darstellung (Notennamen, Farben) kommt mit dem nächsten `view` von selbst.
  - Im Test findet `rt.find(key)` / `rt.elements()` die Items mit ihren Keys wie normale Kinder.
- **Klick in eine `virtual_items`-Ebene (Schritt 18):** Items ohne Handler fangen keine Zeiger-Ereignisse; ein `.on_drag` am Viewport darüber (`roll`) bekommt den Klick mit `d.x`/`d.y` in Punkten des Viewports, `d.start_x/start_y` für „nicht bewegt“ (eigene Schwelle 4 pt; `Drag::clicks` zählt Mehrfachklicks). Ohne Änderung `tx.live_only()`, sonst baute jeder Klick (auch beim Abspielen) die View neu. Welcher Balken getroffen ist, rechnen wir selbst aus der Geometrie (Position, `KeyLayout`, Maßstab); im Test die Klickstelle ebenfalls aus der Geometrie, nicht aus `rt.elements()` (dort nicht nachgeprüft, ob die `live_offset` der Ebene eingerechnet ist).
- **`RUNE_SPATIAL_NODES=1`** (EG1-PR3, `382ac6e9`, Standard aus): CPU-Spatial-Tree für **Scroll- und Sticky-Bereiche** (content-lokale Koordinaten, reines Scrollen ohne Neuaufbau der Instanzen). Eine `live_offset`-Ebene ist kein Scroll-Bereich: bei uns ohne Wirkung (3,43 statt 3,60 ms, Rauschen).
- **`App::ambient_fps(hz)`:** Obergrenze der Bildrate für Bewegung ohne Eingabe (`rune-host/src/app/pacing.rs`); Maus, Tastatur, Scrollen heben sie für 0,6–2 s auf. Daneben `unfocused_fps(hz)` für sichtbare, aber unfokussierte Fenster. macOS-Energiesparmodus deckelt ohnehin auf 60 Hz. Bei uns 60 Hz für die abspielende Roll (`main.rs`, `PLAYBACK_FPS`). Ein einzelnes Bild wird dabei etwas teurer (gemessen `update` p50 3,6 → 4,3 ms ohne Ausschnitt), in der Summe spart es trotzdem ~11 Punkte CPU.
- **Fester Preis pro Bild:** Auch mit fast leerer Roll (test.mid) kostet die Wiedergabe bei ~90 Bildern/s ~27 % eines Kerns, bei 60 Hz ~21 %: ~1,1 ms `update` plus Präsentieren/Rendern pro Bild in Rune und macOS. Nicht weiter untersucht.
- **Langsame Starts (Schritt 17, nicht untersucht):** Start bis erstes Bild ist zweigeteilt, ~130 ms oder ~700 ms (p95 ~700 ms, Budget 500 ms), mit `4434ae9` und `98390fe` gleich, auch auf dem Startbildschirm ohne Song und SoundFont. Liegt also nicht an unserem Laden, vermutlich am Fenster-/Metal-Startpfad von Rune oder macOS. **Beim nächsten Bump erneut messen** (Zeile „Start bis erstes Bild“ in `scripts/perf.sh --table`); erst untersuchen, wenn es bleibt oder schlimmer wird.
  - **Mit `080b627` (2026-12-23) unverändert** (p95 ~700 ms, gleiche Zweiteilung). Es bleibt; nächster Schritt wäre ein Profil eines langsamen Starts (`RUNE_LAUNCH_*`-Schalter siehe *Rune-Bump `080b627`*).

## Rune-Bump `080b627` (2026-12-23)
Aus `CHANGELOG.md` der rev, was uns betrifft (keine Codeänderung nötig):
- **macOS-Bundle startet in der normalen AppKit-Reihenfolge:** Fenster erst nach `applicationDidFinishLaunching:`, ohne die früheren Hintergrund-Aufwärmschritte (gegen ein dauerhaftes „Programm reagiert nicht“ im Dock unter macOS 27). Gilt nur für `.app`, nicht für `cargo run`. Zurück auf die frühen Pfade zum Messen: `RUNE_LAUNCH_PARALLEL`, `RUNE_WINDOW_BEFORE_LAUNCH`. Bei uns geprüft: Bundle startet mit `--song`, ⌘Q läuft über `on_quit` und speichert.
- Native Win32-Menüleiste für Fenster mit **Standard**-Titelleiste; mit eigener `App::titlebar` (wie bei uns) weiter keine. Unser Menü-Knopf bleibt nötig.
- Neu, für später interessant: `rune::MessageDialog` (native Meldung, auch vor dem Fenster), `El::help_anchor(key)`, `Live::set_with_velocity`, `App::centered`, `rune::scene_hover`/`scene_focus` für Snapshots mit Hover/Fokus.
- `rune-objc`: weiter **kein** `setPreferredIOBufferDuration`.
- **Fallstrick beim Prüfen:** Läuft die App im iPad-Simulator, gibt es auf dem Mac einen zweiten Prozess namens `mypiano`. Die Prüfung „vorderster Prozess heißt `mypiano`“ (CLAUDE.md) ist dann mehrdeutig: Tasten gingen dort an den falschen Prozess. Vorher die Simulator-App beenden (`simctl terminate`) und statt des Namens die PID vergleichen (`unix id of first process whose frontmost is true`).
- **Fallstrick:** `rune bundle` baut nach `target/release/mypiano` **ohne** `rune/tooling` und überschreibt damit eine vorher gebaute Binary mit Inspect-Socket. Danach antwortet der Socket nicht (Skript hängt). Für Inspect-Prüfungen nach einem Bundle neu bauen oder die gesicherte Binary aus `target/perf-bin/` nehmen.
- **Inspect-Socket, Ziehen:** `{"type":"drag","key":"…","dx":…,"dy":…,"dur":0.5}` (auch `"to": key`) zieht ab der Mitte des Elements mit sanftem Verlauf; geht auch im iOS-Simulator (Loop-Griffe).

## Windows (Schritt 19, aus dem Quellcode von `98390fe`, noch nicht auf Windows geprüft)
Plan und Checkliste: [[windows-port]], Entscheidung: [[0023-windows-port]].
- **Titelleiste:** `App::titlebar` ersetzt auf Windows die native Titelleiste. Rune zeichnet Minimieren/Maximieren/Schließen selbst über das rechte Ende der Leiste (je `Titlebar::CAPTION_BUTTON_WIDTH` = 46 pt, wie Electrons `titleBarOverlay`) und meldet sie in `cx.chrome_insets().trailing` (`leading` = 0, `top` = 0). Aero Snap, Snap-Layouts, Fenstermenü (Alt+Leertaste, Rechtsklick auf `.window_drag()`) bleiben. `Titlebar::controls(false)` blendet die Knöpfe aus. Im Test: `rt.set_chrome_insets(ChromeInsets::new(0.0, 138.0, 52.0))`.
- **Natives Menü:** `App::menu_item` hängt mit eigener Titelleiste (und randlos) **keine** Win32-Menüleiste an, damit Runes Rahmen bleibt (Doku an `App::menu_item`). Menü-Funktionen brauchen dort einen eigenen Weg (bei uns: Menü-Knopf mit `Tx::popup_menu`). `rune_kit::native_menu_bar` wäre eine In-Window-Leiste.
- **Tastenkürzel:** In Kürzel-Strings ist `cmd` die **Super-/Win-Taste**, `mod` (bzw. `primary`) ist ⌘ auf macOS und Strg sonst. In `KeyEvent` ist `Mods::cmd` der Primär-Modifier (⌘ bzw. Strg), `Mods::ctrl`/`logo` die physischen Tasten.
- **Dateien öffnen:** `App::on_open_files` wird auf Windows **nie** aufgerufen; Windows startet einen neuen Prozess mit der Datei als Argument. Dafür `rune::single_instance(id)` vor dem Fenster (false → zweiter Prozess, `main` endet) und `App::on_open_args(fn(&mut S, LaunchArgs, &mut Tx))` im ersten (`LaunchArgs { args: Vec<OsString>, cwd }`). Auf macOS ist `single_instance` im Bundle immer true.
- **Schrift:** `AppSpec::families` ist Standard `("Inter", "ui-monospace")` auf allen nativen Plattformen; ohne eigene Angabe zeichnet die App **Inter** (eingebaut), nicht SF Pro bzw. Segoe UI. CSS-Liste möglich (`"Segoe UI, Inter"`), installierte Familien laden beim ersten Gebrauch.
- **`rune bundle` für Windows:** Formate `win-dir`, `win-zip`, `win-setup` (eigener Installer mit Zuordnung), `msix` (nur auf Windows-Host mit `makeappx`). `[package.metadata.rune.bundle]` hat keine Tabelle pro Ziel, also Format/Icon per `--format`/`--icon`. `--icon` nimmt `.ico`, `.png`, `.svg`, `.icns`; `win-dir` kopiert die Datei nur nach `Assets/` (die `.exe` bekommt kein eingebettetes Icon). Ohne Windows prüfbar mit `--bin-path <Platzhalter> --target x86_64-pc-windows-msvc --format win-dir,win-zip`. Signieren nur per Umgebung (`WINDOWS_SIGN_*`), `sign_identity` gilt nur für macOS.
- **Konsole:** Runes Beispiele setzen `#![cfg_attr(windows, windows_subsystem = "windows")]`. Bei uns nur für Release.
- **Prüfen vom Mac aus:** `rustup target add x86_64-pc-windows-msvc`, dann `cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc --target-dir target/win-check -- -D warnings` (prüft ohne Linken; Rune und alle Abhängigkeiten kompilieren dafür).

## iOS/iPadOS (Schritt 20 Teil 1, `98390fe`, Simulator)
Plan und Audit: [[ipad-port]], Entscheidung: [[0024-ipad-port]]. Quellen: `IOS.md` im Rune-Checkout, `crates/rune/src/platform/ios/`.
- **Bauen:** `rustup target add aarch64-apple-ios-sim`; Runes `scripts/ios-app` aus dem Checkout (`~/.cargo/git/checkouts/rune-*/<rev7>/scripts/ios-app`) mit `--manifest-path <unser Cargo.toml> -p my-piano --bin mypiano --target sim --out …`. **`CARGO_TARGET_DIR` setzen**, sonst baut es nach `target/` im Rune-Checkout (das Skript nimmt `$ROOT/target` relativ zu sich). Simulator-Bundles signiert es ad-hoc (`-`), Gerät nur mit `--sign`. Es gibt keine `resources`-Option wie bei `rune bundle`; eigenes Info.plist per `--info-plist` (Standard: Szenen-Manifest mit `RuneIosSceneDelegate`, beide Gerätefamilien, alle Ausrichtungen, keine Dokumenttypen).
- **Xcode:** Zeigt `xcode-select` auf die Command Line Tools, reicht `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer` (kein `sudo xcode-select`). Xcode 27.3 hat **keine Simulator.app** mehr; das Simulator-Fenster zeigt **DeviceHub** (`/Applications/Xcode.app/Contents/Applications/DeviceHub.app`, Bundle-ID `com.apple.dt.Devices`): Gerät mit `simctl boot` starten, dann DeviceHub öffnen, Fenster „<Gerätename> – iPadOS …“. Ohne DeviceHub läuft der Simulator kopflos. `simctl` selbst kann weder drehen noch eine Speicherwarnung auslösen (ob DeviceHub das kann, noch nicht geprüft).
- **Startargumente und Umgebung:** `xcrun simctl launch <udid> <bundle-id> ARG…` reicht Argumente an die App (`rune::extra_args()` sieht sie), Umgebung per `SIMCTL_CHILD_NAME=…`. `--stderr=DATEI` hängt an, nicht überschreiben.
- **Inspect-Socket auf iOS:** TCP-Loopback statt stdin, `RUNE_INSPECT_SOCKET=127.0.0.1:PORT` (nur Debug-Build oder `rune/tooling`/`hot`); der Simulator teilt die Loopback-Schnittstelle mit dem Mac (`nc 127.0.0.1 PORT`). Meldung „rune: iOS inspect socket listening on tcp://…“. Alle Methoden wie am Mac außer **`window.resize`** („not supported on mobile hosts“). `quit` beendet die App nicht (`simctl terminate`). `find` liefert den Text unter `result.match.text`.
- **Was Rune auf iOS tut, ohne dass die App es merkt:** `App::titlebar`, `menu_item`, `min_size` ohne Wirkung; `rune::single_instance` ist immer `true`; `App::on_open_files` kommt nicht, Dateien aus „Öffnen in“ kommen als `file://` über `App::on_open_url` (`scene:openURLContexts:`). `Tx::open_files` zeigt `UIDocumentPickerViewController` (sicherheitsbegrenzter Zugriff, Pfad danach nicht dauerhaft lesbar). Drag-and-drop über `UIDropInteraction` → `on_drop_files`. Hover nur von Trackpad/Maus/Pencil (`UIHoverGestureRecognizer`), Langdruck per `El::on_long_press`, Ränder per `Cx::safe_area()` (`[oben, rechts, unten, links]`) und `Cx::keyboard_inset()`.
- **Lebenszyklus:** `App::on_visibility`, `on_focus`, `on_rest` (auch beim Wechsel in den Hintergrund), `on_memory_warning` (`UIApplicationDidReceiveMemoryWarningNotification`, nach Runes eigenem Aufräumen; Rückgabe = sichtbarer Zustand geändert), `on_quit` (kommt auf iOS selten: Apps werden im Hintergrund ohne Nachricht beendet). Im Hintergrund pausiert Rune den `CADisplayLink`.
- **Log-Zeile** „…implemented application:didReceiveRemoteNotification:fetchCompletionHandler: … add remote-notification to UIBackgroundModes“ kommt von Runes App-Delegate, harmlos.
- **AVAudioSession:** Rune setzt keine Kategorie, cpal 0.18 auch nicht (nur Unterbrechungen/Routenwechsel). `rune-objc` hat sichere Wrapper (`AVAudioSession::shared_instance()`, `set_category_mode_options`, `set_active`, `set_preferred_sample_rate`, `io_buffer_duration`, `output_latency`; Feature `foundation`); die Kategorie-Konstanten sind dort nur `extern static`, ihr Wert ist aber der eigene Name als String (`"AVAudioSessionCategoryPlayback"`), also per `NSString::from_str` ohne `unsafe`. Rune liest `UIBackgroundModes = audio` aus dem Info.plist (`platform/ios/view/bg_task.rs`) für `poll` im Hintergrund.
- **Speicher:** keine öffentliche API für die verfügbare Menge (`os_proc_available_memory`); `platform/memory_pressure` ist intern.
- **cpal auf iOS:** „Default Device, 48000 Hz, 2 Kanäle“ im Simulator, `timestamp().playback` = Callback + IO-Puffer + Ausgabelatenz der Session.

## Touch (Schritt 20 Teil 2, `98390fe`, Test-Runtime und Simulator)
- **Gesten im Test:** `rt.touch(id, rune::TouchPhase::{Started, Moved, Ended}, x, y, rt.core().clock)` und zwischen den Phasen `rt.frame(dt)`; die Schwelle des langen Drucks ist 0,5 s (`set_touch_long_press` ändert sie). Tipp → `on_press`; zwei Tipps kurz nacheinander → **zweimal `on_press` und einmal `on_double_press`** (ein Element mit beidem bekommt beides, der Doppeltipp muss den Effekt der zwei Tipps aushalten). Zustand im Test über `rt.update(|s, _| …)` ändern, nicht `rt.state.x = …`: sonst baut die View beim nächsten Frame nicht neu.
- **Langer Druck:** `on_long_press` feuert an der Schwelle, und `on_pressing_change(false)` kommt **schon dort**, das Loslassen sieht man danach nicht mehr. Für „solange der Finger liegt“ (Tooltip) `on_long_press_drag`: `Phase::Down` an der Schwelle, `Up` beim Loslassen. Ein Element mit `on_drag` und Langdruck bekommt: Drag Down → Drag Up (`cancelled`) → Langdruck. Ein Kind mit eigenem `on_drag` (Loop-Griff auf der Leiste) bekommt das Ziehen exklusiv, `d.x` relativ zum Kind (auch negativ). `on_long_press*` ruft `mark_layer_isolation()`, darum nur auf Touch-Pfaden registrieren (Mac-Snapshots bleiben so bitgleich).
- **Ausgegraut:** `disabled(true)` nimmt auch den langen Druck; den Grund zeigt eine Hülle `el().child(ausgegraut)` mit dem Handler.
- **Popover/Panel:** `El::modal(click_outside, dismiss)` (Fokusfalle, Tipp daneben und Escape rufen `dismiss`, der Tipp geht nicht durch); Popover per `portal(OVERLAY, …)` + `anchored(key, Side::Bottom, Align::End, gap)`.
- **Sicherer Bereich:** `Cx::safe_area()` = `[oben, rechts, unten, links]`; headless/am Mac 0, im Test `Runtime::set_safe_area`, bei uns für Snapshots ein eigener Wert im State (`TouchState::preview_safe_area`).
- **Keine API für „Hardware-Tastatur angeschlossen“:** wir merken uns die erste Taste (`on_key_capture`).
- **`App::on_open_url` auf iOS:** `file://`-URLs aus „Öffnen in…“ kommen durch (`sanitize_incoming_url` lässt jedes Schema durch), Rune ruft aber **kein `startAccessingSecurityScopedResource`**. Mit `LSSupportsOpeningDocumentsInPlace = YES` wäre eine Datei, die die Dateien-App an Ort und Stelle übergibt, deshalb vermutlich nicht lesbar. Entschieden: `NO` (iOS kopiert dann immer nach `Documents/Inbox`); Preis: der App-Ordner erscheint nicht in der Dateien-App. Im Simulator per `xcrun simctl openurl <udid> file:///…/Documents/Inbox/x.mid` geprüft. Wer später „an Ort und Stelle“ will, braucht einen Rune-Issue.
- **`ios-app` am Gerät (Teil 3):** `--target device --release --sign <SHA1> --provisioning-profile <.mobileprovision> --entitlements <plist>` bettet das Profil ein und signiert; Installation per `xcrun devicectl device install app`, Start per `devicectl device process launch --terminate-existing <bundle-id>`. **Eine eigene `--info-plist` wird unverändert übernommen, `--bundle-id` ersetzt dann `CFBundleIdentifier` nicht** – bei abweichender Bundle-ID installiert iOS mit „signed with invalid entitlements“ (0xe8008016) nicht. Daher Kopie mit `plutil -replace CFBundleIdentifier` (`scripts/ios-device.sh`). Dateien in den Container: `devicectl device copy to --domain-type appDataContainer --domain-identifier <bundle-id>`.
- **`rune-objc` AVAudioSession:** `set_category_mode_options`, `set_active` sicher; **kein `setPreferredIOBufferDuration`** (nur `io_buffer_duration` lesen). Kandidat für einen Rune-Issue, falls die Latenz am Gerät stört.
- **Hit-Test-Größe prüfen:** `rt.elements()` mit `role` (`button`, `switch`, `slider`, `radio`, …) und `rect`; `path` (`#0/toolbar/transport/play`) zeigt die Verschachtelung (Eltern-Kind statt Geometrie für Überlappungen).

## Offen / zu erforschen
- [x] Leeres Fenster nach `trigger_macos_launch_redraw`: behoben mit Rune `4434ae9` (siehe oben)
- [x] Verspäteter App-Wake in den ersten ~300 ms nach Start (Nebenbefund oben): mit `4434ae9` nicht mehr da (≤ 116 ms, meist < 50 ms)
- [ ] Warum `Live::pulse` im `--snap --at`-Pfad nicht sichtbar wird (Wanduhr?)
- [ ] Ob `App::on_frame_drawn` als Takt für die Display-Clock taugt (statt eigenem Thread)
- [x] Datei-Dialog / Drag-and-drop (`examples/drop-files`), siehe *Spurwahl, Dateien öffnen*
- [x] Tastatureingaben (`KeyEvent`) für Leertaste = Play/Pause
- [ ] Wird `setup` auch headless aufgerufen? Bei uns egal (headless gibt es keinen Thread), aber unklar.
- [x] Woher die ~3,5 ms pro Frame beim Verschieben kommen: Paint läuft über alle Knoten (siehe *Messen im echten Fenster*); nur den Ausschnitt zu mounten senkt sie, Gruppieren nicht
- [ ] Langsame Starts (~700 ms bis zum ersten Bild bei einem Teil der Starts): beim nächsten Bump erneut messen
