//! myPiano – Schritt 2: Zeitachse.
//! Lädt einen Song, zeigt alle Noten als fallende Balken über einer Klaviatur passend zum
//! Tonumfang und spielt sie mit Play/Pause (auch Leertaste), Zurück und Tempo-Regler ab.
//!
//! - `cargo run` öffnet das Fenster (Song: `assets/midi/test.mid`, anderer per `--song PFAD`)
//! - `cargo run -- --snap target/roll.png --scene later` rendert headless

#![forbid(unsafe_code)]

mod display_clock;
mod keys;
mod playback;
mod song;
mod ui;

use std::cell::Cell;
use std::sync::Arc;

use rune::{AppSpec, Key, KeyEvent, Tx, Waker};

use display_clock::{DisplayClock, LiveTargets, Timeline};
use keys::KeyRange;
use playback::{Clock, VirtualClock, WallClock};

/// Vertikaler Maßstab der Notenrolle.
const PX_PER_SECOND: f32 = 110.0;

/// Standard-Song, bis es einen Dateidialog gibt. Anderer Song: `--song PFAD`.
const DEFAULT_SONG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test.mid");

/// A note as the roll draws it (song seconds as `f32`).
pub struct RollNote {
    pub midi: u8,
    pub start: f32,
    pub duration: f32,
    pub track: usize,
}

/// Woher die Position kommt: echte Uhr mit Display-Clock-Thread, oder virtuelle Zeit aus `poll`.
enum Driver {
    Wall(Option<DisplayClock>),
    Virtual(Arc<VirtualClock>),
}

pub struct State {
    pub notes: Arc<Vec<RollNote>>,
    pub timeline: Arc<Timeline>,
    pub clock: Arc<dyn Clock>,
    driver: Driver,
    pub live: LiveTargets,
    pub show_note_names: bool,
    pub speed_pct: f32,
    /// Zählt `view()`-Aufrufe (Test: keine Rebuilds während der Wiedergabe).
    pub view_builds: Cell<u32>,
}

impl State {
    fn new(song: &song::Song, headless: bool) -> State {
        let range = KeyRange::for_notes(song.notes.iter().map(|n| n.midi));
        let timeline = Arc::new(Timeline::new(song, range, PX_PER_SECOND));
        let (clock, driver): (Arc<dyn Clock>, Driver) = if headless {
            let clock = Arc::new(VirtualClock::new());
            (clock.clone(), Driver::Virtual(clock))
        } else {
            (Arc::new(WallClock::new()), Driver::Wall(None))
        };
        // Nur, was jenseits von A0–C8 liegt, hat keine Taste (z. B. 1 von 5925 Noten in
        // Bohemian Rhapsody); alles andere liegt im Bereich, weil er aus den Noten folgt.
        let beyond = song
            .notes
            .iter()
            .filter(|n| !range.contains(n.midi))
            .count();
        if beyond > 0 {
            eprintln!("{beyond} Noten außerhalb von A0–C8 nicht darstellbar");
        }
        let notes = song
            .notes
            .iter()
            .filter(|n| range.contains(n.midi))
            .map(|n| RollNote {
                midi: n.midi,
                start: n.start_s as f32,
                duration: n.duration_s as f32,
                track: n.track,
            })
            .collect();
        let s = State {
            notes: Arc::new(notes),
            live: LiveTargets::new(&timeline),
            timeline,
            clock,
            driver,
            show_note_names: true,
            speed_pct: 100.0,
            view_builds: Cell::new(0),
        };
        s.clock_changed();
        s
    }

    /// Nach jeder Änderung an der Clock: Live-Werte nachziehen.
    fn clock_changed(&self) {
        match &self.driver {
            Driver::Wall(Some(display)) => display.wake(),
            Driver::Wall(None) | Driver::Virtual(_) => self.show_now(),
        }
    }

    /// Setzt die Live-Werte direkt für die aktuelle Position (ohne Thread).
    fn show_now(&self) {
        let frame = self.timeline.frame(self.clock.position());
        self.live.show(&frame, &mut None);
    }

    pub fn toggle_play(&mut self) {
        if !self.clock.is_playing() && self.clock.position() >= self.timeline.duration_s {
            self.clock.seek(0.0); // am Ende: von vorn
        }
        self.clock.toggle();
        self.clock_changed();
    }

    pub fn rewind(&mut self) {
        self.clock.seek(0.0);
        self.clock_changed();
    }

    pub fn seek(&mut self, pos_s: f64) {
        self.clock.seek(pos_s);
        self.clock_changed();
    }

    pub fn set_speed_pct(&mut self, pct: f32) {
        self.speed_pct = pct.clamp(25.0, 100.0);
        self.clock.set_speed(f64::from(self.speed_pct) / 100.0);
        self.clock_changed();
    }
}

fn song_path() -> String {
    let args = rune::extra_args();
    args.iter()
        .position(|a| a == "--song")
        .and_then(|i| args.get(i + 1).cloned())
        .unwrap_or_else(|| DEFAULT_SONG.to_string())
}

fn load_song(path: &str) -> song::Song {
    match song::Song::load(path) {
        Ok(song) => {
            eprint!("{path}: {}", song.track_summary());
            song
        }
        Err(e) => {
            eprintln!("{path}: {e}");
            song::Song {
                tracks: Vec::new(),
                notes: Vec::new(),
                duration_s: 0.0,
            }
        }
    }
}

fn initial_state() -> State {
    State::new(&load_song(&song_path()), rune::is_headless())
}

/// Fenster: Display-Clock-Thread starten. Headless treibt `poll` die virtuelle Uhr.
fn setup(s: &mut State, wake: Waker) {
    if let Driver::Wall(display @ None) = &mut s.driver {
        *display = Some(DisplayClock::spawn(
            s.clock.clone(),
            s.timeline.clone(),
            s.live.clone(),
            wake,
        ));
    }
}

/// Headless (Snapshots, Traces, Tests): virtuelle Zeit `t` auf die Uhr geben. Gibt nur `true`
/// zurück (View neu bauen), wenn die Wiedergabe am Songende angehalten hat.
fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let Driver::Virtual(clock) = &s.driver else {
        return false;
    };
    clock.set_time(t);
    let ended = display_clock::stop_at_end(clock.as_ref(), s.timeline.duration_s);
    s.show_now();
    tx.instant();
    ended
}

/// Fensterweite Tastenbelegung. Läuft als `on_key_capture` VOR dem fokussierten Element:
/// Die Leertaste ist immer Play/Pause, auch wenn ein Button den Fokus hat (sonst würde sie den
/// Button drücken). Ausnahmen: ein Textfeld hat den Fokus (gibt es noch keins) und Tasten-Repeats
/// (gedrückt gehaltene Leertaste soll nicht flackern).
fn on_key_capture(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let plain = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt);
    let space = matches!(&ev.key, Key::Text(t) if t == " ");
    if !(plain && space) || tx.text_focused() {
        return false;
    }
    if !tx.key_repeat() {
        s.toggle_play();
    }
    true
}

fn main() {
    let spec = AppSpec::<State> {
        scenes: &[
            ("later", |s| s.seek(2.0)),
            ("playing", |s| s.toggle_play()),
            ("slow", |s| {
                s.set_speed_pct(50.0);
                s.toggle_play()
            }),
        ],
        setup: Some(setup),
        poll: Some(poll),
        ..AppSpec::new("myPiano", (960.0, 700.0), initial_state, ui::view)
    };
    rune::App::new(spec).on_key_capture(on_key_capture).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn test_state() -> State {
        State::new(&load_song(DEFAULT_SONG), true)
    }

    fn runtime() -> Runtime<State> {
        let mut rt = Runtime::new(test_state(), ui::view, (960.0, 700.0), Env::new(true, 1.0));
        rt.poll = Some(poll);
        rt.hooks.on_key_capture = Some(on_key_capture);
        rt.frame(0.0);
        rt
    }

    #[test]
    fn keyboard_covers_every_note_of_the_song() {
        let s = test_state();
        assert!(s.notes.iter().all(|n| s.timeline.range.contains(n.midi)));
        // test.mid: Bass unterhalb von C4 und C6 oberhalb von H5 sind jetzt dabei.
        assert!(s.timeline.range.first < 60 && s.timeline.range.last > 83);
    }

    #[test]
    fn playback_does_not_rebuild_the_view() {
        let mut rt = runtime();
        rt.state.toggle_play();
        rt.frame(1.0 / 120.0);
        let builds = rt.state.view_builds.get();
        for _ in 0..240 {
            rt.frame(1.0 / 120.0);
        }
        assert_eq!(
            rt.state.view_builds.get(),
            builds,
            "view ran during playback"
        );
        let pos = rt.state.clock.position();
        assert!((pos - 2.0).abs() < 0.05, "position {pos}");
        assert!(rt.state.live.roll_offset.get()[1] > 200.0);
    }

    #[test]
    fn speed_slows_down_the_position() {
        let mut rt = runtime();
        rt.state.set_speed_pct(50.0);
        rt.state.toggle_play();
        for _ in 0..240 {
            rt.frame(1.0 / 120.0);
        }
        let pos = rt.state.clock.position();
        assert!((pos - 1.0).abs() < 0.05, "position {pos}");
    }

    fn space() -> KeyEvent {
        KeyEvent {
            key: Key::Text(" ".into()),
            mods: Default::default(),
        }
    }

    fn click(rt: &mut Runtime<State>, key: &str) {
        let r = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("no element {key}"))
            .rect;
        let (x, y) = (r[0] + r[2] * 0.5, r[1] + r[3] * 0.5);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
    }

    fn focused(rt: &Runtime<State>) -> Option<String> {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
    }

    #[test]
    fn space_toggles_play_and_rewind_returns_to_start() {
        let mut rt = runtime();
        rt.key(space());
        rt.frame(0.0);
        assert!(rt.state.clock.is_playing());
        rt.state.seek(3.0);
        rt.state.rewind();
        assert_eq!(rt.state.clock.position(), 0.0);
    }

    /// Hat ein Button den Fokus, würde Rune die Leertaste an ihn geben. `on_key_capture` fängt
    /// sie vorher ab: Play/Pause schaltet, der Button wird nicht gedrückt.
    #[test]
    fn space_plays_even_when_a_button_has_focus() {
        let mut rt = runtime();
        click(&mut rt, "names"); // fokussiert den Button und schaltet die Namen aus
        assert_eq!(focused(&rt).as_deref(), Some("names"));
        assert!(!rt.state.show_note_names);

        rt.key(space());
        rt.frame(0.0);
        assert!(rt.state.clock.is_playing(), "space started playback");
        assert!(
            !rt.state.show_note_names,
            "space did not press the focused button"
        );

        rt.key(space());
        rt.frame(0.0);
        assert!(!rt.state.clock.is_playing());
        assert_eq!(focused(&rt).as_deref(), Some("names"), "focus stays");
    }

    #[test]
    fn speed_is_clamped_to_25_to_100_percent() {
        let mut s = test_state();
        s.set_speed_pct(10.0);
        assert_eq!(s.clock.speed(), 0.25);
        s.set_speed_pct(150.0);
        assert_eq!(s.clock.speed(), 1.0);
    }
}
