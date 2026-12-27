//! Leeres Rune-Fenster (wie examples/hello, ohne Inhalt außer Hintergrund). Gibt nach dem ersten
//! Bild Runes Startmarken als eine JSON-Zeile aus (ms seit Prozessstart) und beendet sich.
#![forbid(unsafe_code)]
use rune::{AppSpec, Cx, El, col};

#[derive(Default)]
struct State;

fn view(_: &State, _: &mut Cx<State>) -> El {
    col().w_full().h_full().fill(rune::tok::theme(true).bg)
}

fn main() {
    let age0 = rune::process_age().unwrap_or_default();
    let t0 = std::time::Instant::now();
    rune::marks::record_spans();
    let app = rune::App::new(AppSpec::<State>::new("Probe", (1280.0, 800.0), State::default, view))
        .on_ready(move |_| {
            std::thread::spawn(move || {
                // Warten, bis das Bild wirklich angezeigt ist (frame.first.on_display).
                std::thread::sleep(std::time::Duration::from_millis(400));
                let base = age0.as_secs_f64() * 1000.0;
                let marks: Vec<String> = rune::marks::marks()
                    .iter()
                    .map(|(n, at)| {
                        let ms = base + at.saturating_duration_since(t0.into()).as_secs_f64() * 1000.0;
                        format!("\"{n}\":{ms:.1}")
                    })
                    .collect();
                println!("{{\"pre_main\":{:.1},{}}}", base, marks.join(","));
                std::process::exit(0);
            });
        });
    app.run();
}
