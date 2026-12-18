//! myPiano – Schritt 5: Notennamen & Akkorde.
//! Lädt einen Song, teilt ihn in Stimmen (Spur × Kanal), zeigt die sichtbaren Stimmen als
//! fallende Balken über einer Klaviatur passend zu ihrem Tonumfang und spielt die hörbaren über
//! eine SoundFont ab, mit Play/Pause (auch Leertaste), Zurück und Tempo-Regler. Der Ton ist die
//! Master-Clock (siehe `audio`). Songs öffnen per Button „Öffnen…“ oder Drag-and-drop. Über der
//! Klaviatur stehen der aktuelle und der nächste Akkord (vorab pro Schlag erkannt, `theory`).
//!
//! - `cargo run` öffnet das Fenster (Song: `assets/midi/test.mid`, anderer per `--song PFAD`)
//! - `--soundfont PFAD.sf2`, sonst die erste `*.sf2` in
//!   `~/Library/Application Support/myPiano/soundfonts/`. Geladen wird im Hintergrund („Lädt
//!   Klänge…“), bis dahin und ohne SoundFont läuft die App stumm mit der Wanduhr
//! - `--sync-test`: Klick-Spur (ein Klick pro Sekunde) statt Song, druckt Puffer und Latenz
//! - `--chords`: druckt die erkannten Akkorde beim Laden (Takt:Schlag, Sekunde, Name)
//! - `cargo run -- --snap target/roll.png --scene later` rendert headless (ohne Audio)

#![forbid(unsafe_code)]

mod audio;
mod display_clock;
mod keys;
mod playback;
mod song;
mod theory;
mod ui;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rune::{AppSpec, Key, KeyEvent, Tx, Waker};

use display_clock::{DisplayClock, LiveTargets, ShowCache, Shown, Timeline};
use playback::{Clock, SwitchClock, VirtualClock, WallClock};
use song::mix::{self, Preset, VoiceMix};
use theory::chords::ChordTimeline;

/// Vertikaler Maßstab der Notenrolle.
const PX_PER_SECOND: f32 = 110.0;

/// Standard-Song, wenn weder `--song` noch ein geöffneter Song da ist.
const DEFAULT_SONG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test.mid");

/// Dateiendungen, die „Öffnen…“ und Drag-and-drop annehmen.
pub const MIDI_EXTENSIONS: [&str; 2] = ["mid", "midi"];

/// A note as the roll draws it (song seconds as `f32`).
pub struct RollNote {
    pub midi: u8,
    pub start: f32,
    pub duration: f32,
    pub voice: usize,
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
    /// Anzeigename des Songs (Dateiname ohne Endung).
    pub song_title: String,
    /// Pro Stimme: sichtbar und hörbar (Index = `song.voices`).
    pub mix: Vec<VoiceMix>,
    /// Akkord-Zeitleiste des Songs, einmal beim Laden berechnet (unabhängig von `mix`).
    pub chords: Arc<ChordTimeline>,
    /// Noten der sichtbaren Stimmen, wie die Roll sie zeichnet.
    pub notes: Arc<Vec<RollNote>>,
    pub timeline: Arc<Timeline>,
    pub clock: Arc<dyn Clock>,
    driver: Driver,
    pub live: LiveTargets,
    pub show_note_names: bool,
    /// Seitenleiste mit den Stimmen offen.
    pub show_voices: bool,
    pub speed_pct: f32,
    /// Hinweis, wenn (noch) kein Ton läuft: „Lädt Klänge…“ oder der Grund.
    pub audio_notice: Option<String>,
    /// Hinweis, wenn eine Datei nicht geöffnet werden konnte.
    pub song_notice: Option<String>,
    /// Geladene SoundFont, für den Stream des nächsten Songs.
    font: Option<audio::LoadedFont>,
    /// Läuft gerade: SoundFont laden und Stream starten (`rune::task::spawn_reply`).
    audio_load: Option<rune::task::Reply<AudioResult>>,
    /// Aus `setup` (nur im Fenster): erzwingt einen Frame, wenn Hintergrundarbeit fertig ist.
    wake: Option<Waker>,
    /// `--sync-test`: Messwerte drucken, sobald der Ton läuft.
    sync_test: bool,
    /// Zählt `view()`-Aufrufe (Test: keine Rebuilds während der Wiedergabe).
    pub view_builds: Cell<u32>,
}

/// Farbe einer Stimme in Roll und Glow.
fn voice_color(voice: usize) -> rune::Color {
    rune::Color::srgb(ui::note_rgb(voice, false))
}

/// Was die Roll aus den sichtbaren Stimmen zeichnet: Timeline (Tastenbereich, Glow) und Noten.
fn build_view_data(
    song: &song::Song,
    mix: &[VoiceMix],
    chords: &Arc<ChordTimeline>,
) -> (Arc<Timeline>, Arc<Vec<RollNote>>) {
    let range = mix::visible_range(song, mix);
    let timeline = Timeline::new(song, mix, chords.clone(), range, PX_PER_SECOND, voice_color);
    let visible = |n: &&song::Note| mix.get(n.voice).is_some_and(|m| m.visible);
    // Nur, was jenseits von A0–C8 liegt, hat keine Taste (z. B. 1 von 5925 Noten in
    // Bohemian Rhapsody); alles andere liegt im Bereich, weil er aus den Noten folgt.
    let beyond = song
        .notes
        .iter()
        .filter(visible)
        .filter(|n| !range.contains(n.midi))
        .count();
    if beyond > 0 {
        eprintln!("{beyond} Noten außerhalb von A0–C8 nicht darstellbar");
    }
    let notes = song
        .notes
        .iter()
        .filter(visible)
        .filter(|n| range.contains(n.midi))
        .map(|n| RollNote {
            midi: n.midi,
            start: n.start_s as f32,
            duration: n.duration_s as f32,
            voice: n.voice,
        })
        .collect();
    (Arc::new(timeline), Arc::new(notes))
}

/// Akkord-Zeitleiste eines Songs. Mit `--chords` zusätzlich als Liste auf stderr (Takt:Schlag,
/// Sekunde, Name), zum Vergleich mit den Noten.
fn song_chords(song: &song::Song) -> ChordTimeline {
    let chords = song.chords();
    if has_flag("--chords") {
        eprint!("{}", chord_listing(song, &chords));
    }
    chords
}

/// Lesbare Liste der Akkorde mit Takt und Schlag ihres Beginns, Beginn und Ende in Sekunden
/// (Lücken = keine Anzeige).
fn chord_listing(song: &song::Song, chords: &ChordTimeline) -> String {
    let mut out = format!(
        "{} Akkordwechsel (ungeglättet {})\n",
        chords.spans.len(),
        song.chords_per_beat().spans.len()
    );
    for span in &chords.spans {
        let i = song.beats.partition_point(|b| b.time_s < span.start - 1e-9);
        let at = song
            .beats
            .get(i)
            .map_or("?".to_string(), |b| format!("{}:{}", b.bar, b.beat));
        out.push_str(&format!(
            "  T{at:<7} {:>7.2}–{:.2} s  {}\n",
            span.start, span.end, span.name
        ));
    }
    out
}

fn title_of(path: &Path) -> String {
    path.file_stem()
        .map_or_else(|| "Song".into(), |s| s.to_string_lossy().into_owned())
}

impl State {
    /// `headless`: virtuelle Uhr ohne Ton. Sonst Wanduhr, bis [`State::install_audio`] die
    /// Audio-Uhr bringt.
    fn new(song: song::Song, title: String, headless: bool) -> State {
        let song = Arc::new(song);
        let mix = mix::suggest_mix(&song.voices);
        let chords = Arc::new(song_chords(&song));
        let (timeline, notes) = build_view_data(&song, &mix, &chords);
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
        let s = State {
            song,
            song_title: title,
            mix,
            chords,
            notes,
            live: LiveTargets::new(&timeline),
            timeline,
            clock,
            driver,
            show_note_names: true,
            show_voices: true,
            speed_pct: 100.0,
            audio_notice,
            song_notice: None,
            font: None,
            audio_load: None,
            wake: None,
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
        self.live.show(&frame, &mut ShowCache::default());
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

    pub fn toggle_visible(&mut self, voice: usize) {
        let mut mix = self.mix.clone();
        if let Some(m) = mix.get_mut(voice) {
            m.visible = !m.visible;
        }
        self.set_mix(mix);
    }

    pub fn toggle_audible(&mut self, voice: usize) {
        let mut mix = self.mix.clone();
        if let Some(m) = mix.get_mut(voice) {
            m.audible = !m.audible;
        }
        self.set_mix(mix);
    }

    pub fn apply_preset(&mut self, preset: Preset) {
        self.set_mix(preset.mix(&self.song.voices));
    }

    /// Neue Auswahl übernehmen. Hörbar: Gain an den Audio-Thread (nur für geänderte Stimmen).
    /// Sichtbar: Roll, Timeline und Live-Ziele neu, die Uhr bleibt unberührt (Position und
    /// Play/Pause bleiben, auch während der Wiedergabe).
    fn set_mix(&mut self, mix: Vec<VoiceMix>) {
        for (voice, (old, new)) in self.mix.iter().zip(&mix).enumerate() {
            if old.audible != new.audible {
                self.clock.set_voice_gain(voice, new.gain());
            }
        }
        let visible_changed = self
            .mix
            .iter()
            .zip(&mix)
            .any(|(old, new)| old.visible != new.visible);
        self.mix = mix;
        if visible_changed {
            self.rebuild_view_data();
        }
    }

    /// Roll und Timeline aus `mix` neu bauen und der Display-Clock geben.
    fn rebuild_view_data(&mut self) {
        let (timeline, notes) = build_view_data(&self.song, &self.mix, &self.chords);
        let live = LiveTargets::new(&timeline);
        // Sofort auf die aktuelle Position, bevor die View die neuen Werte bindet: sonst stünde
        // die Roll einen Frame lang bei 0.
        live.show(
            &timeline.frame(self.clock.position()),
            &mut ShowCache::default(),
        );
        self.timeline = timeline;
        self.notes = notes;
        self.live = live;
        if let Driver::Threaded {
            display: Some(display),
            ..
        } = &self.driver
        {
            display.show(Shown {
                timeline: self.timeline.clone(),
                targets: self.live.clone(),
            });
        }
    }

    /// Öffnet eine MIDI-Datei. Ist sie nicht lesbar, bleibt der alte Song, mit Hinweis.
    pub fn open_song(&mut self, path: &Path) {
        match song::Song::load(path) {
            Ok(song) => {
                eprint!("{}: {}", path.display(), song.voice_summary());
                self.replace_song(song, title_of(path));
            }
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                self.song_notice = Some(format!("{} nicht geöffnet: {e}", title_of(path)));
            }
        }
    }

    /// Neuer Song: Wiedergabe stoppt, Position 0, neuer Vorschlag. Tempo bleibt. Im Fenster
    /// startet ein neuer Audio-Stream (siehe [`Self::start_audio_loading`]).
    fn replace_song(&mut self, song: song::Song, title: String) {
        self.clock.pause();
        self.clock.seek(0.0);
        self.song = Arc::new(song);
        self.song_title = title;
        self.song_notice = None;
        self.mix = mix::suggest_mix(&self.song.voices);
        self.chords = Arc::new(song_chords(&self.song));
        if let Driver::Threaded { switch, .. } = &self.driver {
            // Stumm weiter, bis der neue Stream läuft: Die alte AudioClock spielte noch den
            // alten Song. Sie (und ihr Stream) fällt hier, im UI-Thread.
            switch.switch_to(Arc::new(WallClock::new()));
            self.start_audio_loading(self.wake.clone());
        }
        self.rebuild_view_data();
        self.clock_changed();
    }

    /// Startet im Hintergrund: SoundFont laden (falls noch nicht geschehen) und einen Stream für
    /// den aktuellen Song öffnen. Nur im Fenster. Ein laufendes Laden für einen vorigen Song
    /// wird verworfen (sein `Reply` fällt). `wake` erzwingt einen Frame, wenn es fertig ist;
    /// dann holt `poll` das Ergebnis ab.
    fn start_audio_loading(&mut self, wake: Option<Waker>) {
        if !matches!(self.driver, Driver::Threaded { .. }) {
            return;
        }
        let song = self.song.clone();
        let font = self.font.clone();
        if font.is_none() {
            self.audio_notice = Some(LOADING_NOTICE.to_string());
        }
        let cli = arg_value("--soundfont").map(PathBuf::from);
        match rune::task::spawn_reply("audio", wake, move || load_audio(&song, font, cli)) {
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
            self.font = Some(output.font);
            output.clock as Arc<dyn Clock>
        });
        self.install_clock(clock);
    }

    /// Ton da: auf die Audio-Uhr umschalten (an der aktuellen Position, Play/Pause und Tempo
    /// bleiben) und die Gains der stummen Stimmen hinterherschicken. Kein Ton: stumm weiter mit
    /// der Wanduhr, Grund als Hinweis.
    fn install_clock(&mut self, clock: Result<Arc<dyn Clock>, String>) {
        match clock {
            Ok(clock) => {
                if let Driver::Threaded { switch, .. } = &self.driver {
                    switch.switch_to(clock);
                }
                for (voice, m) in self.mix.iter().enumerate() {
                    if !m.audible {
                        self.clock.set_voice_gain(voice, m.gain());
                    }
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

/// Läuft im Hintergrund: SoundFont suchen und laden (wenn `font` noch fehlt), Stream starten.
/// Jeder Fehler wird ein lesbarer Grund, nie ein Panic.
fn load_audio(
    song: &song::Song,
    font: Option<audio::LoadedFont>,
    cli: Option<PathBuf>,
) -> AudioResult {
    let font = match font {
        Some(font) => font,
        None => {
            let path = audio::find_soundfont(cli.as_deref(), audio::soundfont_dir().as_deref())?;
            audio::load_soundfont(&path)?
        }
    };
    audio::start(song, font)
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
            eprint!("{path}: {}", song.voice_summary());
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
    let (song, title) = if sync_test {
        (song::Song::click_track(600), "Sync-Test".to_string())
    } else {
        let path = song_path();
        (load_song(&path), title_of(Path::new(&path)))
    };
    // Headless (Snapshots, Traces) nie Audio: deterministisch und ohne Soundkarte.
    let mut s = State::new(song, title, rune::is_headless());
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
            Shown {
                timeline: s.timeline.clone(),
                targets: s.live.clone(),
            },
            wake.clone(),
        ));
    }
    s.wake = Some(wake.clone());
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
            // test.mid: mitten in C-Dur, Am als Nächstes (mit `--song` ein anderer Song bei 17 s).
            ("chords", |s| s.seek(17.0)),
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

    const FORMAT0_SONG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test-format0.mid");

    fn test_state() -> State {
        State::new(load_song(DEFAULT_SONG), "test".into(), true)
    }

    fn runtime() -> Runtime<State> {
        let mut rt = Runtime::new(test_state(), ui::view, (960.0, 700.0), Env::new(true, 1.0));
        rt.poll = Some(poll);
        rt.hooks.on_key_capture = Some(on_key_capture);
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
        let state = State::new(load_song(DEFAULT_SONG), "test".into(), false);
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

    /// Eine Uhr wie die Audio-Uhr, die nur mitschreibt, welche Gains ankommen.
    struct GainClock {
        inner: VirtualClock,
        gains: std::sync::Mutex<Vec<(usize, f32)>>,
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
    }

    fn gain_clock() -> Arc<GainClock> {
        Arc::new(GainClock {
            inner: VirtualClock::new(),
            gains: Default::default(),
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

    #[test]
    fn speed_is_clamped_to_25_to_100_percent() {
        let mut s = test_state();
        s.set_speed_pct(10.0);
        assert_eq!(s.clock.speed(), 0.25);
        s.set_speed_pct(150.0);
        assert_eq!(s.clock.speed(), 1.0);
    }
}
