//! App-Tests über `rune::Runtime`, ein Untermodul pro Thema; gemeinsame Helfer hier.

use super::*;

use crate::ui;

use rune::{Env, Runtime};

mod aids;
mod basics;
mod device_out;
mod dynamics;
mod explain;
mod fonts;
mod hand_sections;
mod hands;
mod keyboard;
mod language;
mod loudness;
mod persist;
mod polish;
mod progress_loop;
mod touch;
mod windows;

const FORMAT0_SONG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test-format0.mid");

const WIDE: (f32, f32) = (1440.0, 900.0);

const NARROW: (f32, f32) = (960.0, 640.0);

fn test_state() -> State {
    State::new(load_song(DEFAULT_SONG), "test".into(), true)
}

fn runtime() -> Runtime<State> {
    // Breit (Artboard „Hauptfenster breit“): Seitenleiste offen.
    let mut rt = Runtime::new(test_state(), ui::view, WIDE, Env::new(true, 1.0));
    rt.poll = Some(poll);
    rt.hooks.on_key_capture = Some(on_key_capture);
    rt.on_key = Some(on_key);
    rt.frame(0.0);
    rt
}

/// Spielt `frames` Frames zu je `dt` und prüft dabei die Regel aus [[0003-zeitachse-live-bindings]]:
/// `view` läuft nie, auch nicht, wenn die Roll ihren Ausschnitt wechselt. In jedem Frame sind
/// genau die Noten gemountet, die der Ausschnitt zur gezeigten Position verlangt (also nie ein
/// Bild ohne Noten). Gibt die Zahl der Ausschnittswechsel zurück.
fn frames_without_rebuild(rt: &mut Runtime<State>, frames: usize, dt: f64) -> u32 {
    let mut changes = 0;
    let mut window = roll_window(rt);
    for i in 0..frames {
        let builds = rt.state.view_builds.get();
        rt.frame(dt);
        assert_eq!(
            rt.state.view_builds.get(),
            builds,
            "view lief in Frame {i} (Position {:.3})",
            rt.state.clock.position()
        );
        let now = roll_window(rt);
        changes += u32::from(now != window);
        window = now;
        assert_mounted_as_the_window_says(rt);
    }
    changes
}

/// Der Ausschnitt der Roll zur gerade gezeigten Position (wie `ui::roll::RollItems`).
fn roll_window(rt: &Runtime<State>) -> RollWindow {
    let s = &rt.state;
    let visible_s = rect(rt, "roll")[3] / s.timeline.px_per_s;
    RollWindow::at(
        s.shown_position(),
        f64::from(visible_s),
        s.active_loop_start(),
    )
}

/// Indizes der gemounteten Items mit Key `{prefix}{i}`.
fn mounted(rt: &Runtime<State>, prefix: &str) -> std::collections::BTreeSet<usize> {
    rt.elements()
        .into_iter()
        .filter_map(|e| e.key?.strip_prefix(prefix)?.parse().ok())
        .collect()
}

/// Genau die Noten im Baum, die der Ausschnitt zur gezeigten Position mountet.
fn assert_mounted_as_the_window_says(rt: &Runtime<State>) {
    let window = roll_window(rt);
    // Die Klaviatur enthält mindestens `timeline.range` (siehe `KeyLayout::fit_zoomed`).
    let range = rt.state.timeline.range;
    let wanted: std::collections::BTreeSet<usize> = rt
        .state
        .notes
        .iter()
        .enumerate()
        .filter(|(_, n)| {
            range.contains(n.midi)
                && window.mounts(f64::from(n.start), f64::from(n.start + n.duration))
        })
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        mounted(rt, "note-"),
        wanted,
        "Ausschnitt {window:?} bei {:.3} s",
        rt.state.shown_position()
    );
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

fn window_runtime() -> Runtime<State> {
    let mut state = State::new(load_song(DEFAULT_SONG), "test".into(), false);
    // Wie nach `setup` (das die Test-Runtime nicht aufruft), ohne Thread.
    state.wake = Some(Arc::new(|| {}));
    let mut rt = Runtime::new(state, ui::view, WIDE, Env::new(true, 1.0));
    rt.poll = Some(poll);
    rt.frame(0.0);
    rt
}

fn notice(rt: &Runtime<State>) -> Option<String> {
    rt.find("audio-notice")?;
    rt.state.audio_notice.clone()
}

/// Eine Uhr wie die Audio-Uhr, die nur mitschreibt, welche Gains ankommen.
struct GainClock {
    inner: VirtualClock,
    gains: std::sync::Mutex<Vec<(usize, f32)>>,
    /// Töne vom Keyboard: (Taste, Velocity, über die App spielen).
    notes: std::sync::Mutex<Vec<(u8, u8, bool)>>,
    /// Haltepedal vom Keyboard: (Wert, über die App spielen).
    sustain: std::sync::Mutex<Vec<(u8, bool)>>,
    /// Latenz-Ausgleich (Sekunden).
    delay: std::sync::Mutex<f64>,
}

impl Clock for GainClock {
    fn position(&self) -> f64 {
        self.inner.position()
    }
    fn is_playing(&self) -> bool {
        self.inner.is_playing()
    }
    fn speed(&self) -> f64 {
        self.inner.speed()
    }
    fn play(&self) {
        self.inner.play()
    }
    fn pause(&self) {
        self.inner.pause()
    }
    fn seek(&self, pos_s: f64) {
        self.inner.seek(pos_s)
    }
    fn set_speed(&self, speed: f64) {
        self.inner.set_speed(speed)
    }
    fn set_voice_gain(&self, voice: usize, gain: f32) {
        self.gains.lock().unwrap().push((voice, gain));
    }
    fn sustain_input(&self, value: u8, sound: bool) {
        self.sustain.lock().unwrap().push((value, sound));
    }
    fn set_loop(&self, span: Option<LoopSpan>) {
        self.inner.set_loop(span)
    }
    fn loop_span(&self) -> Option<LoopSpan> {
        self.inner.loop_span()
    }
    fn is_looping(&self) -> bool {
        self.inner.is_looping()
    }
    fn set_wait(&self, plan: Option<Arc<practice::WaitPlan>>) {
        self.inner.set_wait(plan)
    }
    fn wait_plan(&self) -> Option<Arc<practice::WaitPlan>> {
        self.inner.wait_plan()
    }
    fn note_input(&self, key: u8, velocity: u8, sound: bool) {
        self.notes.lock().unwrap().push((key, velocity, sound));
        self.inner.note_input(key, velocity, sound)
    }
    fn play_counted(&self, count_in: crate::playback::CountIn) {
        self.inner.play_counted(count_in)
    }
    fn loop_passes(&self) -> u64 {
        self.inner.loop_passes()
    }
    fn set_display_delay(&self, delay_s: f64) {
        *self.delay.lock().unwrap() = delay_s;
    }
    fn display_delay(&self) -> f64 {
        *self.delay.lock().unwrap()
    }
}

fn gain_clock() -> Arc<GainClock> {
    Arc::new(GainClock {
        inner: VirtualClock::new(),
        gains: Default::default(),
        notes: Default::default(),
        sustain: Default::default(),
        delay: Default::default(),
    })
}

fn rect(rt: &Runtime<State>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no element {key}"))
        .rect
}

/// Punkt auf der Fortschrittsleiste bei Song-Sekunde `t` (test.mid: 24 s).
fn bar_point(rt: &Runtime<State>, t: f64) -> (f32, f32) {
    let r = rect(rt, "progress");
    let frac = (t / rt.state.timeline.duration_s) as f32;
    (r[0] + r[2] * frac, r[1] + r[3] * 0.5)
}

fn shift(rt: &mut Runtime<State>, on: bool) {
    rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods {
        shift: on,
        ..Default::default()
    }));
}

fn key(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Default::default(),
    });
    rt.frame(0.0);
}

fn letter(rt: &mut Runtime<State>, c: &str) {
    key(rt, Key::Text(c.into()));
}

fn marker_x(rt: &Runtime<State>) -> f32 {
    rt.state.live.progress_offset.get()[0]
}

use crate::test_support::{TempDir, write_test_sf2};

/// Wie `initial_state` im Fenster, aber mit Bibliothek im temp-Verzeichnis und virtueller
/// Uhr (nie die echte `library.json`).
fn runtime_with(dir: &TempDir) -> Runtime<State> {
    let mut s = State::start_screen_state(true);
    let loaded = dir.store().load();
    let notice = loaded.notice.map(|n| (crate::i18n::DE.errors.library)(&n));
    s.attach_library(loaded.library, Some(Box::new(dir.store())), notice);
    let mut rt = Runtime::new(s, ui::view, WIDE, Env::new(true, 1.0));
    rt.poll = Some(poll);
    rt.hooks.on_key_capture = Some(on_key_capture);
    rt.on_key = Some(on_key);
    rt.frame(0.0);
    rt
}

fn copy_song(dir: &TempDir, from: &str, name: &str) -> PathBuf {
    let path = dir.0.join(name);
    std::fs::copy(from, &path).unwrap();
    path
}

/// Änderung wie per Klick: Im Fenster läuft `poll` nach jedem Handler im selben Frame, die
/// Test-Runtime braucht dafür einen Frame ohne Zeitfortschritt.
fn change(rt: &mut Runtime<State>, f: impl FnOnce(&mut State) + Send + 'static) {
    rt.update(move |s, _| f(s));
    rt.frame(0.0);
}

fn open(rt: &mut Runtime<State>, path: &Path) {
    let path = path.to_path_buf();
    change(rt, move |s| s.open_song(&path));
}

/// Beenden (wie `on_quit`) und neu starten.
fn restart(mut rt: Runtime<State>, dir: &TempDir) -> Runtime<State> {
    rt.state.save_now();
    drop(rt);
    runtime_with(dir)
}

fn saved_text(dir: &TempDir) -> String {
    std::fs::read_to_string(dir.store().file()).unwrap()
}

fn flipped(mix: &[VoiceMix]) -> Vec<VoiceMix> {
    mix.iter()
        .map(|m| VoiceMix {
            visible: !m.visible,
            audible: !m.audible,
            ..*m
        })
        .collect()
}

const PIANO: &str = "Test-Piano";

fn element(rt: &Runtime<State>, key: &str) -> rune::ElementInfo {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no element {key}"))
}

/// Wie der Watcher: Gerät angesteckt (Fake-Verbindung im Feed) und gemeldet.
fn plug(rt: &mut Runtime<State>, names: &[&str]) -> input::FakeKeyboard {
    let keyboard = input::FakeKeyboard::plug(&rt.state.input.feed);
    rt.state.input.slot.publish(DeviceStatus {
        names: names.iter().map(|n| n.to_string()).collect(),
        connected: names.first().map(|n| n.to_string()),
        chosen: names.first().map(|n| n.to_string()),
        outputs: Vec::new(),
    });
    rt.frame(0.0);
    keyboard
}

fn unplug(rt: &mut Runtime<State>) {
    rt.state.input.feed.close();
    rt.state.input.slot.publish(DeviceStatus::default());
    rt.frame(0.0);
}

fn first_gate(rt: &Runtime<State>) -> practice::Gate {
    rt.state.timeline.wait_plan().gates[0]
}

fn live_index(rt: &Runtime<State>, key: u8) -> usize {
    rt.state
        .timeline
        .range
        .index(key)
        .expect("Taste im Bereich")
}

/// Uhren, die der Fake-Start für eine SoundFont angelegt hat (Dateiname → Uhr). Namen sind
/// pro Test eindeutig, Tests laufen parallel.
static FAKE_CLOCKS: std::sync::Mutex<Vec<(String, Arc<VirtualClock>)>> =
    std::sync::Mutex::new(Vec::new());

/// Uhr des Fake-Starts: alles an die virtuelle Uhr, dazu die Ausgangs-Gains mitgeschrieben
/// (der erste ist der, mit dem der Stream startete).
struct FontClock {
    inner: Arc<VirtualClock>,
    output: Arc<std::sync::Mutex<Vec<f32>>>,
}

impl Clock for FontClock {
    fn position(&self) -> f64 {
        self.inner.position()
    }
    fn is_playing(&self) -> bool {
        self.inner.is_playing()
    }
    fn speed(&self) -> f64 {
        self.inner.speed()
    }
    fn play(&self) {
        self.inner.play()
    }
    fn pause(&self) {
        self.inner.pause()
    }
    fn seek(&self, pos_s: f64) {
        self.inner.seek(pos_s)
    }
    fn set_speed(&self, speed: f64) {
        self.inner.set_speed(speed)
    }
    fn set_voice_gain(&self, voice: usize, gain: f32) {
        self.inner.set_voice_gain(voice, gain)
    }
    fn set_output_gain(&self, gain: f32) {
        self.output.lock().unwrap().push(gain);
    }
    fn set_loop(&self, span: Option<LoopSpan>) {
        self.inner.set_loop(span)
    }
    fn loop_span(&self) -> Option<LoopSpan> {
        self.inner.loop_span()
    }
    fn is_looping(&self) -> bool {
        self.inner.is_looping()
    }
    fn set_wait(&self, plan: Option<Arc<practice::WaitPlan>>) {
        self.inner.set_wait(plan)
    }
    fn wait_plan(&self) -> Option<Arc<practice::WaitPlan>> {
        self.inner.wait_plan()
    }
    fn note_input(&self, key: u8, velocity: u8, sound: bool) {
        self.inner.note_input(key, velocity, sound)
    }
    fn sustain_input(&self, value: u8, sound: bool) {
        self.inner.sustain_input(value, sound)
    }
    fn play_counted(&self, count_in: crate::playback::CountIn) {
        self.inner.play_counted(count_in)
    }
    fn loop_passes(&self) -> u64 {
        self.inner.loop_passes()
    }
    fn set_display_delay(&self, delay_s: f64) {
        self.inner.set_display_delay(delay_s)
    }
    fn display_delay(&self) -> f64 {
        self.inner.display_delay()
    }
    fn stalled(&self) -> bool {
        self.inner.stalled()
    }
}

/// Ausgangs-Gains je Fake-Stream (Dateiname → Liste, erster = Start-Gain).
type GainLog = Arc<std::sync::Mutex<Vec<f32>>>;

static FAKE_OUTPUT_GAINS: std::sync::Mutex<Vec<(String, GainLog)>> =
    std::sync::Mutex::new(Vec::new());

/// Ausgangs-Gains des letzten Fake-Streams mit dieser SoundFont.
fn fake_output_gains(name: &str) -> Vec<f32> {
    FAKE_OUTPUT_GAINS
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(n, _)| n == name)
        .map(|(_, g)| g.lock().unwrap().clone())
        .unwrap_or_else(|| panic!("kein Stream für {name}"))
}

/// Fake-Messung: Lautheit aus dem Dateinamen („…-m12.sf2“ = −12 LUFS), sonst die Referenz
/// (Ausgleich 0 dB). Zählt die Messungen.
fn fake_meter(font: &soundfont_synth::LoadedFont) -> Result<f64, String> {
    FAKE_MEASURED.lock().unwrap().push(font.name.clone());
    let lufs = font
        .name
        .strip_suffix(".sf2")
        .and_then(|n| n.rsplit_once("-m"))
        .and_then(|(_, n)| n.parse::<f64>().ok())
        .map_or(font_level::REFERENCE_LUFS, |n| -n);
    Ok(lufs)
}

static FAKE_MEASURED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn fake_measured(name: &str) -> usize {
    FAKE_MEASURED
        .lock()
        .unwrap()
        .iter()
        .filter(|n| *n == name)
        .count()
}

/// Wie `start_audio_output`, aber ohne Audiogerät: eine virtuelle Uhr.
fn fake_start(song: &song::Song, font: soundfont_synth::LoadedFont, gain: f32) -> AudioResult {
    let inner = Arc::new(VirtualClock::new());
    FAKE_CLOCKS
        .lock()
        .unwrap()
        .push((font.name.clone(), inner.clone()));
    let output = Arc::new(std::sync::Mutex::new(vec![gain]));
    FAKE_OUTPUT_GAINS
        .lock()
        .unwrap()
        .push((font.name.clone(), output.clone()));
    Ok(AudioReady {
        clock: Arc::new(FontClock { inner, output }),
        missing: soundfonts::missing_instruments(
            &song.voices,
            &font.presets(),
            crate::lang::Lang::German,
        ),
        description: format!("Test, {}", font.name),
        font: Some(font),
        output: None,
        sync: None,
        level: None,
    })
}

/// Fake-MIDI-Ausgänge, die sich öffnen lassen (sonst „nicht gefunden“), und die Uhren der
/// geöffneten.
static FAKE_PORTS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

static FAKE_MIDI: std::sync::Mutex<Vec<(String, Arc<GainClock>)>> =
    std::sync::Mutex::new(Vec::new());

/// Wie `start_midi_output`, aber ohne Gerät: eine mitschreibende Uhr.
fn fake_midi_start(_: &song::Song, port: &str) -> AudioResult {
    if !FAKE_PORTS.lock().unwrap().iter().any(|p| p == port) {
        return Err(format!("MIDI-Ausgang „{port}“ nicht gefunden"));
    }
    let clock = gain_clock();
    FAKE_MIDI
        .lock()
        .unwrap()
        .push((port.to_owned(), clock.clone()));
    Ok(AudioReady {
        clock,
        font: None,
        output: Some(port.to_owned()),
        missing: Vec::new(),
        description: format!("Test, MIDI {port}"),
        sync: None,
        level: None,
    })
}

fn fake_midi_clock(port: &str) -> Arc<GainClock> {
    FAKE_MIDI
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(n, _)| n == port)
        .map(|(_, c)| c.clone())
        .unwrap_or_else(|| panic!("keine MIDI-Uhr für {port}"))
}

fn fake_clock(name: &str) -> Arc<VirtualClock> {
    FAKE_CLOCKS
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|(n, _)| n == name)
        .map(|(_, c)| c.clone())
        .unwrap_or_else(|| panic!("keine Uhr für {name}"))
}

/// Ordner `soundfonts/` in der Test-Bibliothek mit diesen SoundFonts (Name, Presets).
fn font_dir(dir: &TempDir, fonts: &[(&str, &[(u16, u16)])]) -> PathBuf {
    let fonts_dir = dir.0.join("soundfonts");
    std::fs::create_dir_all(&fonts_dir).unwrap();
    for (name, presets) in fonts {
        write_test_sf2(&fonts_dir.join(name), presets);
    }
    fonts_dir
}

/// Wie im Fenster (Wanduhr, Laden im Hintergrund), aber mit Fake-Start und Test-Bibliothek.
fn font_runtime(dir: &TempDir) -> Runtime<State> {
    let mut s = State::start_screen_state(false);
    s.wake = Some(Arc::new(|| {}));
    s.starter = fake_start;
    s.midi_starter = fake_midi_start;
    s.font_meter = fake_meter;
    let loaded = dir.store().load();
    let notice = loaded.notice.map(|n| (crate::i18n::DE.errors.library)(&n));
    s.attach_library(loaded.library, Some(Box::new(dir.store())), notice);
    let mut rt = Runtime::new(s, ui::view, WIDE, Env::new(true, 1.0));
    rt.poll = Some(poll);
    rt.frame(0.0);
    rt
}

/// Bis das Laden im Hintergrund fertig ist.
fn wait_loaded(rt: &mut Runtime<State>) {
    for _ in 0..500 {
        rt.frame(0.0);
        if rt.state.audio_load.is_none() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("Laden kam nicht zurück");
}

fn pick(rt: &mut Runtime<State>, id: &'static str) {
    rt.update(move |s, tx| ui::pick_device_menu(s, id, tx));
    rt.frame(0.0);
}

fn loaded_font(rt: &Runtime<State>) -> Option<String> {
    rt.state.font.as_ref().map(|f| f.name.clone())
}

const PIANO_GM: &[(u16, u16)] = &[(0, 0), (0, 40), (128, 0)];

const STRINGS_ONLY: &[(u16, u16)] = &[(0, 40)];

static REVEALED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Wie der Watcher: Eingänge (das erste verbunden, wenn `keyboard`) und Ausgänge.
fn publish_devices(rt: &mut Runtime<State>, inputs: &[&str], keyboard: bool, outputs: &[&str]) {
    let names: Vec<String> = inputs.iter().map(|n| n.to_string()).collect();
    rt.state.input.slot.publish(DeviceStatus {
        connected: keyboard.then(|| names[0].clone()),
        chosen: keyboard.then(|| names[0].clone()),
        names,
        outputs: outputs.iter().map(|n| n.to_string()).collect(),
    });
    rt.frame(0.0);
}

fn fake_port(name: &str) {
    let mut ports = FAKE_PORTS.lock().unwrap();
    if !ports.iter().any(|p| p == name) {
        ports.push(name.to_owned());
    }
}

fn record_reveal(dir: &Path) -> Result<(), String> {
    REVEALED.lock().unwrap().push(dir.to_path_buf());
    Ok(())
}
