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

## Offen / zu erforschen
- [ ] Animation pro Frame (Zeitachse): `App::on_frame_drawn`, `Tx`, `rune::Latest<T>`; Beispiele `odometer`, `live-values`, `video-player`
- [ ] Clipping eines Containers (Noten außerhalb der Roll-Fläche)
- [ ] Datei-Dialog / Drag-and-drop (`examples/drop-files`)
- [ ] Tastatureingaben (`KeyEvent`) für Leertaste = Play/Pause
