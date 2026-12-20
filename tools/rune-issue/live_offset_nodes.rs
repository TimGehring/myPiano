//! Minimalbeispiel für einen Rune-Issue (`docs/rune-issue-live-offset-nodes.md`, nicht
//! abgeschickt): Eine hohe Ebene mit `live_offset` in einem geclippten Viewport, darin N
//! gleiche Rechtecke untereinander. Sichtbar sind immer ~30. Pro Frame ändert sich nur der
//! Live-Offset (wie eine Falling-Notes-Roll beim Abspielen); `view` läuft nicht neu.
//!
//! Gemessen wird die CPU-Zeit von `Runtime::frame` (headless) über N:
//!
//! ```sh
//! cargo run --release --example live-offset-nodes
//! cargo run --release --example live-offset-nodes -- 8000   # nur N = 8000, lange (Profil)
//! ```

#![forbid(unsafe_code)]

use rune::{Color, Cx, El, Env, Live, Runtime, el};

const W: f32 = 800.0;
const H: f32 = 600.0;
/// Abstand der Rechtecke (pt): bei 600 pt Viewport sind ~30 sichtbar.
const ROW: f32 = 20.0;
/// Geschwindigkeit der Ebene (pt/s), wie die Roll in myPiano.
const SPEED: f32 = 110.0;
const FRAMES: usize = 480;
/// Mit Argument N (`-- 8000`): nur dieses N, 20 000 Frames lang (zum Profilen).
const PROFILE_FRAMES: usize = 20_000;

struct State {
    n: usize,
    offset: Live<[f32; 2]>,
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let layer_h = s.n as f32 * ROW + H;
    let mut layer = el()
        .size(W, layer_h)
        .absolute(0.0, H - layer_h)
        .live_offset(&s.offset);
    for i in 0..s.n {
        let x = (i % 20) as f32 * 40.0;
        let y = layer_h - (i + 1) as f32 * ROW;
        layer = layer.child(
            el().size(30.0, ROW - 6.0)
                .absolute(x, y)
                .radius(3.0)
                .fill(Color {
                    r: 0.3,
                    g: 0.6,
                    b: 0.9,
                    a: 1.0,
                }),
        );
    }
    el().size(W, H)
        .clip_soft(0.0)
        .fill(Color {
            r: 0.05,
            g: 0.05,
            b: 0.06,
            a: 1.0,
        })
        .child(layer)
}

/// p50 / p95 der Frame-Zeit (µs) bei `n` Rechtecken.
fn measure(n: usize, frames: usize) -> (f64, f64) {
    let state = State {
        n,
        offset: Live::new([0.0, 0.0]),
    };
    let offset = state.offset.clone();
    let mut rt = Runtime::new(state, view, (W, H), Env::new(true, 2.0));
    rt.frame(0.0);
    // Aufwärmen: Caches füllen.
    for i in 0..60 {
        offset.set([0.0, i as f32 / 120.0 * SPEED]);
        rt.frame(1.0 / 120.0);
    }
    let mut times = Vec::with_capacity(frames);
    for i in 60..60 + frames {
        offset.set([0.0, i as f32 / 120.0 * SPEED]);
        let start = rune::time::now();
        rt.frame(1.0 / 120.0);
        times.push(start.elapsed().as_secs_f64() * 1e6);
    }
    times.sort_unstable_by(f64::total_cmp);
    (times[frames / 2], times[frames * 95 / 100])
}

fn main() {
    if let Some(n) = std::env::args().nth(1).and_then(|a| a.parse().ok()) {
        let (p50, p95) = measure(n, PROFILE_FRAMES);
        println!("N {n}: p50 {p50:.0} µs, p95 {p95:.0} µs");
        return;
    }
    println!("| N Rechtecke | Frame p50 (µs) | Frame p95 (µs) |");
    println!("|---|---|---|");
    for n in [0, 250, 500, 1000, 2000, 4000, 8000] {
        let (p50, p95) = measure(n, FRAMES);
        println!("| {n} | {p50:.0} | {p95:.0} |");
    }
}
