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

## Offen / zu erforschen
- [ ] Ob `App::on_frame_drawn` als Takt für die Display-Clock taugt (statt eigenem Thread)
- [ ] Datei-Dialog / Drag-and-drop (`examples/drop-files`)
- [ ] Tastatureingaben (`KeyEvent`) für Leertaste = Play/Pause
