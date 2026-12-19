use super::*;
use crate::ui;
use rune::{Env, Runtime};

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

/// test.mid hat kein Klavier (keine Program Changes): Vorschlag = Melodie sichtbar, der
/// Rest hörbar. Die Klaviatur folgt den sichtbaren Stimmen.
#[test]
fn keyboard_follows_the_visible_voices() {
    let mut s = test_state();
    assert_eq!(
        s.mix,
        vec![
            VoiceMix::SHOWN,
            VoiceMix::HEARD,
            VoiceMix::HEARD,
            VoiceMix::HEARD
        ]
    );
    assert!(s.notes.iter().all(|n| n.voice == 0));
    assert_eq!((s.timeline.range.first, s.timeline.range.last), (60, 95));

    s.apply_preset(Preset::All);
    assert!(s.notes.iter().all(|n| s.timeline.range.contains(n.midi)));
    assert_eq!(s.notes.len(), 37);
    // Bass unterhalb von C4 und C6 oberhalb von H5 sind jetzt dabei.
    assert!(s.timeline.range.first < 60 && s.timeline.range.last > 83);
    assert_eq!(s.live.key_glow.len(), s.timeline.range.len());
}

/// Ein Schalter während der Wiedergabe: Die View darf neu bauen, aber die Uhr läuft weiter,
/// und die neue Roll steht sofort an der aktuellen Position (nicht einen Frame bei 0).
#[test]
fn toggling_a_voice_while_playing_keeps_the_position() {
    let mut rt = runtime();
    rt.state.toggle_play();
    for _ in 0..120 {
        rt.frame(1.0 / 120.0);
    }
    let before = rt.state.clock.position();
    click(&mut rt, "see-1"); // Begleitung einblenden
    assert!(rt.state.mix[1].visible);
    assert!(rt.state.clock.is_playing(), "läuft weiter");
    let pos = rt.state.clock.position();
    assert!((pos - before).abs() < 1e-9, "{before} → {pos}");
    let expected = pos as f32 * PX_PER_SECOND;
    let offset = rt.state.live.roll_offset.get()[1];
    assert!(
        (offset - expected).abs() < 1.0,
        "Roll bei {offset}, erwartet {expected}"
    );
    assert!(
        rt.state.timeline.range.first < 60,
        "Bass jetzt auf der Klaviatur"
    );
    rt.frame(1.0 / 120.0);
    assert!(rt.state.clock.position() > pos);
}

#[test]
fn sidebar_switches_and_presets() {
    let mut rt = runtime();
    click(&mut rt, "hear-1");
    assert!(!rt.state.mix[1].audible);
    click(&mut rt, "preset-all");
    assert!(rt.state.mix.iter().all(|m| m.visible && m.audible));
    click(&mut rt, "preset-piano"); // kein Klavier: Melodie
    assert_eq!(
        rt.state.mix,
        vec![VoiceMix::SHOWN, VoiceMix::OFF, VoiceMix::OFF, VoiceMix::OFF]
    );
    click(&mut rt, "voices-toggle");
    assert!(rt.find("voices").is_none(), "Seitenleiste eingeklappt");
    click(&mut rt, "voices-toggle");
    assert!(rt.find("voices").is_some());
}

#[test]
fn sidebar_choice_holds_until_the_window_crosses_1100() {
    assert!(sidebar_open(1440.0, None));
    assert!(!sidebar_open(1099.0, None));
    let closed_wide = Some(SidebarChoice {
        open: false,
        narrow: false,
    });
    assert!(!sidebar_open(1440.0, closed_wide));
    assert!(!sidebar_open(960.0, closed_wide), "schmal: Automatik = zu");
    let open_narrow = Some(SidebarChoice {
        open: true,
        narrow: true,
    });
    assert!(sidebar_open(960.0, open_narrow));
    assert!(
        sidebar_open(1440.0, open_narrow),
        "breit: Automatik = offen"
    );
}

/// Fenster von breit nach schmal ziehen: Die Seitenleiste klappt von selbst zu (Leiste mit
/// Farbpunkten bleibt), lässt sich schmal von Hand öffnen und klappt bei breit wieder auf.
#[test]
fn sidebar_collapses_automatically_in_a_narrow_window() {
    let mut rt = runtime();
    assert!(rt.find("voices").is_some(), "breit: offen");
    assert!(rt.find("voices-rail").is_none());

    rt.set_viewport(NARROW, 1.0);
    rt.frame(0.0);
    assert!(rt.find("voices").is_none(), "schmal: eingeklappt");
    assert!(rt.find("voices-rail").is_some());
    assert!(
        rt.find("rail-dot-0").is_some(),
        "Farbpunkt der sichtbaren Stimme"
    );
    assert!(rt.find("rail-dot-1").is_none(), "nur sichtbare Stimmen");
    let w = rect(&rt, "voices-rail")[2];
    assert!((w - style::SIDEBAR_COLLAPSED_W).abs() < 0.5, "{w}");

    click(&mut rt, "voices-expand");
    assert!(rt.find("voices").is_some(), "von Hand geöffnet");
    rt.set_viewport((1000.0, 640.0), 1.0);
    rt.frame(0.0);
    assert!(rt.find("voices").is_some(), "bleibt offen, solange schmal");
    rt.set_viewport(WIDE, 1.0);
    rt.frame(0.0);
    assert!(rt.find("voices").is_some());
    rt.set_viewport(NARROW, 1.0);
    rt.frame(0.0);
    assert!(rt.find("voices").is_none(), "wieder schmal: wieder zu");

    // Breit von Hand zugeklappt, nach schmal und zurück: wieder offen (Wahl vergessen).
    rt.set_viewport(WIDE, 1.0);
    rt.frame(0.0);
    click(&mut rt, "voices-toggle");
    assert!(rt.find("voices").is_none(), "breit von Hand zu");
    rt.set_viewport(NARROW, 1.0);
    rt.frame(0.0);
    rt.set_viewport(WIDE, 1.0);
    rt.frame(0.0);
    assert!(rt.find("voices").is_some(), "Automatik nach dem Überqueren");
}

/// Ampel: Ihr Platz bleibt frei (vor „Öffnen“), die Wiedergabe-Gruppe bleibt in der
/// Fenstermitte, die Leiste zieht das Fenster. Im Vollbild (keine Ampel) fällt der Platz weg.
#[test]
fn toolbar_leaves_room_for_the_traffic_lights() {
    let mut rt = runtime();
    let center = |rt: &Runtime<State>| {
        let r = rect(rt, "transport");
        r[0] + r[2] * 0.5
    };
    // Wie macOS sie in einer 52-pt-Leiste meldet: rechte Kante des Zoom-Knopfs.
    rt.set_chrome_insets(rune::ChromeInsets::new(70.0, 0.0, style::TOOLBAR_H));
    rt.frame(0.0);
    let open = rect(&rt, "open");
    assert!(
        (open[0] - (70.0 + style::TRAFFIC_LIGHT_GAP)).abs() < 0.5,
        "{open:?}"
    );
    assert!(
        (center(&rt) - WIDE.0 * 0.5).abs() < 0.5,
        "Mitte {}",
        center(&rt)
    );
    let toolbar = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("toolbar"))
        .expect("toolbar");
    assert!((toolbar.rect[3] - style::TOOLBAR_H).abs() < 0.5);

    // Vollbild: keine Ampel, kein Freiraum.
    rt.set_chrome_insets(rune::ChromeInsets::new(0.0, 0.0, style::TOOLBAR_H));
    rt.frame(0.0);
    assert!((rect(&rt, "open")[0] - style::TOOLBAR_PX).abs() < 0.5);
    assert!((center(&rt) - WIDE.0 * 0.5).abs() < 0.5);
    // Vollbild, Maus oben: macOS blendet Menü- und Titelleiste ein, die Leiste rückt darunter.
    rt.set_chrome_insets(rune::ChromeInsets::new(0.0, 0.0, style::TOOLBAR_H).with_top(32.0));
    rt.frame(0.0);
    assert!((rect(&rt, "toolbar")[1] - 32.0).abs() < 0.5);
    let roll = rect(&rt, "roll");
    let keyboard = rect(&rt, "keyboard");
    assert!(
        keyboard[1] + keyboard[3] <= WIDE.1 + 0.5,
        "Klaviatur bleibt im Fenster"
    );
    assert!(roll[1] > 32.0 + style::TOOLBAR_H);
}

/// Die Stimmenliste scrollt, wenn sie nicht in die Seitenleiste passt.
#[test]
fn voice_list_scrolls() {
    let mut rt = runtime();
    rt.set_viewport((1440.0, 320.0), 1.0);
    rt.frame(0.0);
    let panel = rect(&rt, "voice-scroll");
    let bottom = |r: [f32; 4]| r[1] + r[3];
    let last = rect(&rt, "voice-3");
    assert!(
        bottom(last) > bottom(panel) + 1.0,
        "letzte Zeile ragt heraus"
    );
    let (x, y) = (panel[0] + panel[2] * 0.5, panel[1] + panel[3] * 0.5);
    rt.wheel(x, y, -200.0);
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    // `elements()` meldet Layout-Rects ohne Scroll-Versatz; der Versatz steht am Container.
    let (_, dy) = rt.scroll_offset_f64("voice-scroll").expect("scrollt");
    let overflow = f64::from(bottom(last) - bottom(panel));
    assert!(dy > 1.0, "gescrollt: {dy}");
    assert!(
        dy <= overflow + 20.0,
        "höchstens bis zur letzten Zeile (+ Innenabstand): {dy} / {overflow}"
    );
}

/// Neuer Song (Dialog): Wiedergabe stoppt, Position 0, neuer Vorschlag.
#[test]
fn open_dialog_loads_a_song_and_resets() {
    let mut rt = runtime();
    rt.state.toggle_play();
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    click(&mut rt, "open");
    let (_, options) = rt.file_dialog().expect("Dialog offen");
    assert_eq!(options.filters[0].1, vec!["mid", "midi"]);
    rt.resolve_file_dialog_files(Some(vec![FORMAT0_SONG.into()]))
        .unwrap();
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.song_title, "test-format0");
    assert!(!rt.state.clock.is_playing());
    assert_eq!(rt.state.clock.position(), 0.0);
    assert_eq!(rt.state.song.voices.len(), 4);
    assert_eq!(
        rt.state.mix,
        mix::suggest_mix(&rt.state.song.voices),
        "neuer Vorschlag"
    );
    assert_eq!(rt.state.live.roll_offset.get(), [0.0, 0.0]);
    assert!(rt.find("hear-3").is_some(), "Liste zeigt die neuen Stimmen");
}

#[test]
fn dropping_a_midi_file_opens_it_and_other_files_are_ignored() {
    let mut rt = runtime();
    let at = rt.find("roll");
    rt.drop_files(vec!["/tmp/bild.png".into()], at);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.song_title, "test");
    rt.drop_files(vec![FORMAT0_SONG.into()], at);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.song_title, "test-format0");
}

/// Finder „Öffnen mit“ / Doppelklick (`App::on_open_files`): die erste MIDI-Datei gilt,
/// andere Dateien werden übersprungen, ohne MIDI-Datei bleibt der Song.
#[test]
fn files_opened_with_the_app_load_the_first_midi_file() {
    let mut rt = runtime();
    rt.update(|s, tx| on_open_files(s, &["/tmp/bild.png".into()], tx));
    assert_eq!(rt.state.song_title, "test");
    assert!(rt.state.song_notice.is_none());
    let files: Vec<PathBuf> = vec!["/tmp/notiz.txt".into(), FORMAT0_SONG.into()];
    rt.update(|s, tx| on_open_files(s, &files, tx));
    assert_eq!(rt.state.song_title, "test-format0");
    assert!(rt.find("hear-3").is_some(), "Liste zeigt die neuen Stimmen");
}

#[test]
fn first_midi_ignores_case_and_other_extensions() {
    let files: Vec<PathBuf> = vec!["a.txt".into(), "b.MIDI".into(), "c.mid".into()];
    assert_eq!(first_midi(&files), Some(Path::new("b.MIDI")));
    assert_eq!(first_midi(&["midi".into()]), None);
}

#[test]
fn unreadable_file_keeps_the_old_song_with_a_notice() {
    let mut rt = runtime();
    rt.update(|s, _| s.open_song(Path::new("/nicht/da.mid")));
    rt.frame(0.0);
    assert_eq!(rt.state.song_title, "test");
    assert!(rt.find("song-notice").is_some());
    assert!(
        rt.state
            .song_notice
            .as_deref()
            .is_some_and(|n| n.starts_with("da nicht geöffnet"))
    );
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

/// Über einen Akkordwechsel spielen (C → Am bei 18 s in test.mid): Die Texte wechseln über
/// die Live-Bindings, `view()` läuft nicht. Die Akkorde kommen aus der ausgeblendeten Stimme
/// „Akkorde“.
#[test]
fn chords_change_during_playback_without_rebuilding_the_view() {
    let mut rt = runtime();
    assert!(!rt.state.mix[3].visible, "Akkord-Stimme ist ausgeblendet");
    assert!(rt.find("chord").is_some() && rt.find("next-chord").is_some());
    assert_eq!(&*rt.state.live.chord.get(), "");
    assert_eq!(
        &*rt.state.live.next_chord.get(),
        "C",
        "vorab der erste Akkord"
    );

    rt.update(|s, _| s.seek(17.5));
    rt.frame(0.0);
    assert_eq!(&*rt.state.live.chord.get(), "C");
    assert_eq!(&*rt.state.live.next_chord.get(), "Am");
    rt.state.toggle_play();
    rt.frame(1.0 / 120.0);
    let builds = rt.state.view_builds.get();
    for _ in 0..120 {
        rt.frame(1.0 / 120.0);
    }
    assert!(rt.state.clock.position() > 18.0);
    assert_eq!(&*rt.state.live.chord.get(), "Am");
    assert_eq!(&*rt.state.live.next_chord.get(), "F");
    assert_eq!(
        rt.state.view_builds.get(),
        builds,
        "view ran during playback"
    );
}

/// Ein Sichtbarkeits-Schalter rechnet die Akkorde nicht neu (geteilt, unabhängig von `mix`).
#[test]
fn toggling_visibility_keeps_the_chord_timeline() {
    let mut s = test_state();
    let before = s.chords.clone();
    s.apply_preset(Preset::All);
    assert!(Arc::ptr_eq(&before, &s.chords));
    assert!(Arc::ptr_eq(&before, &s.timeline.chords));
    assert_eq!(s.chords.spans.len(), 4);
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

/// Eine Uhr wie die Audio-Uhr, die nur mitschreibt, welche Gains ankommen.
struct GainClock {
    inner: VirtualClock,
    gains: std::sync::Mutex<Vec<(usize, f32)>>,
    /// Töne vom Keyboard: (Taste, Velocity, über die App spielen).
    notes: std::sync::Mutex<Vec<(u8, u8, bool)>>,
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
        delay: Default::default(),
    })
}

/// Hörbar-Schalter gehen als Gain an die Audio-Uhr, auch die, die schon vor dem Laden der
/// SoundFont gestellt wurden.
#[test]
fn audible_switches_reach_the_audio_clock() {
    let mut rt = window_runtime();
    rt.state.toggle_audible(2); // noch Wanduhr: wirkungslos, aber gemerkt
    let audio = gain_clock();
    rt.state.install_clock(Ok(audio.clone()));
    assert_eq!(*audio.gains.lock().unwrap(), vec![(2, 0.0)]);
    rt.state.toggle_audible(1);
    rt.state.toggle_audible(2);
    rt.state.apply_preset(Preset::Melody); // ändert nichts am Hörbaren
    assert_eq!(
        *audio.gains.lock().unwrap(),
        vec![(2, 0.0), (1, 0.0), (2, 1.0), (1, 1.0)]
    );
}

/// Neuer Song im Fenster: Die alte Audio-Uhr (alter Song) wird abgelöst und spielt nicht
/// weiter; bis der neue Stream läuft, ist es still (Wanduhr).
#[test]
fn a_new_song_retires_the_old_audio_clock() {
    let mut rt = window_runtime();
    let old = gain_clock();
    rt.state.install_clock(Ok(old.clone()));
    rt.state.toggle_play();
    assert!(old.is_playing());
    rt.state.open_song(Path::new(FORMAT0_SONG));
    assert!(!old.is_playing(), "alter Song angehalten");
    rt.state.toggle_play();
    assert!(rt.state.clock.is_playing());
    assert!(!old.is_playing(), "Play geht an die neue Uhr");
    assert!(rt.state.audio_load.is_some(), "neuer Stream lädt");
}

/// Finder-Doppelklick startet die App: Die Datei kommt (`on_open_files`) vor `setup`. Dann
/// lädt erst `setup` (mit Waker), nicht schon `open_song` ohne Waker und doppelt.
#[test]
fn a_song_opened_before_setup_leaves_loading_to_setup() {
    let mut s = State::new(load_song(DEFAULT_SONG), "test".into(), false);
    s.open_song(Path::new(FORMAT0_SONG));
    assert_eq!(s.song_title, "test-format0");
    assert!(s.audio_load.is_none());
}

// ─────────── Fortschrittsleiste & Loop ───────────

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

/// Die Marke steht bei Position / Dauer × Breite und läuft während der Wiedergabe über das
/// Live-Binding, ohne View-Rebuild.
#[test]
fn progress_marker_follows_playback_without_rebuilds() {
    let mut rt = runtime();
    let width = rect(&rt, "progress")[2];
    rt.update(|s, _| s.seek(6.0));
    rt.frame(0.0);
    assert!(
        (marker_x(&rt) - width * 0.25).abs() < 0.5,
        "{}",
        marker_x(&rt)
    );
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
    let expected = (rt.state.clock.position() / 24.0) as f32 * width;
    assert!(
        (marker_x(&rt) - expected).abs() < 0.5,
        "{} vs {expected}",
        marker_x(&rt)
    );
    assert!(marker_x(&rt) > width * 0.3);
}

#[test]
fn click_on_the_progress_bar_seeks() {
    let mut rt = runtime();
    let (x, y) = bar_point(&rt, 12.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    assert!((rt.state.clock.position() - 12.0).abs() < 0.05);
    let roll = rt.state.live.roll_offset.get()[1];
    assert!((roll - 12.0 * PX_PER_SECOND).abs() < 6.0, "{roll}");
}

/// Ziehen: Roll und Marke folgen der Maus, die Uhr (und damit der Audio-Thread) bekommt
/// das Seek erst beim Loslassen. Ohne View-Rebuild.
#[test]
fn dragging_previews_and_seeks_only_on_release() {
    let mut rt = runtime();
    rt.state.toggle_play();
    rt.frame(1.0 / 60.0);
    let (x0, y) = bar_point(&rt, 4.0);
    let (x1, _) = bar_point(&rt, 10.0);
    rt.pointer_down(x0, y);
    rt.frame(0.0);
    let builds = rt.state.view_builds.get();
    for i in 1..=10 {
        let x = x0 + (x1 - x0) * i as f32 / 10.0;
        rt.pointer_move(x, y);
        rt.frame(1.0 / 60.0);
    }
    let clock_pos = rt.state.clock.position();
    assert!(clock_pos < 1.0, "Uhr noch nicht gesprungen: {clock_pos}");
    assert!((rt.state.shown_position() - 10.0).abs() < 0.05);
    let roll = rt.state.live.roll_offset.get()[1];
    assert!(
        (roll - 10.0 * PX_PER_SECOND).abs() < 6.0,
        "Roll folgt: {roll}"
    );
    assert_eq!(
        rt.state.view_builds.get(),
        builds,
        "kein Rebuild beim Ziehen"
    );
    rt.pointer_up(x1, y);
    rt.frame(0.0);
    assert!((rt.state.clock.position() - 10.0).abs() < 0.05);
    assert_eq!(rt.state.scrub.get(), None);
    assert!(rt.state.clock.is_playing(), "spielt weiter");
}

/// Shift+Ziehen zieht einen Loop auf, nach außen auf Takte gerundet (test.mid: Takte bei
/// 0, 2, 4, 8, 12 …), und schaltet ihn ein. Wiedergabe bleibt darin.
#[test]
fn shift_drag_sets_a_loop_on_bars() {
    let mut rt = runtime();
    let (x0, y) = bar_point(&rt, 5.0);
    let (x1, _) = bar_point(&rt, 9.0);
    shift(&mut rt, true);
    rt.pointer_down(x0, y);
    rt.pointer_move(x1, y);
    rt.frame(0.0);
    assert_eq!(rt.state.loop_preview, LoopSpan::new(4.0, 12.0));
    assert!(rt.find("loop-on").is_some(), "Vorschau auf der Leiste");
    assert_eq!(rt.state.clock.loop_span(), None, "Uhr erst beim Loslassen");
    rt.pointer_up(x1, y);
    rt.frame(0.0);
    shift(&mut rt, false);
    assert_eq!(rt.state.active_loop(), LoopSpan::new(4.0, 12.0));
    assert_eq!(rt.state.clock.loop_span(), LoopSpan::new(4.0, 12.0));
    assert_eq!(rt.state.clock.position(), 0.0, "Shift+Ziehen springt nicht");

    rt.update(|s, _| s.seek(11.0));
    rt.state.toggle_play();
    for _ in 0..(120 * 3) {
        rt.frame(1.0 / 120.0);
        let pos = rt.state.clock.position();
        assert!((4.0..12.0).contains(&pos), "außerhalb des Loops: {pos}");
    }
    assert!((rt.state.clock.position() - 6.0).abs() < 0.05);
}

#[test]
fn shift_click_loops_one_bar() {
    let mut rt = runtime();
    let (x, y) = bar_point(&rt, 9.0);
    shift(&mut rt, true);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    assert_eq!(rt.state.active_loop(), LoopSpan::new(8.0, 12.0));
}

/// A/B an der aktuellen Position (auf den nächsten Takt gerundet), L an/aus.
#[test]
fn keys_a_b_and_l_set_and_toggle_the_loop() {
    let mut rt = runtime();
    rt.update(|s, _| s.seek(4.6));
    letter(&mut rt, "a");
    assert_eq!(rt.state.loop_range, LoopSpan::new(4.0, 8.0), "A: ein Takt");
    assert!(!rt.state.loop_on, "A allein schaltet nicht ein");
    assert_eq!(rt.state.clock.loop_span(), None);
    assert!(rt.find("loop-off").is_some());

    rt.update(|s, _| s.seek(13.5));
    letter(&mut rt, "b");
    assert_eq!(rt.state.active_loop(), LoopSpan::new(4.0, 12.0));
    assert_eq!(
        rt.state.clock.position(),
        4.0,
        "hinter B eingeschaltet: zurück auf A"
    );
    assert!(rt.find("loop-on").is_some());

    letter(&mut rt, "L");
    assert!(!rt.state.loop_on);
    assert_eq!(rt.state.clock.loop_span(), None);
    letter(&mut rt, "l");
    assert_eq!(rt.state.clock.loop_span(), LoopSpan::new(4.0, 12.0));

    // B vor A: mindestens ein Takt.
    rt.update(|s, _| s.seek(3.0));
    letter(&mut rt, "b");
    assert_eq!(rt.state.active_loop(), LoopSpan::new(4.0, 8.0));
    // A hinter B: B rückt einen Takt hinter A.
    rt.update(|s, _| s.seek(15.0));
    letter(&mut rt, "a");
    assert_eq!(rt.state.active_loop(), LoopSpan::new(16.0, 20.0));
}

#[test]
fn l_without_a_loop_loops_the_current_bar() {
    let mut rt = runtime();
    rt.update(|s, _| s.seek(9.0));
    letter(&mut rt, "l");
    assert_eq!(rt.state.active_loop(), LoopSpan::new(8.0, 12.0));
}

#[test]
fn arrow_keys_jump_one_bar() {
    let mut rt = runtime();
    key(&mut rt, Key::Right);
    assert_eq!(rt.state.clock.position(), 2.0);
    key(&mut rt, Key::Right);
    key(&mut rt, Key::Right);
    assert_eq!(rt.state.clock.position(), 8.0);
    rt.update(|s, _| s.seek(9.5));
    key(&mut rt, Key::Left);
    assert_eq!(rt.state.clock.position(), 8.0, "Anfang des aktuellen Takts");
    key(&mut rt, Key::Left);
    assert_eq!(rt.state.clock.position(), 4.0, "dann der vorige");
    rt.update(|s, _| s.seek(23.0));
    key(&mut rt, Key::Right);
    assert_eq!(rt.state.clock.position(), 24.0);
    key(&mut rt, Key::Right);
    assert_eq!(rt.state.clock.position(), 24.0, "am Ende bleibt es");
}

/// Hat der Tempo-Regler den Fokus, gehören ← / → ihm (Tasten laufen nach dem Fokus).
#[test]
fn arrows_stay_with_a_focused_slider() {
    let mut rt = runtime();
    let r = rect(&rt, "speed");
    let (x, y) = (r[0] + r[2] * 0.5, r[1] + r[3] * 0.5);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    let speed = rt.state.speed_pct;
    key(&mut rt, Key::Left);
    assert_eq!(rt.state.clock.position(), 0.0, "kein Takt-Sprung");
    assert!(rt.state.speed_pct < speed, "Regler bewegt");
}

/// Loop bis zum Songende (B = 24 s = Dauer): kein Anhalten am Ende, sondern Umbruch.
#[test]
fn a_loop_at_the_song_end_keeps_playing() {
    let mut rt = runtime();
    rt.update(|s, _| {
        s.set_loop(LoopSpan::new(20.0, 24.0), true);
        s.seek(23.5);
        s.toggle_play();
    });
    for _ in 0..120 {
        rt.frame(1.0 / 120.0);
    }
    assert!(rt.state.clock.is_playing());
    assert!((rt.state.clock.position() - 20.5).abs() < 0.05);
}

#[test]
fn a_new_song_clears_the_loop() {
    let mut rt = runtime();
    rt.update(|s, _| s.set_loop(LoopSpan::new(4.0, 8.0), true));
    rt.update(|s, _| s.open_song(Path::new(FORMAT0_SONG)));
    rt.frame(0.0);
    assert_eq!(rt.state.loop_range, None);
    assert_eq!(rt.state.clock.loop_span(), None);
    assert!(rt.find("loop-on").is_none());
}

#[test]
fn speed_is_clamped_to_25_to_100_percent() {
    let mut s = test_state();
    s.set_speed_pct(10.0);
    assert_eq!(s.clock.speed(), 0.25);
    s.set_speed_pct(150.0);
    assert_eq!(s.clock.speed(), 1.0);
}

// ─────────── Bibliothek: Auswahl pro Song, Startbildschirm, Menü ───────────

use library::store::TempDir;

/// Wie `initial_state` im Fenster, aber mit Bibliothek im temp-Verzeichnis und virtueller
/// Uhr (nie die echte `library.json`).
fn runtime_with(dir: &TempDir) -> Runtime<State> {
    let mut s = State::start_screen_state(true);
    let loaded = dir.store().load();
    s.attach_library(loaded.library, Some(dir.store()), loaded.notice);
    let mut rt = Runtime::new(s, ui::view, WIDE, Env::new(true, 1.0));
    rt.poll = Some(poll);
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
        })
        .collect()
}

/// Alles, was pro Song und global gespeichert wird, ist nach Beenden und Neustart wieder
/// da.
#[test]
fn reopening_a_song_after_a_restart_restores_every_setting() {
    let dir = TempDir::new("restore");
    let song = copy_song(&dir, DEFAULT_SONG, "Etüde.mid");
    let mut rt = runtime_with(&dir);
    assert!(rt.state.start_screen);
    open(&mut rt, &song);
    let mix = flipped(&rt.state.mix);
    let target = mix.clone();
    change(&mut rt, move |s| {
        for (i, m) in target.iter().enumerate() {
            if s.mix[i].visible != m.visible {
                s.toggle_visible(i);
            }
            if s.mix[i].audible != m.audible {
                s.toggle_audible(i);
            }
        }
        s.set_speed_pct(60.0);
        s.set_loop(LoopSpan::new(4.0, 8.0), true);
        s.seek(5.5);
        s.show_note_names = false;
        s.toggle_sidebar(WIDE.0);
    });
    assert_eq!(rt.state.mix, mix);

    let mut rt = restart(rt, &dir);
    // Global: gleich beim Start.
    assert!(rt.state.start_screen);
    assert!(!rt.state.show_note_names);
    assert!(rt.find("voices-rail").is_some(), "Seitenleiste bleibt zu");
    assert_eq!(rt.state.recent.len(), 1);
    assert_eq!(rt.state.recent[0].title, "Etüde");
    // Pro Song: beim Öffnen.
    open(&mut rt, &song);
    let s = &rt.state;
    assert!(!s.start_screen);
    assert_eq!(s.mix, mix);
    assert_eq!(s.speed_pct, 60.0);
    assert_eq!(s.clock.speed(), 0.6);
    assert_eq!(s.loop_range, LoopSpan::new(4.0, 8.0));
    assert!(s.loop_on);
    assert_eq!(s.clock.loop_span(), LoopSpan::new(4.0, 8.0));
    assert!(
        (s.clock.position() - 5.5).abs() < 1e-6,
        "{}",
        s.clock.position()
    );
    assert!(rt.find("loop-on").is_some());
}

/// Ein anderer Song dazwischen: Beim Wechsel gehen die Einstellungen des alten Songs mit,
/// der neue bekommt den Vorschlag und behält das Tempo.
#[test]
fn switching_songs_keeps_each_songs_settings() {
    let dir = TempDir::new("switch");
    let a = copy_song(&dir, DEFAULT_SONG, "a.mid");
    let b = copy_song(&dir, FORMAT0_SONG, "b.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &a);
    change(&mut rt, |s| {
        s.set_speed_pct(40.0);
        s.toggle_visible(1);
        s.seek(3.0);
    });
    let a_mix = rt.state.mix.clone();
    open(&mut rt, &b);
    assert_eq!(rt.state.mix, mix::suggest_mix(&rt.state.song.voices));
    assert_eq!(rt.state.speed_pct, 40.0, "unbekannter Song: Tempo bleibt");
    assert_eq!(rt.state.clock.position(), 0.0);
    change(&mut rt, |s| s.set_speed_pct(90.0));
    open(&mut rt, &a);
    assert_eq!(rt.state.mix, a_mix);
    assert_eq!(rt.state.speed_pct, 40.0);
    assert_eq!(rt.state.clock.position(), 3.0);
    open(&mut rt, &b);
    assert_eq!(rt.state.speed_pct, 90.0);
}

/// Umbenannt: Der Hash findet den Song wieder, der Pfad in der Liste zieht nach.
#[test]
fn a_renamed_song_is_recognized_by_its_content() {
    let dir = TempDir::new("rename");
    let old = copy_song(&dir, DEFAULT_SONG, "alt.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &old);
    change(&mut rt, |s| s.set_speed_pct(50.0));
    let new = dir.0.join("Neuer Name.mid");
    std::fs::rename(&old, &new).unwrap();

    let mut rt = restart(rt, &dir);
    assert!(rt.state.recent[0].missing, "alter Pfad fehlt");
    assert!(rt.find("recent-missing-0").is_some());
    open(&mut rt, &new);
    assert_eq!(rt.state.speed_pct, 50.0);
    assert_eq!(rt.state.song_title, "Neuer Name");
    assert_eq!(rt.state.library.songs.len(), 1);
    assert_eq!(rt.state.library.songs[0].path, new);
    assert!(!rt.state.recent[0].missing);
    assert_eq!(rt.state.recent[0].title, "Neuer Name");
}

/// Datei unter demselben Pfad geändert (eine Spur auf einen anderen Kanal gelegt):
/// Stimmen mit derselben Spur und demselben Kanal behalten ihre Auswahl, die neue Stimme
/// bekommt den Vorschlag.
#[test]
fn a_changed_file_restores_matching_voices_and_suggests_new_ones() {
    let dir = TempDir::new("changed");
    let path = copy_song(&dir, DEFAULT_SONG, "Song.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &path);
    let voices = rt.state.song.voices.len();
    let saved = flipped(&rt.state.mix);
    let target = saved.clone();
    change(&mut rt, move |s| {
        for (i, m) in target.iter().enumerate() {
            if s.mix[i].visible != m.visible {
                s.toggle_visible(i);
            }
            if s.mix[i].audible != m.audible {
                s.toggle_audible(i);
            }
        }
    });
    let mut rt = restart(rt, &dir);

    // Letzte Spur (Kanal 4) auf Kanal 6 umlegen: anderer Inhalt, gleiche Spurzahl.
    let bytes = std::fs::read(DEFAULT_SONG).unwrap();
    let mut smf = midly::Smf::parse(&bytes).unwrap();
    let last = smf.tracks.len() - 1;
    for ev in &mut smf.tracks[last] {
        if let midly::TrackEventKind::Midi { channel, .. } = &mut ev.kind {
            *channel = 5.into();
        }
    }
    smf.save(&path).unwrap();

    open(&mut rt, &path);
    let s = &rt.state;
    assert_eq!(s.song.voices.len(), voices);
    assert_eq!(s.library.songs.len(), 1, "umgeschlüsselt, nicht neu");
    let suggested = mix::suggest_mix(&s.song.voices);
    let moved = s.song.voices.iter().position(|v| v.channel == 5).unwrap();
    for i in 0..voices {
        let expected = if i == moved { suggested[i] } else { saved[i] };
        assert_eq!(s.mix[i], expected, "Stimme {i}");
    }
}

/// Gespeichert wird 1 s nach der letzten Änderung, nicht während der Wiedergabe (die
/// Position zählt erst wieder bei Pause).
#[test]
fn saving_waits_one_second_after_the_last_change() {
    let dir = TempDir::new("debounce");
    let song = copy_song(&dir, DEFAULT_SONG, "s.mid");
    let file = dir.store().file();
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    rt.frame(0.5);
    assert!(!file.exists(), "noch nicht nach 0,5 s");
    rt.frame(0.6);
    assert!(file.exists(), "nach 1 s geschrieben");
    let first = saved_text(&dir);

    change(&mut rt, |s| s.set_speed_pct(70.0));
    rt.frame(0.6);
    change(&mut rt, |s| s.set_speed_pct(60.0)); // verschiebt die Frist
    rt.frame(0.6);
    assert_eq!(saved_text(&dir), first, "Frist läuft noch");
    rt.frame(0.5);
    let second = saved_text(&dir);
    assert!(second.contains("\"speed_pct\": 60"), "{second}");
    assert!(!second.contains("\"speed_pct\": 70"));

    change(&mut rt, |s| s.toggle_play());
    for _ in 0..180 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(saved_text(&dir), second, "Wiedergabe schreibt nicht");
    change(&mut rt, |s| s.toggle_play());
    rt.frame(1.1);
    let paused = library::from_json(&saved_text(&dir)).unwrap();
    let position = paused.songs[0].settings.as_ref().unwrap().position_s;
    assert!(
        (position - rt.state.clock.position()).abs() < 1e-3,
        "{position}"
    );
    assert!(position > 1.0, "{position}");
}

/// Beenden mitten in der Wiedergabe: Die aktuelle Position wird mitgespeichert.
#[test]
fn quitting_while_playing_saves_the_position() {
    let dir = TempDir::new("quit");
    let song = copy_song(&dir, DEFAULT_SONG, "s.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    change(&mut rt, |s| s.toggle_play());
    for _ in 0..120 {
        rt.frame(1.0 / 60.0);
    }
    let at = rt.state.clock.position();
    assert!(at > 1.5);
    let mut rt = restart(rt, &dir);
    open(&mut rt, &song);
    assert!((rt.state.clock.position() - at).abs() < 1e-3);
    assert!(!rt.state.clock.is_playing());
}

/// Startbildschirm: neueste zuerst, fehlende ausgegraut mit Entfernen, Klick öffnet.
#[test]
fn the_start_screen_lists_recent_songs_and_opens_them() {
    let dir = TempDir::new("start");
    let song = copy_song(&dir, DEFAULT_SONG, "Etüde.mid");
    let gone = dir.0.join("Weg.mid");
    let now = unix_now();
    let mut lib = Library::default();
    let key = SongKey::of(&std::fs::read(&song).unwrap());
    lib.open(&key, &song, "Etüde", 24.0, now - 3 * 86_400);
    lib.open(&SongKey("weg".into()), &gone, "Weg", 2.0, now - 60);
    dir.store().save(&lib).unwrap();

    let mut rt = runtime_with(&dir);
    assert!(rt.find("start-screen").is_some());
    assert!(rt.find("roll").is_none());
    assert_eq!(rt.state.song_title, START_TITLE);
    let titles: Vec<&str> = rt.state.recent.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(titles, ["Weg", "Etüde"]);
    assert_eq!(
        rt.state.recent[1].detail,
        "0:24 · zuletzt geübt vor 3 Tagen"
    );
    assert!(rt.find("recent-missing-0").is_some());
    assert!(rt.find("recent-remove-1").is_none());

    // Ein Klick auf den fehlenden Song tut nichts, Entfernen nimmt ihn aus der Liste.
    click(&mut rt, "recent-0");
    assert!(rt.state.start_screen);
    click(&mut rt, "recent-remove-0");
    assert_eq!(rt.state.recent.len(), 1);
    assert_eq!(rt.state.library.songs.len(), 2, "Einstellungen bleiben");

    click(&mut rt, "recent-0");
    assert!(!rt.state.start_screen);
    assert_eq!(rt.state.song_title, "Etüde");
    assert!(rt.find("roll").is_some());
    assert!(rt.find("start-screen").is_none());
}

#[test]
fn the_start_screen_has_an_open_button_and_drop() {
    let dir = TempDir::new("start-open");
    let mut rt = runtime_with(&dir);
    assert!(rt.find("recent-empty").is_some());
    assert!(rt.find("drop-hint").is_some());
    click(&mut rt, "start-open");
    rt.resolve_file_dialog_files(Some(vec![FORMAT0_SONG.into()]))
        .unwrap();
    rt.frame(0.0);
    assert!(!rt.state.start_screen);
    assert_eq!(rt.state.song_title, "test-format0");
    assert_eq!(rt.state.recent.len(), 1);

    let mut rt = restart(rt, &dir);
    let root = rt.find("start-screen");
    rt.drop_files(vec![DEFAULT_SONG.into()], root);
    rt.frame(0.0);
    rt.frame(0.0);
    assert_eq!(rt.state.song_title, "test");
    assert_eq!(rt.state.recent.len(), 2);
}

/// Ein nicht lesbarer Song lässt den Startbildschirm stehen, mit Hinweis.
#[test]
fn an_unreadable_song_keeps_the_start_screen() {
    let dir = TempDir::new("start-bad");
    let bad = dir.0.join("kaputt.mid");
    std::fs::write(&bad, b"kein MIDI").unwrap();
    let mut rt = runtime_with(&dir);
    open(&mut rt, &bad);
    assert!(rt.state.start_screen);
    assert!(rt.find("song-notice").is_some());
    assert!(rt.state.recent.is_empty());
}

/// Menü Ablage → Zuletzt geöffnet: derselbe Inhalt, Einträge öffnen, „Liste leeren“ leert.
#[test]
fn the_recent_menu_opens_songs_and_clears_the_list() {
    let dir = TempDir::new("menu");
    let a = copy_song(&dir, DEFAULT_SONG, "a.mid");
    let b = copy_song(&dir, FORMAT0_SONG, "b.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &a);
    open(&mut rt, &b);
    let items = menu::items(&rt.state.recent);
    let recent = items[1].children().unwrap().to_vec();
    assert_eq!(recent.len(), rt.state.recent.len() + 2);
    let open_a = recent.iter().find(|i| i.title() == "a").unwrap().clone();
    rt.update(move |s, tx| {
        assert!(open_a.invoke(s, tx));
    });
    rt.frame(0.0);
    assert_eq!(rt.state.song_title, "a");
    let clear = recent.last().unwrap().clone();
    assert_eq!(clear.title(), "Liste leeren");
    rt.update(move |s, tx| {
        assert!(clear.invoke(s, tx));
    });
    rt.frame(0.0);
    assert!(rt.state.recent.is_empty());
    assert_eq!(rt.state.library.songs.len(), 2);
    rt.frame(1.1);
    let saved = library::from_json(&saved_text(&dir)).unwrap();
    assert!(saved.recent(10).is_empty());
    assert_eq!(saved.songs.len(), 2);
}

/// Kaputte Bibliothek: gesichert, Hinweis, die App läuft leer weiter und speichert neu.
#[test]
fn a_broken_library_is_backed_up_with_a_notice() {
    let dir = TempDir::new("broken-start");
    std::fs::write(dir.store().file(), "{ kaputt").unwrap();
    let mut rt = runtime_with(&dir);
    assert!(rt.find("library-notice").is_some());
    let notice = rt.state.library_notice.clone().unwrap();
    assert!(notice.contains("library.json.bak"), "{notice}");
    assert!(dir.store().backup().exists());
    assert!(rt.state.recent.is_empty());
    open(&mut rt, Path::new(DEFAULT_SONG));
    rt.frame(1.1);
    assert_eq!(
        library::from_json(&saved_text(&dir)).unwrap().songs.len(),
        1
    );
}

/// Scheitert das Schreiben, erscheint ein Hinweis; klappt es wieder, verschwindet er.
#[cfg(unix)]
#[test]
fn a_failed_save_shows_a_notice_until_it_works_again() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("save-fails");
    let mut rt = runtime_with(&dir);
    std::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(0o555)).unwrap();
    open(&mut rt, Path::new(DEFAULT_SONG));
    rt.frame(1.1);
    rt.frame(0.0);
    let failed = rt.find("library-notice").is_some();
    std::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(failed);
    change(&mut rt, |s| s.set_speed_pct(80.0));
    rt.frame(1.1);
    rt.frame(0.0);
    assert!(rt.find("library-notice").is_none());
}

// ─────────── MIDI-Keyboard & Warte-Modus ───────────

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

/// Mit Warte-Schalter und Gerät (langer Name) passt die Bedienleiste in jeder Breite ab
/// dem kleinsten Fenster: Wiedergabe-Gruppe und Tempo-Regler überlappen nie, und rechts
/// läuft nichts aus dem Fenster.
#[test]
fn the_toolbar_fits_with_a_keyboard_at_every_width() {
    let mut rt = runtime();
    rt.set_chrome_insets(rune::ChromeInsets::new(70.0, 0.0, style::TOOLBAR_H));
    let _keyboard = plug(&mut rt, &["Ein sehr langer Name für ein MIDI-Keyboard"]);
    let mut overlaps = Vec::new();
    for w in (style::MIN_WINDOW.0 as u32..=1440).step_by(10) {
        let w = w as f32;
        rt.set_viewport((w, 800.0), 1.0);
        rt.frame(0.0);
        let transport = rect(&rt, "transport");
        let speed = rect(&rt, "speed");
        if transport[0] + transport[2] + 4.0 > speed[0] {
            overlaps.push((w, transport[0] + transport[2] + 4.0 - speed[0]));
        }
        let toggle = rect(&rt, "voices-toggle");
        assert!(
            toggle[0] + toggle[2] <= w,
            "Breite {w}: rechts abgeschnitten"
        );
        let device = rect(&rt, "device");
        assert!(
            device[2] >= style::SMALL_BTN - 0.5,
            "Breite {w}: Gerät {device:?}"
        );
    }
    assert!(
        overlaps.is_empty(),
        "Überlappung (Breite, pt): {overlaps:?}"
    );
}

/// Ohne Gerät: Warte-Schalter ausgegraut mit Tooltip, W wirkungslos, Gerät als „Kein
/// MIDI-Keyboard“. Mit Gerät: Name in der Leiste, W schaltet.
#[test]
fn wait_mode_needs_a_device() {
    let mut rt = runtime();
    let wait = element(&rt, "wait");
    assert!(wait.disabled, "ausgegraut ohne Gerät");
    assert!(rt.find("device").is_some());
    assert_eq!(
        element(&rt, "device-name").text.as_deref(),
        Some("Kein MIDI-Keyboard")
    );
    letter(&mut rt, "w");
    assert!(!rt.state.input.wait_on && !rt.state.wait_active());

    let _keyboard = plug(&mut rt, &[PIANO]);
    assert_eq!(element(&rt, "device-name").text.as_deref(), Some(PIANO));
    assert!(!element(&rt, "wait").disabled);
    letter(&mut rt, "w");
    assert!(rt.state.wait_active());
    assert!(rt.state.clock.wait_plan().is_some(), "Plan an der Uhr");
    click(&mut rt, "wait");
    assert!(!rt.state.wait_active());
    assert!(rt.state.clock.wait_plan().is_none());
}

/// Warte-Modus: Die Wiedergabe hält am ersten Haltepunkt der sichtbaren Stimmen, bis alle
/// seine Töne gedrückt sind (Reihenfolge egal), dann läuft sie weiter.
#[test]
fn the_song_waits_for_the_keyboard() {
    let mut rt = runtime();
    let mut keyboard = plug(&mut rt, &[PIANO]);
    rt.state.toggle_wait();
    let gate = first_gate(&rt);
    rt.state.toggle_play();
    for _ in 0..((gate.time + 1.0) * 60.0) as usize {
        rt.frame(1.0 / 60.0);
    }
    let held = rt.state.clock.position();
    assert!(
        held <= gate.time + 1e-6 && held > gate.time - 0.1,
        "hält bei {held}, Haltepunkt {}",
        gate.time
    );
    let keys: Vec<u8> = gate.keys.iter().collect();
    for &k in keys.iter().rev() {
        keyboard.down(k);
    }
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        rt.state.clock.position() > gate.time + 0.2,
        "läuft weiter: {}",
        rt.state.clock.position()
    );
    for &k in &keys {
        keyboard.up(k);
    }
}

/// Gedrückte Tasten: Kontur und Feedback über Live-Werte, ohne die View neu zu bauen.
/// Richtiger Ton grün, falscher rot.
#[test]
fn played_keys_show_up_without_rebuilding_the_view() {
    let mut rt = runtime();
    let mut keyboard = plug(&mut rt, &[PIANO]);
    rt.state.toggle_wait();
    let gate = first_gate(&rt);
    rt.state.toggle_play();
    for _ in 0..((gate.time + 0.5) * 60.0) as usize {
        rt.frame(1.0 / 60.0);
    }
    let builds = rt.state.view_builds.get();
    let right = gate.keys.iter().next().unwrap();
    let wrong = rt
        .state
        .timeline
        .range
        .iter()
        .find(|&k| {
            !practice::judge(
                &rt.state.timeline.onsets,
                gate.time,
                k,
                practice::window(1.0),
            )
        })
        .expect("eine Taste ohne Note");
    keyboard.down(right);
    rt.frame(1.0 / 60.0);
    let i = live_index(&rt, right);
    assert_eq!(rt.state.live.key_pressed[i].get(), 1.0);
    assert_eq!(
        rt.state.live.key_feedback_color[i].get(),
        style::rgb(style::FEEDBACK_OK)
    );
    assert!(element(&rt, &format!("pressed-{right}")).opacity > 0.99);
    // Feedback leuchtet auf und klingt nach FEEDBACK_HOLD wieder ab.
    let mut seen = Vec::new();
    for _ in 0..30 {
        seen.push(element(&rt, &format!("feedback-{right}")).opacity);
        rt.frame(1.0 / 60.0);
    }
    let peak = seen.iter().cloned().fold(0.0, f32::max);
    assert!(peak > 0.95, "{seen:?}");
    assert!(*seen.last().unwrap() < 0.3, "{seen:?}");

    keyboard.down(wrong);
    rt.frame(1.0 / 60.0);
    let j = live_index(&rt, wrong);
    assert_eq!(
        rt.state.live.key_feedback_color[j].get(),
        style::rgb(style::FEEDBACK_WRONG)
    );
    keyboard.up(wrong);
    keyboard.up(right);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.live.key_pressed[i].get(), 0.0);
    assert_eq!(rt.state.live.key_pressed[j].get(), 0.0);
    assert_eq!(rt.state.view_builds.get(), builds, "view ran");
}

/// Aufleuchten auf einer C-Taste: Die Beschriftung kommt mit auf die Feedback-Ebene, in
/// Weiß (rot) oder Dunkel (grün), und wechselt live, ohne die View neu zu bauen.
#[test]
fn key_labels_follow_the_feedback_color() {
    let mut rt = runtime();
    let mut keyboard = plug(&mut rt, &[PIANO]);
    let c = rt
        .state
        .timeline
        .range
        .iter()
        .find(|k| k % 12 == 0)
        .expect("ein C im Bereich");
    assert!(rt.find(&format!("feedback-label-{c}")).is_some());
    rt.state.toggle_play();
    rt.frame(1.0 / 60.0);
    let builds = rt.state.view_builds.get();
    let i = live_index(&rt, c);
    for _ in 0..2 {
        keyboard.down(c);
        rt.frame(1.0 / 60.0);
        keyboard.up(c);
        rt.frame(1.0 / 60.0);
        let fill = rt.state.live.key_feedback_color[i].get();
        let label = rt.state.live.key_feedback_label[i].get();
        let expected = if fill == style::rgb(style::FEEDBACK_OK) {
            style::label_on(style::FEEDBACK_OK)
        } else {
            assert_eq!(fill, style::rgb(style::FEEDBACK_WRONG));
            style::label_on(style::FEEDBACK_WRONG)
        };
        assert_eq!(label, style::rgb(expected));
    }
    // Ein C ohne Note um die Position: falsch, weiße Schrift auf Rot.
    let pos = rt.state.clock.position();
    let wrong = rt
        .state
        .timeline
        .range
        .iter()
        .filter(|k| k % 12 == 0)
        .find(|&k| !practice::judge(&rt.state.timeline.onsets, pos, k, practice::window(1.0)))
        .expect("ein falsches C");
    keyboard.down(wrong);
    rt.frame(1.0 / 60.0);
    let j = live_index(&rt, wrong);
    assert_eq!(
        rt.state.live.key_feedback_color[j].get(),
        style::rgb(style::FEEDBACK_WRONG)
    );
    assert_eq!(
        rt.state.live.key_feedback_label[j].get(),
        style::rgb(style::WHITE)
    );
    assert_eq!(rt.state.view_builds.get(), builds, "view ran");
}

/// Gerät weg, während der Warte-Modus wirkt und die Wiedergabe läuft: anhalten, Hinweis.
/// Wieder angesteckt: Hinweis weg, Warte-Modus wirkt wieder.
#[test]
fn losing_the_device_while_waiting_pauses_with_a_notice() {
    let mut rt = runtime();
    let mut keyboard = plug(&mut rt, &[PIANO]);
    rt.state.toggle_wait();
    rt.state.toggle_play();
    rt.frame(0.1);
    keyboard.down(60);
    rt.frame(0.0);
    unplug(&mut rt);
    assert!(!rt.state.clock.is_playing());
    assert_eq!(rt.state.input.notice.as_deref(), Some(DEVICE_LOST));
    assert!(rt.find("input-notice").is_some());
    assert!(element(&rt, "wait").disabled);
    assert!(rt.state.clock.wait_plan().is_none());
    assert!(
        rt.state.live.key_pressed.iter().all(|k| k.get() == 0.0),
        "gedrückte Tasten des alten Geräts sind los"
    );

    let _keyboard = plug(&mut rt, &[PIANO]);
    assert!(rt.find("input-notice").is_none());
    assert!(rt.state.wait_active(), "Warte-Modus bleibt eingeschaltet");

    // Ohne Warte-Modus: Gerät weg ändert nichts an der Wiedergabe.
    rt.state.toggle_wait();
    rt.state.toggle_play();
    unplug(&mut rt);
    assert!(rt.state.clock.is_playing());
    assert!(rt.state.input.notice.is_none());
}

/// Andere sichtbare Stimmen: neuer Plan an die Uhr.
#[test]
fn visibility_changes_renew_the_wait_plan() {
    let mut rt = runtime();
    let _keyboard = plug(&mut rt, &[PIANO]);
    rt.state.toggle_wait();
    let before = rt.state.clock.wait_plan().unwrap();
    let voice = rt.state.mix.iter().position(|m| !m.visible).unwrap();
    rt.state.toggle_visible(voice);
    let after = rt.state.clock.wait_plan().unwrap();
    assert!(!Arc::ptr_eq(&before, &after));
    assert_eq!(*after, rt.state.timeline.wait_plan());
}

/// Menü am Gerät: alle Eingänge, verbundener mit Haken; Wahl geht an den Watcher.
#[test]
fn the_device_menu_lists_inputs_and_chooses_one() {
    let mut rt = runtime();
    click(&mut rt, "device");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    assert!(menu.find("none").is_some_and(|i| !i.is_enabled()));
    rt.resolve_popup(None).unwrap();

    let _keyboard = plug(&mut rt, &[PIANO, "Zweites Keyboard"]);
    click(&mut rt, "device");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    assert!(menu.find("device:0").is_some_and(|i| i.is_checked()));
    assert!(menu.find("device:1").is_some_and(|i| !i.is_checked()));
    assert!(menu.find("play-own").is_some_and(|i| !i.is_checked()));
    rt.resolve_popup(Some("device:1")).unwrap();
    rt.frame(0.0);
    assert_eq!(
        rt.state.input.slot.take_choice_for_test(),
        Some(Some("Zweites Keyboard".into()))
    );
}

/// „Meine Töne über die App spielen“: global gespeichert, Standard aus.
#[test]
fn play_own_notes_is_saved_globally() {
    let dir = TempDir::new("play-own");
    let rt = runtime_with(&dir);
    assert!(!rt.state.input.play_own);
    let mut rt = rt;
    rt.update(|s, tx| ui::pick_device_menu(s, "play-own", tx));
    rt.frame(0.0);
    assert!(rt.state.input.play_own);
    rt.frame(1.1);
    assert!(saved_text(&dir).contains("\"play_own_notes\": true"));
    let rt = restart(rt, &dir);
    assert!(rt.state.input.play_own);
}

/// Töne vom Keyboard gehen an die Uhr; über die App klingen sie nur mit dem Schalter.
#[test]
fn own_notes_reach_the_clock_with_the_sound_switch() {
    let s = test_state();
    let clock = gain_clock();
    let sound = Arc::new(AtomicBool::new(false));
    let feed = InputFeed::new(Arc::new(|| {}));
    let mut side = InputSide::new(feed.clone(), sound.clone());
    let mut keyboard = input::FakeKeyboard::plug(&feed);
    keyboard.down(60);
    keyboard.send(&[0x90, 60, 0]); // Velocity 0 = Note Off
    side.drain(clock.as_ref(), &s.timeline, &s.live);
    sound.store(true, Ordering::Relaxed);
    keyboard.down(62);
    side.drain(clock.as_ref(), &s.timeline, &s.live);
    // Gerät neu verbunden: 62 gilt als losgelassen.
    let _other = input::FakeKeyboard::plug(&feed);
    side.drain(clock.as_ref(), &s.timeline, &s.live);
    assert_eq!(
        *clock.notes.lock().unwrap(),
        vec![
            (60, 100, false),
            (60, 0, false),
            (62, 100, true),
            (62, 0, true)
        ]
    );
}

// ─────────── Klangquelle (SoundFonts) ───────────

/// Uhren, die der Fake-Start für eine SoundFont angelegt hat (Dateiname → Uhr). Namen sind
/// pro Test eindeutig, Tests laufen parallel.
static FAKE_CLOCKS: std::sync::Mutex<Vec<(String, Arc<VirtualClock>)>> =
    std::sync::Mutex::new(Vec::new());

/// Wie `start_audio_output`, aber ohne Audiogerät: eine virtuelle Uhr.
fn fake_start(song: &song::Song, font: audio::LoadedFont) -> AudioResult {
    let clock = Arc::new(VirtualClock::new());
    FAKE_CLOCKS
        .lock()
        .unwrap()
        .push((font.name.clone(), clock.clone()));
    Ok(AudioReady {
        clock,
        missing: soundfonts::missing_instruments(&song.voices, &font.presets()),
        description: format!("Test, {}", font.name),
        font: Some(font),
        output: None,
        sync: None,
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
        soundfonts::write_test_sf2(&fonts_dir.join(name), presets);
    }
    fonts_dir
}

/// Wie im Fenster (Wanduhr, Laden im Hintergrund), aber mit Fake-Start und Test-Bibliothek.
fn font_runtime(dir: &TempDir) -> Runtime<State> {
    let mut s = State::start_screen_state(false);
    s.wake = Some(Arc::new(|| {}));
    s.starter = fake_start;
    s.midi_starter = fake_midi_start;
    let loaded = dir.store().load();
    s.attach_library(loaded.library, Some(dir.store()), loaded.notice);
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

/// Ohne Wahl spielt die erste SoundFont des Ordners; das Menü zeigt alle unter
/// „Klangquelle“, die spielende mit Haken.
#[test]
fn the_menu_lists_the_soundfonts_and_checks_the_playing_one() {
    let dir = TempDir::new("fonts-menu");
    font_dir(&dir, &[("menu-b.sf2", PIANO_GM), ("menu-a.sf2", PIANO_GM)]);
    std::fs::write(dir.0.join("soundfonts/liesmich.txt"), b"x").unwrap();
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    assert_eq!(loaded_font(&rt).as_deref(), Some("menu-a.sf2"));
    assert!(rt.state.audio_notice.is_none());

    click(&mut rt, "device");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    assert!(menu.find("font-header").is_some_and(|i| !i.is_enabled()));
    let a = menu.find("font:0").unwrap();
    assert_eq!(a.title(), "menu-a");
    assert!(a.is_checked());
    assert!(menu.find("font:1").is_some_and(|i| !i.is_checked()));
    assert!(menu.find("font:2").is_none(), "nur .sf2");
    assert!(menu.find("font-add").is_some_and(|i| i.is_enabled()));
    assert!(menu.find("font-folder").is_some_and(|i| i.is_enabled()));
    assert!(menu.find("font-song").is_some_and(|i| !i.is_checked()));
    rt.resolve_popup(None).unwrap();
}

/// Wechsel: Die alte SoundFont spielt weiter, bis die neue geladen ist; dann übernimmt
/// die neue an derselben Stelle (kein Sprung in der Roll), die alte hält an.
#[test]
fn switching_soundfonts_keeps_playing_and_the_position() {
    let dir = TempDir::new("fonts-switch");
    font_dir(
        &dir,
        &[("switch-a.sf2", PIANO_GM), ("switch-b.sf2", PIANO_GM)],
    );
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    let old = fake_clock("switch-a.sf2");
    rt.state.seek(3.0);
    rt.state.toggle_play();
    old.set_time(0.0);
    old.set_time(1.5); // 1,5 s gespielt: 4,5 s
    rt.frame(0.0);
    let before = rt.state.clock.position();
    assert!((before - 4.5).abs() < 1e-6, "{before}");
    // Wo die Roll bei dieser Position steht (ohne Display-Thread im Test selbst gesetzt).
    let expected = LiveTargets::new(&rt.state.timeline);
    expected.show(&rt.state.timeline.frame(before), &mut ShowCache::default());
    let roll_expected = expected.roll_offset.get();

    // Wahl ohne Frame danach: Das Ergebnis holt erst `poll` ab.
    rt.update(|s, tx| ui::pick_device_menu(s, "font:1", tx));
    assert_eq!(rt.state.fonts.loading.as_deref(), Some("switch-b.sf2"));
    let menu = ui::device_menu(&rt.state);
    assert_eq!(menu.find("font:1").unwrap().title(), "switch-b (lädt…)");
    assert!(
        menu.find("font:1").unwrap().is_checked(),
        "Haken gleich bei der Wahl"
    );
    assert!(old.is_playing(), "die alte spielt, bis die neue da ist");
    assert_eq!(loaded_font(&rt).as_deref(), Some("switch-a.sf2"));

    wait_loaded(&mut rt);
    let new = fake_clock("switch-b.sf2");
    assert_eq!(loaded_font(&rt).as_deref(), Some("switch-b.sf2"));
    assert!(!old.is_playing(), "alte angehalten (Noten los)");
    assert!(new.is_playing());
    assert!((rt.state.clock.position() - before).abs() < 1e-6);
    rt.frame(0.0);
    let roll_after = rt.state.live.roll_offset.get();
    assert!(
        (roll_after[1] - roll_expected[1]).abs() < 0.5,
        "{roll_expected:?} → {roll_after:?}"
    );
    assert!(rt.state.fonts.loading.is_none());
    assert!(rt.state.fonts.notice.is_none(), "alle Instrumente da");
}

/// Fehlende Programme: rustysynth nimmt Programm 0 (bzw. das kleinste Preset), die App sagt
/// kurz, wie viele fehlen; nach ein paar Sekunden ist der Hinweis weg.
#[test]
fn missing_instruments_show_a_short_notice() {
    let dir = TempDir::new("fonts-missing");
    font_dir(&dir, &[("missing-strings.sf2", STRINGS_ONLY)]);
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    // test.mid hat keine Program Changes: alle Stimmen Programm 0 (Flügel).
    assert_eq!(
        rt.state.fonts.notice.as_deref(),
        Some("1 Instrument fehlt in dieser SoundFont")
    );
    rt.frame(0.0);
    assert!(rt.find("font-notice").is_some());
    rt.frame(FONT_NOTICE_S - 1.0);
    assert!(rt.find("font-notice").is_some());
    rt.frame(1.1);
    rt.frame(0.0);
    assert!(rt.find("font-notice").is_none());
}

/// Wahl global in `library.json`; „Nur für diesen Song“ merkt sie beim Song, andere Songs
/// behalten die globale.
#[test]
fn soundfont_choice_is_saved_globally_and_per_song() {
    let dir = TempDir::new("fonts-save");
    font_dir(&dir, &[("save-a.sf2", PIANO_GM), ("save-b.sf2", PIANO_GM)]);
    let one = copy_song(&dir, DEFAULT_SONG, "eins.mid");
    let two = copy_song(&dir, FORMAT0_SONG, "zwei.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &one);
    pick(&mut rt, "font:1");
    assert_eq!(rt.state.fonts.global.as_deref(), Some("save-b.sf2"));
    // Für Song eins: a.
    pick(&mut rt, "font-song");
    assert_eq!(rt.state.fonts.song.as_deref(), Some("save-b.sf2"));
    pick(&mut rt, "font:0");
    assert_eq!(rt.state.fonts.song.as_deref(), Some("save-a.sf2"));
    assert_eq!(rt.state.fonts.global.as_deref(), Some("save-b.sf2"));
    open(&mut rt, &two);
    assert_eq!(rt.state.fonts.wanted(), Some("save-b.sf2"));
    rt.frame(1.1);
    let saved = library::from_json(&saved_text(&dir)).unwrap();
    assert_eq!(saved.globals.soundfont.as_deref(), Some("save-b.sf2"));

    let mut rt = restart(rt, &dir);
    assert_eq!(rt.state.fonts.global.as_deref(), Some("save-b.sf2"));
    open(&mut rt, &one);
    assert_eq!(rt.state.fonts.wanted(), Some("save-a.sf2"));
    // Wieder aus: global.
    pick(&mut rt, "font-song");
    assert_eq!(rt.state.fonts.wanted(), Some("save-b.sf2"));
}

/// Hinzufügen (Drag-and-drop wie Dialog): Kopie in den Ordner, gleich gewählt; die Quelle
/// bleibt unverändert, andere Dateien prallen ab.
#[test]
fn dropping_a_soundfont_adds_and_selects_it() {
    let dir = TempDir::new("fonts-drop");
    font_dir(&dir, &[("drop-a.sf2", PIANO_GM)]);
    let elsewhere = TempDir::new("fonts-drop-src");
    let src = elsewhere.0.join("Neu.sf2");
    soundfonts::write_test_sf2(&src, STRINGS_ONLY);
    let original = std::fs::read(&src).unwrap();
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    let root = rect(&rt, "toolbar");
    rt.drop_files(vec![src.clone()], Some((root[0] + 200.0, 400.0)));
    rt.frame(0.0);
    assert_eq!(rt.state.fonts.global.as_deref(), Some("Neu.sf2"));
    assert!(dir.0.join("soundfonts/Neu.sf2").is_file());
    assert_eq!(std::fs::read(&src).unwrap(), original);
    assert_eq!(rt.state.fonts.files.len(), 2);
    assert_eq!(rt.state.song_title, "song", "Song bleibt offen");
}

/// Im Fenster: erst lesen, dann kopieren, dann umschalten. Eine kaputte Datei kommt nicht
/// in den Ordner, und die alte SoundFont spielt weiter.
#[test]
fn adding_in_the_window_loads_first_and_keeps_broken_files_out() {
    let dir = TempDir::new("fonts-add");
    font_dir(&dir, &[("add-a.sf2", PIANO_GM)]);
    let elsewhere = TempDir::new("fonts-add-src");
    let good = elsewhere.0.join("add-neu.sf2");
    soundfonts::write_test_sf2(&good, PIANO_GM);
    let broken = elsewhere.0.join("add-kaputt.sf2");
    std::fs::write(&broken, b"RIFF kaputt").unwrap();
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);

    change(&mut rt, move |s| s.add_soundfont(&broken));
    wait_loaded(&mut rt);
    assert_eq!(loaded_font(&rt).as_deref(), Some("add-a.sf2"));
    assert!(!dir.0.join("soundfonts/add-kaputt.sf2").exists());
    let notice = rt.state.fonts.notice.clone().unwrap();
    assert!(
        notice.starts_with("SoundFont nicht geladen: add-kaputt.sf2"),
        "{notice}"
    );
    assert!(rt.state.audio_notice.is_none(), "kein „Ohne Ton“");

    change(&mut rt, move |s| s.add_soundfont(&good));
    wait_loaded(&mut rt);
    assert_eq!(loaded_font(&rt).as_deref(), Some("add-neu.sf2"));
    assert_eq!(rt.state.fonts.global.as_deref(), Some("add-neu.sf2"));
    assert!(dir.0.join("soundfonts/add-neu.sf2").is_file());
}

/// Lässt sich die gewählte nicht laden, spielt die alte weiter und der Haken geht zurück.
#[test]
fn a_broken_soundfont_in_the_folder_keeps_the_old_one() {
    let dir = TempDir::new("fonts-broken");
    let fonts = font_dir(&dir, &[("broken-a.sf2", PIANO_GM)]);
    std::fs::write(fonts.join("broken-b.sf2"), b"kein SF2").unwrap();
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    rt.state.toggle_play();
    pick(&mut rt, "font:1");
    wait_loaded(&mut rt);
    assert_eq!(loaded_font(&rt).as_deref(), Some("broken-a.sf2"));
    assert_eq!(rt.state.fonts.wanted(), Some("broken-a.sf2"));
    assert!(fake_clock("broken-a.sf2").is_playing());
    assert!(
        rt.state
            .fonts
            .notice
            .as_deref()
            .is_some_and(|n| n.contains("broken-b.sf2")),
        "{:?}",
        rt.state.fonts.notice
    );
}

static REVEALED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

// ─────────── Externes MIDI-Gerät als Klangquelle (Schritt 11b) ───────────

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

/// Zwei Abschnitte: Eingabe (Keyboard) und Klangquelle. Ein Modul, das keine Noten schickt,
/// ist nicht angehakt; seine MIDI-Ausgänge stehen unter den Klangquellen.
#[test]
fn the_menu_has_an_input_and_a_sound_section_with_midi_outputs() {
    let dir = TempDir::new("midi-menu");
    font_dir(&dir, &[("menu-gm.sf2", PIANO_GM)]);
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    publish_devices(
        &mut rt,
        &["MB PRO.DX"],
        false,
        &["MB PRO.DX", "MB PRO.DX (1)"],
    );
    let menu = ui::device_menu(&rt.state);
    let ids: Vec<String> = menu
        .entries()
        .iter()
        .map(|e| match e {
            rune::PopupEntry::Item(i) => i.id().to_owned(),
            rune::PopupEntry::Separator => "—".into(),
            _ => "submenu".into(),
        })
        .collect();
    assert_eq!(
        ids,
        [
            "input-header",
            "device:0",
            "—",
            "play-own",
            "—",
            "font-header",
            "font:0",
            "out:0",
            "out:1",
            "font-add",
            "font-folder",
            "font-song"
        ]
    );
    assert_eq!(
        menu.find("input-header").unwrap().title(),
        "Eingabe (Keyboard)"
    );
    assert!(
        !menu.find("device:0").unwrap().is_checked(),
        "sendet nie Noten"
    );
    assert_eq!(
        menu.find("out:0").unwrap().title(),
        "MB PRO.DX (MIDI-Ausgang)"
    );
    assert!(menu.find("font:0").unwrap().is_checked());
    assert!(!menu.find("out:0").unwrap().is_checked());
    assert_eq!(rt.state.input.device(), None);
}

/// Ausgang wählen: Die SoundFont spielt weiter, bis der Ausgang offen ist, dann übernimmt
/// er an derselben Stelle, mit dem gespeicherten Latenz-Ausgleich. Das Menü zeigt den Haken
/// und das Untermenü; der Ausgleich wirkt sofort und wird pro Gerät gespeichert.
#[test]
fn choosing_a_midi_output_switches_and_sets_the_latency_compensation() {
    let dir = TempDir::new("midi-choose");
    font_dir(&dir, &[("choose-gm.sf2", PIANO_GM)]);
    fake_port("Modul A");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    publish_devices(&mut rt, &[], false, &["Modul A"]);
    let font_clock = fake_clock("choose-gm.sf2");
    rt.state.seek(2.0);
    rt.state.toggle_play();
    rt.update(|s, tx| ui::pick_device_menu(s, "out:0", tx));
    assert_eq!(rt.state.fonts.loading.as_deref(), Some("Modul A"));
    assert!(
        font_clock.is_playing(),
        "SoundFont spielt bis zum Umschalten"
    );
    wait_loaded(&mut rt);
    let midi = fake_midi_clock("Modul A");
    assert_eq!(rt.state.output.as_deref(), Some("Modul A"));
    assert!(midi.is_playing());
    assert!(!font_clock.is_playing());
    assert!((midi.position() - 2.0).abs() < 1e-6);
    assert_eq!(midi.display_delay(), 0.0);
    assert_eq!(
        rt.state.input.slot.take_exclude_for_test(),
        Some(Some("Modul A".into()))
    );

    let menu = ui::device_menu(&rt.state);
    assert!(menu.find("out:0").unwrap().is_checked());
    assert!(!menu.find("font:0").unwrap().is_checked());
    let sub = menu
        .entries()
        .iter()
        .find_map(|e| match e {
            rune::PopupEntry::Submenu { title, menu, .. } => Some((title.clone(), menu.clone())),
            _ => None,
        })
        .expect("Untermenü Latenz-Ausgleich");
    assert_eq!(sub.0, "Latenz-Ausgleich: 0 ms");
    assert!(sub.1.find("latency:0").unwrap().is_checked());
    pick(&mut rt, "latency:15");
    assert!((midi.display_delay() - 0.015).abs() < 1e-12);
    pick(&mut rt, "latency-plus");
    pick(&mut rt, "latency-plus");
    assert!((midi.display_delay() - 0.017).abs() < 1e-12);
    let menu = ui::device_menu(&rt.state);
    let sub = menu
        .entries()
        .iter()
        .find_map(|e| match e {
            rune::PopupEntry::Submenu { title, menu, .. } => Some((title.clone(), menu.clone())),
            _ => None,
        })
        .unwrap();
    assert_eq!(sub.0, "Latenz-Ausgleich: 17 ms");
    assert!(sub.1.find("latency-current").unwrap().is_checked());

    rt.state.save_now();
    let saved = saved_text(&dir);
    assert!(saved.contains("\"midi_out\": \"Modul A\""), "{saved}");
    assert!(saved.contains("\"Modul A\": 17"), "{saved}");
    assert!(
        saved.contains("\"soundfont\": \"choose-gm.sf2\"") || saved.contains("\"soundfont\": null"),
        "{saved}"
    );

    // Neustart: Ausgang und Ausgleich kommen zurück.
    rt.state.save_now();
    drop(rt);
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output.as_deref(), Some("Modul A"));
    assert!((fake_midi_clock("Modul A").display_delay() - 0.017).abs() < 1e-12);

    // Zurück auf die SoundFont: Ausgang nicht mehr gewählt.
    pick(&mut rt, "font:0");
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output, None);
    assert_eq!(loaded_font(&rt).as_deref(), Some("choose-gm.sf2"));
    assert_eq!(rt.state.fonts.wanted_output(), None);
}

/// Sync-Test: ↑/↓ verstellen den Latenz-Ausgleich des spielenden Ausgangs um 1 ms,
/// mit Shift um 10 ms, auch wenn der Tempo-Regler den Fokus hat. Der Wert steht groß in
/// der Roll und wird gespeichert wie über das Menü. Außerhalb des Sync-Tests passiert nichts.
#[test]
fn arrow_keys_tune_the_latency_compensation_in_the_sync_test() {
    let dir = TempDir::new("midi-sync-keys");
    font_dir(&dir, &[("sync-gm.sf2", PIANO_GM)]);
    fake_port("Modul S");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    rt.hooks.on_key_capture = Some(on_key_capture);
    rt.on_key = Some(on_key);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    publish_devices(&mut rt, &[], false, &["Modul S"]);
    // Fokus auf dem Tempo-Regler: Der nähme ↑/↓ sonst selbst.
    click(&mut rt, "knob");

    // Ohne MIDI-Ausgang: Hinweis statt Zahl, Pfeile ändern nichts.
    rt.update(|s, _| s.sync_test = true);
    rt.frame(0.0);
    assert_eq!(
        element(&rt, "sync-latency-value").text.as_deref(),
        Some("–")
    );
    key(&mut rt, Key::Up);
    assert_eq!(rt.state.playing_latency(), None);

    rt.update(|s, tx| ui::pick_device_menu(s, "out:0", tx));
    wait_loaded(&mut rt);
    let midi = fake_midi_clock("Modul S");
    assert_eq!(
        element(&rt, "sync-latency-value").text.as_deref(),
        Some("0 ms")
    );

    let shift = |rt: &mut Runtime<State>, k: Key| {
        rt.key(KeyEvent {
            key: k,
            mods: rune::Mods {
                shift: true,
                ..Default::default()
            },
        });
        rt.frame(0.0);
    };
    key(&mut rt, Key::Up);
    key(&mut rt, Key::Up);
    shift(&mut rt, Key::Up);
    shift(&mut rt, Key::Up);
    key(&mut rt, Key::Down);
    assert_eq!(rt.state.playing_latency(), Some(21.0));
    assert!((midi.display_delay() - 0.021).abs() < 1e-12);
    assert_eq!(
        element(&rt, "sync-latency-value").text.as_deref(),
        Some("21 ms")
    );
    // Nicht unter 0.
    shift(&mut rt, Key::Down);
    shift(&mut rt, Key::Down);
    shift(&mut rt, Key::Down);
    assert_eq!(rt.state.playing_latency(), Some(0.0));
    key(&mut rt, Key::Up);
    key(&mut rt, Key::Up);
    key(&mut rt, Key::Up);
    rt.state.save_now();
    assert!(
        saved_text(&dir).contains("\"Modul S\": 3"),
        "{}",
        saved_text(&dir)
    );

    // Außerhalb des Sync-Tests: keine Anzeige, Pfeile lassen den Ausgleich in Ruhe.
    rt.update(|s, _| s.sync_test = false);
    rt.frame(0.0);
    assert!(
        !rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("sync-latency"))
    );
    key(&mut rt, Key::Up);
    assert_eq!(rt.state.playing_latency(), Some(3.0));
}

/// Gerät weg: anhalten, zurück auf die zuletzt gewählte SoundFont, Hinweis (bis Play).
#[test]
fn losing_the_midi_output_pauses_and_falls_back_to_the_soundfont() {
    let dir = TempDir::new("midi-lost");
    font_dir(&dir, &[("lost-a.sf2", PIANO_GM), ("lost-b.sf2", PIANO_GM)]);
    fake_port("Modul B");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    pick(&mut rt, "font:1");
    wait_loaded(&mut rt);
    publish_devices(&mut rt, &[], false, &["Modul B"]);
    pick(&mut rt, "out:0");
    wait_loaded(&mut rt);
    let midi = fake_midi_clock("Modul B");
    rt.state.toggle_play();
    assert!(midi.is_playing());
    publish_devices(&mut rt, &[], false, &[]);
    assert!(!midi.is_playing(), "angehalten");
    assert_eq!(
        rt.state.output_notice.as_deref(),
        Some(output_lost_notice("Modul B").as_str())
    );
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output, None);
    assert_eq!(
        loaded_font(&rt).as_deref(),
        Some("lost-b.sf2"),
        "die zuletzt gewählte"
    );
    assert!(!rt.state.clock.is_playing());
    rt.frame(0.0);
    assert!(rt.find("output-notice").is_some());
    rt.update(|s, _| s.toggle_play());
    rt.frame(0.0);
    assert!(rt.find("output-notice").is_none());
}

/// Lässt sich der gespeicherte Ausgang beim Start nicht öffnen, klingt die SoundFont,
/// mit Hinweis.
#[test]
fn a_missing_output_at_start_plays_the_soundfont_with_a_notice() {
    let dir = TempDir::new("midi-missing");
    font_dir(&dir, &[("missing-gm.sf2", PIANO_GM)]);
    std::fs::write(
        dir.0.join("library.json"),
        r#"{"schema": 1, "globals": {"midi_out": "Nicht da"}}"#,
    )
    .unwrap();
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    assert_eq!(rt.state.fonts.wanted_output(), Some("Nicht da"));
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    wait_loaded(&mut rt);
    assert_eq!(loaded_font(&rt).as_deref(), Some("missing-gm.sf2"));
    assert_eq!(rt.state.output, None);
    assert!(
        rt.state
            .output_notice
            .as_deref()
            .is_some_and(|n| n.contains("Nicht da")),
        "{:?}",
        rt.state.output_notice
    );
    assert!(rt.state.audio_notice.is_none(), "es klingt");
}

/// „Nur für diesen Song“ mit Ausgang: Der Song merkt den Ausgang, ein anderer Song spielt
/// die globale SoundFont.
#[test]
fn a_midi_output_can_be_chosen_for_one_song() {
    let dir = TempDir::new("midi-song");
    font_dir(&dir, &[("song-gm.sf2", PIANO_GM)]);
    fake_port("Modul C");
    let a = copy_song(&dir, DEFAULT_SONG, "a.mid");
    let b = copy_song(&dir, FORMAT0_SONG, "b.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &a);
    wait_loaded(&mut rt);
    publish_devices(&mut rt, &[], false, &["Modul C"]);
    pick(&mut rt, "font-song");
    pick(&mut rt, "out:0");
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output.as_deref(), Some("Modul C"));
    assert_eq!(rt.state.fonts.global_out, None);
    open(&mut rt, &b);
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output, None);
    assert_eq!(loaded_font(&rt).as_deref(), Some("song-gm.sf2"));
    open(&mut rt, &a);
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output.as_deref(), Some("Modul C"));
    assert!(
        ui::device_menu(&rt.state)
            .find("font-song")
            .unwrap()
            .is_checked()
    );
}

/// Eigene Töne gehen an die gewählte Klangquelle, also auch an den Ausgang.
#[test]
fn own_notes_go_to_the_midi_output() {
    let dir = TempDir::new("midi-own");
    font_dir(&dir, &[("own-gm.sf2", PIANO_GM)]);
    fake_port("Modul D");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    publish_devices(&mut rt, &["Digital Piano"], true, &["Modul D"]);
    pick(&mut rt, "out:0");
    wait_loaded(&mut rt);
    rt.update(|s, _| s.set_play_own(true));
    let mut keys = input::FakeKeyboard::plug(&rt.state.input.feed);
    keys.down(64);
    // Wie der Display-Clock-Thread (läuft im Test nicht): Töne abholen, an die Uhr.
    let st = &mut rt.state;
    if let Some(side) = st.input.side.as_mut() {
        side.drain(st.clock.as_ref(), &st.timeline, &st.live);
    }
    let midi = fake_midi_clock("Modul D");
    assert!(midi.notes.lock().unwrap().contains(&(64, 100, true)));
}

/// Das Keyboard, das Noten geschickt hat (oder gewählt wurde), wird gespeichert und beim
/// Start dem Watcher als Wahl gegeben.
#[test]
fn the_chosen_keyboard_is_remembered() {
    let dir = TempDir::new("keyboard-chosen");
    let mut rt = runtime_with(&dir);
    publish_devices(&mut rt, &["Digital Piano", "MB PRO.DX"], true, &[]);
    rt.state.save_now();
    assert!(saved_text(&dir).contains("\"keyboard\": \"Digital Piano\""));
    let rt = restart(rt, &dir);
    assert_eq!(rt.state.input.chosen.as_deref(), Some("Digital Piano"));
    assert_eq!(
        rt.state.input.slot.take_choice_for_test(),
        Some(Some("Digital Piano".into()))
    );
}

fn record_reveal(dir: &Path) -> Result<(), String> {
    REVEALED.lock().unwrap().push(dir.to_path_buf());
    Ok(())
}

#[test]
fn show_folder_in_finder_opens_the_soundfont_folder() {
    let dir = TempDir::new("fonts-reveal");
    let mut rt = runtime_with(&dir);
    rt.state.fonts.reveal = record_reveal;
    pick(&mut rt, "font-folder");
    assert!(REVEALED.lock().unwrap().contains(&dir.0.join("soundfonts")));
    // Ohne SoundFont: Eintrag sagt es, „Nur für diesen Song“ geht nicht.
    let menu = ui::device_menu(&rt.state);
    assert!(menu.find("font-none").is_some_and(|i| !i.is_enabled()));
    assert!(menu.find("font-song").is_some_and(|i| !i.is_enabled()));
}

/// Echter Wechsel der SoundFont am Audiogerät, **still** (pausiert): zwei Streams
/// nacheinander, der alte endet im Thread `retire-clock`. Prüft, dass das ohne Panic und
/// ohne Sprung geht. `MYPIANO_SOUNDFONT_A=… MYPIANO_SOUNDFONT_B=… cargo test -- --ignored
/// real_soundfont_switch --nocapture`
#[test]
#[ignore = "braucht Audiogerät und zwei SoundFonts (MYPIANO_SOUNDFONT_A/B)"]
fn real_soundfont_switch() {
    let a = std::env::var("MYPIANO_SOUNDFONT_A").expect("MYPIANO_SOUNDFONT_A");
    let b = std::env::var("MYPIANO_SOUNDFONT_B").expect("MYPIANO_SOUNDFONT_B");
    let song = load_song(DEFAULT_SONG);
    let switch = SwitchClock::new(Arc::new(WallClock::new()));
    let first =
        start_audio_output(&song, audio::load_soundfont(Path::new(&a)).unwrap()).expect("Stream A");
    retire_clock(switch.switch_to(first.clock));
    switch.seek(7.25);
    let second =
        start_audio_output(&song, audio::load_soundfont(Path::new(&b)).unwrap()).expect("Stream B");
    eprintln!("A: {} / B: {}", first.description, second.description);
    retire_clock(switch.switch_to(second.clock));
    std::thread::sleep(Duration::from_millis(600));
    assert!(
        (switch.position() - 7.25).abs() < 1e-6,
        "{}",
        switch.position()
    );
    assert!(!switch.is_playing());
}
