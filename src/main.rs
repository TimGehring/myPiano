//! myPiano – Schritt 3: Audio.
//! Lädt einen Song, zeigt alle Noten als fallende Balken über einer Klaviatur passend zum
//! Tonumfang und spielt sie hörbar über eine SoundFont ab, mit Play/Pause (auch Leertaste),
//! Zurück und Tempo-Regler. Der Ton ist die Master-Clock (siehe `audio`).
//!
//! - `cargo run` öffnet das Fenster (Song: `assets/midi/test.mid`, anderer per `--song PFAD`)
//! - `--soundfont PFAD.sf2`, sonst die erste `*.sf2` in
//!   `~/Library/Application Support/myPiano/soundfonts/`. Geladen wird im Hintergrund („Lädt
//!   Klänge…“), bis dahin und ohne SoundFont läuft die App stumm mit der Wanduhr
//! - `--sync-test`: Klick-Spur (ein Klick pro Sekunde) statt Song, druckt Puffer und Latenz
//! - `cargo run -- --snap target/roll.png --scene later` rendert headless (ohne Audio)

#![forbid(unsafe_code)]

mod audio;
mod display_clock;
mod keys;
mod playback;
mod song;
mod ui;

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rune::{AppSpec, Key, KeyEvent, Tx, Waker};

use display_clock::{DisplayClock, LiveTargets, Timeline};
use keys::KeyRange;
use playback::{Clock, SwitchClock, VirtualClock, WallClock};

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

/// Hinweis, solange die SoundFont im Hintergrund lädt.
const LOADING_NOTICE: &str = "Lädt Klänge…";

/// Woher die Position kommt.
enum Driver {
    /// Fenster: Display-Clock-Thread. Die Uhr startet als Wanduhr und wechselt zur
    /// `AudioClock`, sobald die SoundFont geladen ist.
    Threaded {
        display: Option<DisplayClock>,
        switch: Arc<SwitchClock>,
    },
    /// Headless und Tests: Zeit kommt aus Runes `poll`, nie Audio.
    Virtual(Arc<VirtualClock>),
}

/// Ergebnis des Hintergrund-Ladens: laufende Audio-Ausgabe oder lesbarer Grund.
type AudioResult = Result<audio::AudioOutput, String>;

pub struct State {
    pub song: Arc<song::Song>,
    pub notes: Arc<Vec<RollNote>>,
    pub timeline: Arc<Timeline>,
    pub clock: Arc<dyn Clock>,
    driver: Driver,
    pub live: LiveTargets,
    pub show_note_names: bool,
    pub speed_pct: f32,
    /// Hinweis, wenn (noch) kein Ton läuft: „Lädt Klänge…“ oder der Grund.
    pub audio_notice: Option<String>,
    /// Läuft gerade: SoundFont laden und Stream starten (`rune::task::spawn_reply`).
    audio_load: Option<rune::task::Reply<AudioResult>>,
    /// `--sync-test`: Messwerte drucken, sobald der Ton läuft.
    sync_test: bool,
    /// Zählt `view()`-Aufrufe (Test: keine Rebuilds während der Wiedergabe).
    pub view_builds: Cell<u32>,
}

impl State {
    /// `headless`: virtuelle Uhr ohne Ton. Sonst Wanduhr, bis [`State::install_audio`] die
    /// Audio-Uhr bringt.
    fn new(song: song::Song, headless: bool) -> State {
        let song = Arc::new(song);
        let range = KeyRange::for_notes(song.notes.iter().map(|n| n.midi));
        let timeline = Arc::new(Timeline::new(&song, range, PX_PER_SECOND));
        let (clock, driver, audio_notice): (Arc<dyn Clock>, Driver, _) = if headless {
            let clock = Arc::new(VirtualClock::new());
            (clock.clone(), Driver::Virtual(clock), None)
        } else {
            let switch = Arc::new(SwitchClock::new(Arc::new(WallClock::new())));
            let driver = Driver::Threaded {
                display: None,
                switch: switch.clone(),
            };
            (switch, driver, Some(LOADING_NOTICE.to_string()))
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
            song,
            notes: Arc::new(notes),
            live: LiveTargets::new(&timeline),
            timeline,
            clock,
            driver,
            show_note_names: true,
            speed_pct: 100.0,
            audio_notice,
            audio_load: None,
            sync_test: false,
            view_builds: Cell::new(0),
        };
        s.clock_changed();
        s
    }

    /// Nach jeder Änderung an der Clock: Live-Werte nachziehen.
    fn clock_changed(&self) {
        match &self.driver {
            Driver::Threaded {
                display: Some(display),
                ..
            } => display.wake(),
            Driver::Threaded { display: None, .. } | Driver::Virtual(_) => self.show_now(),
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

    /// Startet das Laden der SoundFont im Hintergrund (nur im Fenster, nur einmal). `wake`
    /// erzwingt einen Frame, wenn es fertig ist; dann holt `poll` das Ergebnis ab.
    fn start_audio_loading(&mut self, wake: Option<Waker>) {
        if !matches!(self.driver, Driver::Threaded { .. }) || self.audio_load.is_some() {
            return;
        }
        let song = self.song.clone();
        let cli = arg_value("--soundfont").map(PathBuf::from);
        match rune::task::spawn_reply("soundfont", wake, move || load_audio(&song, cli)) {
            Ok(reply) => self.audio_load = Some(reply),
            Err(e) => self.install_clock(Err(format!("Laden nicht gestartet: {e}"))),
        }
    }

    /// Holt ein fertiges Hintergrund-Ergebnis ab. `true`, wenn sich etwas geändert hat.
    fn poll_audio_loading(&mut self) -> bool {
        let Some(result) = self.audio_load.as_mut().and_then(|r| r.take()) else {
            return false;
        };
        self.audio_load = None;
        let result = result.unwrap_or_else(|e| Err(format!("Laden abgebrochen ({e:?})")));
        self.install_audio(result);
        true
    }

    fn install_audio(&mut self, result: AudioResult) {
        let clock = result.map(|output| {
            eprintln!("Audio: {}", output.description);
            if self.sync_test {
                spawn_sync_report(output.clock.clone());
            }
            output.clock as Arc<dyn Clock>
        });
        self.install_clock(clock);
    }

    /// Ton da: auf die Audio-Uhr umschalten (an der aktuellen Position, Play/Pause und Tempo
    /// bleiben). Kein Ton: stumm weiter mit der Wanduhr, Grund als Hinweis.
    fn install_clock(&mut self, clock: Result<Arc<dyn Clock>, String>) {
        match clock {
            Ok(clock) => {
                if let Driver::Threaded { switch, .. } = &self.driver {
                    switch.switch_to(clock);
                }
                self.audio_notice = None;
            }
            Err(reason) => {
                eprintln!("Audio aus: {reason}");
                self.audio_notice = Some(format!(
                    "Ohne Ton: {reason}. SoundFont per --soundfont PFAD angeben."
                ));
            }
        }
        self.clock_changed();
    }
}

/// Wert eines eigenen Arguments (`--name WERT`), Runes eigene Flags sind schon heraus.
fn arg_value(name: &str) -> Option<String> {
    let args = rune::extra_args();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn has_flag(name: &str) -> bool {
    rune::extra_args().iter().any(|a| a == name)
}

fn song_path() -> String {
    arg_value("--song").unwrap_or_else(|| DEFAULT_SONG.to_string())
}

/// Läuft im Hintergrund: SoundFont suchen und laden, Stream starten. Jeder Fehler wird ein
/// lesbarer Grund, nie ein Panic.
fn load_audio(song: &song::Song, cli: Option<PathBuf>) -> AudioResult {
    let path = audio::find_soundfont(cli.as_deref(), audio::soundfont_dir().as_deref())?;
    audio::start(song, &path)
}

/// `--sync-test`: druckt jede Sekunde Puffergröße und Latenz, damit sie sich neben dem Hören
/// (Klick vs. Aufleuchten der Taste) ablesen lassen.
fn spawn_sync_report(clock: Arc<audio::AudioClock>) {
    let spawned = std::thread::Builder::new()
        .name("sync-report".into())
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let p = clock.stats();
                if p.callbacks == 0 {
                    eprintln!("Sync-Test: Stream liefert noch keine Callbacks");
                    continue;
                }
                eprintln!(
                    "Sync-Test: Puffer {} Frames, Latenz (playback − callback) {:.1} ms, \
                     Position {:.3} s, {} Callbacks",
                    p.buffer_frames,
                    p.latency_s * 1000.0,
                    clock.position(),
                    p.callbacks,
                );
            }
        });
    if let Err(e) = spawned {
        eprintln!("Sync-Test: Bericht-Thread nicht gestartet: {e}");
    }
}

fn load_song(path: &str) -> song::Song {
    match song::Song::load(path) {
        Ok(song) => {
            eprint!("{path}: {}", song.track_summary());
            song
        }
        Err(e) => {
            eprintln!("{path}: {e}");
            song::Song::empty()
        }
    }
}

fn initial_state() -> State {
    let sync_test = has_flag("--sync-test");
    let song = if sync_test {
        song::Song::click_track(600)
    } else {
        load_song(&song_path())
    };
    // Headless (Snapshots, Traces) nie Audio: deterministisch und ohne Soundkarte.
    let mut s = State::new(song, rune::is_headless());
    s.sync_test = sync_test;
    s
}

/// Fenster: Display-Clock-Thread starten und die SoundFont im Hintergrund laden. Headless
/// treibt `poll` die virtuelle Uhr.
fn setup(s: &mut State, wake: Waker) {
    if let Driver::Threaded {
        display: display @ None,
        ..
    } = &mut s.driver
    {
        *display = Some(DisplayClock::spawn(
            s.clock.clone(),
            s.timeline.clone(),
            s.live.clone(),
            wake.clone(),
        ));
    }
    s.start_audio_loading(Some(wake));
}

/// Fenster: holt das Ergebnis des SoundFont-Ladens ab (der Waker hat einen Frame erzwungen) und
/// baut dann die View neu (Hinweis weg). Headless (Snapshots, Traces, Tests): virtuelle Zeit
/// `t` auf die Uhr geben; `true` nur, wenn die Wiedergabe am Songende angehalten hat.
fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    if s.poll_audio_loading() {
        return true;
    }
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
            // Wie ohne SoundFont (headless gibt es nie Audio, nur der Hinweis ist zu sehen).
            ("no-audio", |s| {
                s.audio_notice = Some(
                    "Ohne Ton: keine SoundFont (*.sf2) in ~/Library/Application Support/\
                     myPiano/soundfonts. SoundFont per --soundfont PFAD angeben."
                        .into(),
                );
                s.seek(2.0)
            }),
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
        State::new(load_song(DEFAULT_SONG), true)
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

    fn window_runtime() -> Runtime<State> {
        let state = State::new(load_song(DEFAULT_SONG), false);
        let mut rt = Runtime::new(state, ui::view, (960.0, 700.0), Env::new(true, 1.0));
        rt.poll = Some(poll);
        rt.frame(0.0);
        rt
    }

    fn notice(rt: &Runtime<State>) -> Option<String> {
        rt.find("audio-notice")?;
        rt.state.audio_notice.clone()
    }

    /// Bis die SoundFont geladen ist: Wanduhr und „Lädt Klänge…“. Fehlt sie: stumm weiter,
    /// Grund als Hinweis.
    #[test]
    fn missing_audio_shows_a_notice_and_still_plays() {
        let mut rt = window_runtime();
        assert_eq!(notice(&rt).as_deref(), Some(LOADING_NOTICE));
        rt.state.toggle_play();
        rt.state
            .install_clock(Err("keine SoundFont (*.sf2) in /x".into()));
        rt.frame(0.0);
        let text = notice(&rt).expect("Hinweis sichtbar");
        assert!(text.starts_with("Ohne Ton: keine SoundFont"), "{text}");
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(rt.state.clock.is_playing());
        assert!(rt.state.clock.position() > 0.0);

        let rt = runtime();
        assert!(rt.find("audio-notice").is_none(), "headless: kein Hinweis");
    }

    /// Ist der Ton geladen, übernimmt die Audio-Uhr an derselben Stelle, und der Hinweis geht.
    #[test]
    fn loaded_audio_takes_over_without_a_jump() {
        let mut rt = window_runtime();
        rt.state.set_speed_pct(50.0);
        rt.state.toggle_play();
        std::thread::sleep(std::time::Duration::from_millis(40));
        let audio = Arc::new(VirtualClock::new());
        let before = rt.state.clock.position();
        rt.state.install_clock(Ok(audio.clone()));
        let after = rt.state.clock.position();
        assert!(
            after >= before && after - before < 0.01,
            "{before} → {after}"
        );
        assert!(audio.is_playing(), "läuft auf der Audio-Uhr weiter");
        assert_eq!(audio.speed(), 0.5);
        rt.frame(0.0);
        assert_eq!(notice(&rt), None);
    }

    /// Echtes Laden im Hintergrund: Ohne SoundFont kommt das Ergebnis über `poll` an.
    #[test]
    fn background_loading_reports_back_through_poll() {
        let mut rt = window_runtime();
        rt.state.start_audio_loading(None);
        assert!(rt.state.audio_load.is_some());
        let mut done = false;
        for _ in 0..200 {
            rt.frame(0.01);
            if rt.state.audio_load.is_none() {
                done = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(done, "Laden kam nicht zurück");
        // Mit SoundFont auf diesem Rechner gibt es Ton, sonst den Grund.
        let notice = rt.state.audio_notice.clone();
        assert!(
            notice.is_none() || notice.as_deref().is_some_and(|n| n.starts_with("Ohne Ton")),
            "{notice:?}"
        );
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
