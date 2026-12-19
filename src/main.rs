//! myPiano – Schritt 11b: externes MIDI-Gerät als Klangquelle (`midi_out`), davor SoundFont-Auswahl
//! (`soundfonts`), MIDI-Keyboard und Warte-Modus.
//! Lädt einen Song, teilt ihn in Stimmen (Spur × Kanal), zeigt die sichtbaren Stimmen als
//! fallende Balken über einer Klaviatur passend zu ihrem Tonumfang und spielt die hörbaren über
//! eine SoundFont ab, mit Play/Pause (auch Leertaste), Zurück und Tempo-Regler. Der Ton ist die
//! Master-Clock (siehe `audio`). Songs öffnen per Button „Öffnen…“ oder Drag-and-drop. Über der
//! Klaviatur stehen der aktuelle und der nächste Akkord (vorab pro Schlag erkannt, `theory`).
//! Unter der Bedienleiste zeigt eine Fortschrittsleiste den ganzen Song mit Taktstrichen: Klick
//! oder Ziehen springt, Shift+Ziehen zieht einen Loop auf Takten auf. Tasten: A/B setzen Loop-
//! Beginn und -Ende, L schaltet den Loop, ← / → springen einen Takt. Stimmen, Tempo, Loop und
//! Position merkt sich die App pro Song (`library.json` in Application Support), ohne Datei
//! startet sie mit der Liste der zuletzt geöffneten Songs. Ein MIDI-Keyboard wird automatisch
//! verbunden (auch im Betrieb angesteckt): gespielte Tasten mit Kontur, richtiger Ton kurz grün,
//! falscher rot. W schaltet den Warte-Modus: Die Wiedergabe hält vor jeder Note der sichtbaren
//! Stimmen, bis du sie spielst.
//!
//! - `cargo run` öffnet das Fenster mit dem Startbildschirm, `--song PFAD` direkt einen Song
//! - `rune bundle` baut `target/bundle/myPiano.app` (Konfiguration in Cargo.toml), installieren
//!   mit `scripts/install.sh`. Im Bundle öffnen `.mid`/`.midi` per Finder in myPiano
//! - Klang: die im Menü am Gerät („Klangquelle“) gewählte `*.sf2` aus
//!   `~/Library/Application Support/myPiano/soundfonts/` (global oder pro Song), ohne Wahl die
//!   erste; `--soundfont PFAD.sf2` gilt, bis im Menü gewählt wird. Eine `.sf2` aufs Fenster
//!   ziehen fügt sie hinzu. Geladen wird im Hintergrund („Lädt Klänge…“), bis dahin und ohne
//!   SoundFont läuft die App stumm mit der Wanduhr; ein Wechsel spielt bis zum Umschalten mit
//!   der alten weiter
//! - Klangquelle MIDI-Ausgang: im selben Menü neben den SoundFonts (global oder pro Song), mit
//!   Latenz-Ausgleich pro Gerät; der Audio-Stream läuft still weiter und bleibt die Uhr
//! - `--sync-test`: Klick-Spur (ein Klick pro Sekunde) statt Song, druckt Puffer, Latenz und
//!   Latenz-Ausgleich (Klangquelle aus der Bibliothek, auch ein MIDI-Ausgang)
//! - `--chords`: druckt die erkannten Akkorde beim Laden (Takt:Schlag, Sekunde, Name)
//! - `cargo run -- --snap target/roll.png --scene later` rendert headless (ohne Audio), Größe per
//!   `--size 1440x900`; Scene `review` = 1:41 mit Loop (für Bohemian Rhapsody), `start` =
//!   Startbildschirm mit Beispielen, `keyboard` = MIDI-Keyboard (Fake) mit Warte-Modus und
//!   gedrückten Tasten. Headless ohne `--song`: `assets/midi/test.mid`, nie die
//!   echte Bibliothek

#![forbid(unsafe_code)]

mod audio;
mod bars;
mod display_clock;
mod icons;
mod input;
mod keys;
mod library;
mod menu;
mod midi_out;
mod playback;
mod practice;
mod song;
mod soundfonts;
mod style;
mod theory;
mod ui;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::Thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{AppHandle, AppSpec, Key, KeyEvent, Phase, Tx, Waker};

use bars::Bars;
use display_clock::{DisplayClock, InputSide, LiveTargets, Scrub, ShowCache, Shown, Timeline};
use input::{DeviceStatus, InputFeed, StatusSlot};
use library::store::Store;
use library::{Debounce, Globals, Library, SongKey, SongSettings};
use playback::{Clock, LoopSpan, SwitchClock, VirtualClock, WallClock};
use song::mix::{self, Preset, VoiceMix};
use theory::chords::ChordTimeline;

/// Vertikaler Maßstab der Notenrolle.
const PX_PER_SECOND: f32 = 110.0;

/// Song für Tests und headless Snapshots ohne `--song` (deterministisch). Im Fenster startet
/// die App ohne Datei mit dem Startbildschirm.
const DEFAULT_SONG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test.mid");

/// Titel in der Bedienleiste, solange kein Song offen ist.
const START_TITLE: &str = "myPiano";

/// Dateiendungen, die „Öffnen…“ und Drag-and-drop annehmen.
pub const MIDI_EXTENSIONS: [&str; 2] = ["mid", "midi"];
/// Was aufs Fenster fallen darf: MIDI-Dateien und SoundFonts.
pub const DROP_EXTENSIONS: [&str; 3] = ["mid", "midi", soundfonts::EXTENSION];

/// A note as the roll draws it (song seconds as `f32`).
pub struct RollNote {
    pub midi: u8,
    pub start: f32,
    pub duration: f32,
    pub voice: usize,
}

/// ← springt an den Anfang des vorigen Takts statt des aktuellen, wenn dieser erst so kurz
/// (Echtzeit-Sekunden) läuft.
const BACK_TOLERANCE_S: f64 = 0.25;

/// Hinweis, solange die SoundFont im Hintergrund lädt.
const LOADING_NOTICE: &str = "Lädt Klänge…";

/// Anfang des Hinweises, wenn die Bibliothek nicht geschrieben werden konnte.
const SAVE_FAILED: &str = "Einstellungen nicht gespeichert";

/// Hinweis, wenn das Keyboard im Warte-Modus abgezogen wurde.
const DEVICE_LOST: &str = "MIDI-Keyboard getrennt – Wiedergabe angehalten";

/// MIDI-Keyboard: Geräte, Warte-Modus, eigene Töne (siehe `input`, `practice`).
pub struct InputState {
    /// Geräte, wie der Watcher sie zuletzt gemeldet hat.
    pub status: DeviceStatus,
    /// Vom Watcher geschrieben, in `poll` gelesen (in Tests vom Test).
    pub slot: Arc<StatusSlot>,
    /// Ring der aktuellen Verbindung (im Fenster liest ihn die Display-Clock).
    pub feed: InputFeed,
    /// Headless: liest den Feed in `poll`. Im Fenster wandert er in `setup` in den
    /// Display-Clock-Thread.
    side: Option<InputSide>,
    /// Warte-Modus eingeschaltet (wirksam nur mit Gerät, siehe [`State::wait_active`]).
    pub wait_on: bool,
    /// „Meine Töne über die App spielen“ (global gespeichert), geteilt mit dem Leser.
    pub play_own: bool,
    sound: Arc<AtomicBool>,
    /// Hinweis (Gerät im Warte-Modus abgezogen).
    pub notice: Option<String>,
    /// Display-Clock-Thread, sobald er läuft: der Feed weckt ihn nach jedem Anschlag.
    display_thread: Arc<OnceLock<Thread>>,
    /// Gewähltes Keyboard (gespeichert), auch wenn es gerade fehlt.
    pub chosen: Option<String>,
}

impl InputState {
    fn new() -> InputState {
        let display_thread: Arc<OnceLock<Thread>> = Arc::default();
        let thread = display_thread.clone();
        let feed = InputFeed::new(Arc::new(move || {
            if let Some(t) = thread.get() {
                t.unpark();
            }
        }));
        let sound = Arc::new(AtomicBool::new(false));
        InputState {
            status: DeviceStatus::default(),
            slot: Arc::default(),
            side: Some(InputSide::new(feed.clone(), sound.clone())),
            feed,
            wait_on: false,
            play_own: false,
            sound,
            notice: None,
            display_thread,
            chosen: None,
        }
    }

    pub fn device(&self) -> Option<&str> {
        self.status.connected.as_deref()
    }
}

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
type AudioResult = Result<AudioReady, String>;

/// Laufender Ton für `install_audio`: Uhr, geladene SoundFont, fehlende Instrumente.
pub struct AudioReady {
    clock: Arc<dyn Clock>,
    /// Die SoundFont, mit der es klingt (`None`: ein MIDI-Ausgang).
    font: Option<audio::LoadedFont>,
    /// Der MIDI-Ausgang, an den es geht (`None`: eine SoundFont).
    output: Option<String>,
    missing: Vec<String>,
    description: String,
    /// Die echte Audio-Uhr (für `--sync-test`), in Tests keine.
    sync: Option<Arc<audio::AudioClock>>,
}

/// Startet den Ton für einen Song mit einer geladenen SoundFont. Im Fenster
/// [`start_audio_output`], in Tests eine Fake-Uhr (nie ein echtes Audiogerät).
type AudioStarter = fn(&song::Song, audio::LoadedFont) -> AudioResult;

fn start_audio_output(song: &song::Song, font: audio::LoadedFont) -> AudioResult {
    let out = audio::start(song, font)?;
    Ok(AudioReady {
        clock: out.clock.clone(),
        font: Some(out.font),
        output: None,
        missing: out.missing,
        description: out.description,
        sync: Some(out.clock),
    })
}

/// Startet den Ton für einen Song an einem MIDI-Ausgang (Portname). Im Fenster
/// [`start_midi_output`], in Tests eine Fake-Uhr (nie ein echtes Gerät).
type MidiStarter = fn(&song::Song, &str) -> AudioResult;

fn start_midi_output(song: &song::Song, port: &str) -> AudioResult {
    let out = audio::start_midi(song, port, midi_out::open_port)?;
    Ok(AudioReady {
        clock: out.clock.clone(),
        font: None,
        output: Some(port.to_owned()),
        missing: Vec::new(),
        description: out.description,
        sync: Some(out.clock),
    })
}

/// Hinweis, wenn der MIDI-Ausgang verschwindet (bleibt bis zum nächsten Play oder einer Wahl).
fn output_lost_notice(port: &str) -> String {
    format!("MIDI-Ausgang „{port}“ getrennt – Wiedergabe angehalten, zurück auf die SoundFont")
}

/// Stufen im Untermenü „Latenz-Ausgleich“ (ms), dazu ±1 ms.
pub const LATENCY_STEPS_MS: [u32; 14] = [0, 5, 10, 15, 20, 25, 30, 40, 50, 60, 80, 100, 150, 200];

/// Wie lange der Hinweis zur Klangquelle stehen bleibt (Sekunden).
const FONT_NOTICE_S: f64 = 6.0;

/// Woher die SoundFont für den nächsten Stream kommt.
enum FontSource {
    /// Schon geladen (gleicher Pfad): nur ein neuer Stream.
    Reuse(audio::LoadedFont),
    Path(PathBuf),
    /// Hinzufügen: erst lesen (nur gültige SF2 kommen in den Ordner), dann hineinkopieren.
    Import {
        src: PathBuf,
        dir: PathBuf,
    },
    /// Externes Gerät: dieser MIDI-Ausgang (Portname).
    Midi(String),
    /// Keine da: der Grund.
    Missing(String),
}

/// Was der laufende Ladevorgang ist (für Hinweise und Rückfall bei Fehlern).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoadKind {
    /// Erster Ton oder neuer Song: Bis dahin ist es still.
    Start,
    /// Andere SoundFont, während die alte spielt.
    Switch,
    /// SoundFont hinzufügen (Dialog oder Drag-and-drop) und gleich nehmen.
    Import,
}

/// Klangquelle (Schritt 11a): SoundFonts im Ordner, Wahl global und pro Song, Hinweis.
pub struct FontState {
    /// `soundfonts/` neben der Bibliothek. `None` ohne Bibliotheksordner (headless).
    pub dir: Option<PathBuf>,
    /// Inhalt des Ordners (neu gelesen beim Öffnen des Menüs und nach jedem Laden).
    pub files: Vec<soundfonts::FontFile>,
    /// Globale Wahl (Dateiname).
    pub global: Option<String>,
    /// Eigene Wahl des offenen Songs („Nur für diesen Song“).
    pub song: Option<String>,
    /// `--soundfont PFAD`: gilt, bis im Menü gewählt wird.
    pub cli: Option<PathBuf>,
    /// Lädt gerade (Dateiname, fürs Menü), und was für ein Laden das ist.
    pub loading: Option<String>,
    load_kind: LoadKind,
    /// Wartet auf den nächsten Ladevorgang: diese Datei hinzufügen.
    import: Option<PathBuf>,
    /// Fehlende Instrumente oder ein Fehler beim Wechsel/Hinzufügen. Verschwindet nach
    /// [`FONT_NOTICE_S`] (`notice_until`, in `poll` gesetzt).
    pub notice: Option<String>,
    notice_until: Option<f64>,
    /// „Ordner im Finder zeigen“ (in Tests ersetzt, nie ein echter Finder).
    reveal: fn(&Path) -> Result<(), String>,
    // ─────────── MIDI-Ausgang als Klangquelle (Schritt 11b) ───────────
    /// Globale Wahl eines MIDI-Ausgangs (Portname), gilt vor `global`.
    pub global_out: Option<String>,
    /// Eigene Wahl des Songs: MIDI-Ausgang (gilt vor `song`).
    pub song_out: Option<String>,
    /// Latenz-Ausgleich pro Ausgang (Portname, ms).
    pub latency_ms: Vec<(String, f64)>,
}

/// Was spielen soll bzw. gerade spielt.
#[derive(Debug, Clone, PartialEq)]
enum Sound {
    Font(PathBuf),
    Midi(String),
}

impl FontState {
    fn new() -> FontState {
        FontState {
            dir: None,
            files: Vec::new(),
            global: None,
            song: None,
            cli: arg_value("--soundfont").map(PathBuf::from),
            loading: None,
            load_kind: LoadKind::Start,
            import: None,
            notice: None,
            notice_until: None,
            reveal: soundfonts::reveal,
            global_out: None,
            song_out: None,
            latency_ms: Vec::new(),
        }
    }

    /// „Nur für diesen Song“ ist an.
    pub fn own(&self) -> bool {
        self.song.is_some() || self.song_out.is_some()
    }

    /// Der gewählte MIDI-Ausgang (des Songs bzw. global), wenn einer gewählt ist.
    pub fn wanted_output(&self) -> Option<&str> {
        if self.own() {
            self.song_out.as_deref()
        } else {
            self.global_out.as_deref()
        }
    }

    /// Einen MIDI-Ausgang wählen (für den Song, wenn er eine eigene Wahl hat, sonst global). Die
    /// SoundFont bleibt als Rückfall gemerkt.
    fn choose_output(&mut self, port: String) {
        if self.own() {
            if self.song.is_none() {
                self.song = self.wanted_file().map(|f| f.name.clone());
            }
            self.song_out = Some(port);
        } else {
            self.global_out = Some(port);
        }
    }

    /// Zurück auf die SoundFont (Gerät weg oder nicht zu öffnen).
    fn drop_output(&mut self) {
        if self.song_out.take().is_none() {
            self.global_out = None;
        }
    }

    /// Latenz-Ausgleich eines Ausgangs (ms), 0 ohne Eintrag.
    pub fn latency(&self, port: &str) -> f64 {
        self.latency_ms
            .iter()
            .find(|(n, _)| n == port)
            .map_or(0.0, |(_, ms)| *ms)
    }

    fn set_latency(&mut self, port: &str, ms: f64) {
        let ms = ms.clamp(0.0, library::MAX_LATENCY_MS).round();
        match self.latency_ms.iter_mut().find(|(n, _)| n == port) {
            Some(e) => e.1 = ms,
            None => self.latency_ms.push((port.to_owned(), ms)),
        }
    }

    /// Was spielen soll: ein gewählter Ausgang, sonst `--soundfont`, sonst die gewählte (bzw.
    /// erste) SoundFont.
    fn wanted_sound(&self) -> Option<Sound> {
        if let Some(port) = self.wanted_output() {
            return Some(Sound::Midi(port.to_owned()));
        }
        self.cli
            .clone()
            .or_else(|| self.wanted_file().map(|f| f.path.clone()))
            .map(Sound::Font)
    }

    /// Gewählter Name: die des Songs, sonst die globale.
    pub fn wanted(&self) -> Option<&str> {
        self.song.as_deref().or(self.global.as_deref())
    }

    /// Die Datei, die spielen soll (gewählt, sonst die erste im Ordner).
    pub fn wanted_file(&self) -> Option<&soundfonts::FontFile> {
        soundfonts::pick(&self.files, self.wanted())
    }

    pub fn refresh(&mut self) {
        self.files = self
            .dir
            .as_deref()
            .map(soundfonts::list)
            .unwrap_or_default();
    }

    fn set_notice(&mut self, notice: Option<String>) {
        self.notice = notice;
        self.notice_until = None;
    }

    /// SoundFont wählen: für den Song, wenn er eine eigene Wahl hat, sonst global. Ein
    /// gewählter MIDI-Ausgang gilt dann nicht mehr.
    fn choose(&mut self, name: String) {
        self.cli = None;
        if self.own() {
            self.song = Some(name);
            self.song_out = None;
        } else {
            self.global = Some(name);
            self.global_out = None;
        }
    }
}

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
    /// Seitenleiste per Button auf- oder zugeklappt (siehe [`sidebar_open`]). Die View vergisst
    /// die Wahl, sobald das Fenster die Schwelle überquert ([`State::sidebar_open_at`]), daher
    /// `Cell`.
    pub sidebar_choice: Cell<Option<SidebarChoice>>,
    pub speed_pct: f32,
    /// Hinweis, wenn (noch) kein Ton läuft: „Lädt Klänge…“ oder der Grund.
    pub audio_notice: Option<String>,
    /// Hinweis, wenn eine Datei nicht geöffnet werden konnte.
    pub song_notice: Option<String>,
    /// Geladene SoundFont, für den Stream des nächsten Songs.
    font: Option<audio::LoadedFont>,
    /// Klangquelle: SoundFonts im Ordner und Wahl.
    pub fonts: FontState,
    /// Startet den Ton (in Tests ersetzt).
    starter: AudioStarter,
    /// Startet den Ton an einem MIDI-Ausgang (in Tests ersetzt).
    midi_starter: MidiStarter,
    /// Der MIDI-Ausgang, der gerade spielt (`None`: SoundFont oder still).
    pub output: Option<String>,
    /// Hinweis zum MIDI-Ausgang (getrennt, nicht zu öffnen). Verschwindet mit Play oder einer
    /// neuen Wahl.
    pub output_notice: Option<String>,
    /// Spielt gerade eine Audio-Uhr (sonst Wand- oder virtuelle Uhr, still)?
    audio_live: bool,
    /// Läuft gerade: SoundFont laden und Stream starten (`rune::task::spawn_reply`).
    audio_load: Option<rune::task::Reply<AudioResult>>,
    /// Aus `setup` (nur im Fenster): erzwingt einen Frame, wenn Hintergrundarbeit fertig ist.
    /// `None` heißt auch: `setup` lief noch nicht (siehe [`State::replace_song`]).
    wake: Option<Waker>,
    /// `--sync-test`: Messwerte drucken, sobald der Ton läuft.
    sync_test: bool,
    /// Zählt `view()`-Aufrufe (Test: keine Rebuilds während der Wiedergabe).
    pub view_builds: Cell<u32>,
    /// Taktgrenzen des Songs (Loop-Raster, Sprünge um einen Takt, Taktstriche).
    pub bars: Arc<Bars>,
    /// Loop A–B, auch wenn er aus ist (dann blass auf der Leiste).
    pub loop_range: Option<LoopSpan>,
    pub loop_on: bool,
    /// Loop, der gerade mit Shift+Ziehen aufgezogen wird (noch nicht an der Uhr).
    pub loop_preview: Option<LoopSpan>,
    /// Vorschau-Position beim Ziehen auf der Leiste (geteilt mit der Display-Clock).
    pub scrub: Scrub,
    // ─────────── Bibliothek (siehe `library`) ───────────
    /// Einstellungen aller Songs und die Liste „Zuletzt geöffnet“, immer im Speicher.
    pub library: Library,
    /// Wohin die Bibliothek geschrieben wird. `None`: nur im Speicher (headless, Tests, oder
    /// eine unlesbare Datei, die nicht gesichert werden konnte).
    store: Option<Store>,
    /// Schlüssel des offenen Songs (`None` auf dem Startbildschirm und beim Sync-Test).
    song_key: Option<SongKey>,
    /// Zuletzt in die Bibliothek übernommener Stand (siehe [`State::persist`]).
    persisted: Persisted,
    /// Bibliothek hat sich geändert, ohne dass `persisted` es merkt (Song geöffnet, Liste).
    library_dirty: bool,
    save_debounce: Debounce,
    /// Hinweis zur Bibliothek (Datei kaputt und gesichert, Speichern gescheitert).
    pub library_notice: Option<String>,
    /// Ohne Datei gestartet: Der Roll-Bereich zeigt die zuletzt geöffneten Songs.
    pub start_screen: bool,
    /// Liste „Zuletzt geöffnet“ für Startbildschirm und Menü (siehe [`State::refresh_recent`]).
    pub recent: Vec<RecentItem>,
    /// Im Fenster: ersetzt das native Menü, wenn sich die Liste ändert.
    menu: Option<AppHandle<State>>,
    /// MIDI-Keyboard und Warte-Modus.
    pub input: InputState,
}

/// Ein Eintrag der Liste „Zuletzt geöffnet“, fertig für die Anzeige.
#[derive(Debug, Clone, PartialEq)]
pub struct RecentItem {
    pub key: SongKey,
    pub title: String,
    pub path: PathBuf,
    /// „4:06 · zuletzt geübt vor 3 Tagen“
    pub detail: String,
    /// Datei liegt nicht mehr unter `path`.
    pub missing: bool,
}

/// Was gespeichert wird, wie es zuletzt in die Bibliothek ging. [`State::persist`] vergleicht
/// es nach jedem Handler mit dem aktuellen Stand (ohne Allokation).
#[derive(Debug, Clone, Default, PartialEq)]
struct Persisted {
    mix: Vec<VoiceMix>,
    speed_pct: f32,
    loop_range: Option<LoopSpan>,
    loop_on: bool,
    position_s: f64,
    note_names: bool,
    sidebar: Option<SidebarChoice>,
    play_own: bool,
    font_global: Option<String>,
    font_song: Option<String>,
    out_global: Option<String>,
    out_song: Option<String>,
    latency_ms: Vec<(String, f64)>,
    keyboard: Option<String>,
}

impl Persisted {
    /// Gleich dem aktuellen Stand? Die Position zählt nur bei Pause: Während der Wiedergabe
    /// ändert sie sich jeden Frame.
    fn matches(&self, s: &State) -> bool {
        self.mix == s.mix
            && self.speed_pct == s.speed_pct
            && self.loop_range == s.loop_range
            && self.loop_on == s.loop_on
            && self.note_names == s.show_note_names
            && self.sidebar == s.sidebar_choice.get()
            && self.play_own == s.input.play_own
            && self.font_global == s.fonts.global
            && self.font_song == s.fonts.song
            && self.out_global == s.fonts.global_out
            && self.out_song == s.fonts.song_out
            && self.latency_ms == s.fonts.latency_ms
            && self.keyboard == s.input.chosen
            && (s.clock.is_playing() || self.position_s == s.clock.position())
    }

    /// Aktuellen Stand übernehmen (`mix` ohne neue Allokation, wenn die Länge passt).
    fn capture(&mut self, s: &State) {
        self.mix.clone_from(&s.mix);
        self.speed_pct = s.speed_pct;
        self.loop_range = s.loop_range;
        self.loop_on = s.loop_on;
        self.note_names = s.show_note_names;
        self.sidebar = s.sidebar_choice.get();
        self.play_own = s.input.play_own;
        self.font_global.clone_from(&s.fonts.global);
        self.font_song.clone_from(&s.fonts.song);
        self.out_global.clone_from(&s.fonts.global_out);
        self.out_song.clone_from(&s.fonts.song_out);
        self.latency_ms.clone_from(&s.fonts.latency_ms);
        self.keyboard.clone_from(&s.input.chosen);
        if !s.clock.is_playing() {
            self.position_s = s.clock.position();
        }
    }
}

/// Jetzt in Unix-Sekunden (für „zuletzt geöffnet“).
fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Was beim Ziehen auf der Fortschrittsleiste passiert.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProgressDrag {
    pub phase: Phase,
    /// Position auf der Leiste, 0 = Songanfang, 1 = Songende (wird geklemmt).
    pub at: f32,
    /// Anteil, an dem die Geste begann.
    pub start: f32,
    /// Shift beim Drücken: Loop aufziehen statt springen.
    pub shift: bool,
    pub cancelled: bool,
}

/// Die Seitenleiste per Button auf- oder zugeklappt, bei schmalem oder breitem Fenster.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SidebarChoice {
    pub open: bool,
    /// Fenster beim Klick schmal (< [`style::NARROW_W`]).
    pub narrow: bool,
}

/// Ist die Seitenleiste bei dieser Fensterbreite offen? Ohne Wahl: offen ab
/// [`style::NARROW_W`], darunter eingeklappt. Eine Wahl per Button gilt, solange das Fenster
/// auf derselben Seite der Schwelle bleibt; zieht man es darüber, gilt wieder die Automatik
/// (wird es schmal, klappt die Leiste also zu, auch wenn sie vorher von Hand offen war).
pub fn sidebar_open(window_w: f32, choice: Option<SidebarChoice>) -> bool {
    let narrow = style::is_narrow(window_w);
    match choice {
        Some(c) if c.narrow == narrow => c.open,
        _ => !narrow,
    }
}

/// Farbe einer Stimme in Roll und Glow.
fn voice_color(voice: usize) -> rune::Color {
    style::rgb(style::voice_rgb(voice))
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
        let bars = Arc::new(Bars::of(&song));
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
            sidebar_choice: Cell::new(None),
            speed_pct: 100.0,
            audio_notice,
            song_notice: None,
            font: None,
            fonts: FontState::new(),
            starter: start_audio_output,
            midi_starter: start_midi_output,
            output: None,
            output_notice: None,
            audio_live: false,
            audio_load: None,
            wake: None,
            sync_test: false,
            view_builds: Cell::new(0),
            bars,
            loop_range: None,
            loop_on: false,
            loop_preview: None,
            scrub: Scrub::default(),
            library: Library::default(),
            store: None,
            song_key: None,
            persisted: Persisted::default(),
            library_dirty: false,
            save_debounce: Debounce::new(library::SAVE_DELAY_S),
            library_notice: None,
            start_screen: false,
            recent: Vec::new(),
            menu: None,
            input: InputState::new(),
        };
        s.clock_changed();
        s
    }

    /// Startbildschirm: leerer Song, die Liste „Zuletzt geöffnet“ im Roll-Bereich.
    fn start_screen_state(headless: bool) -> State {
        let mut s = State::new(song::Song::empty(), START_TITLE.into(), headless);
        s.start_screen = true;
        s
    }

    /// Scene `start`: Startbildschirm mit festen Beispielen (der letzte nicht gefunden), ohne
    /// Bibliothek und ohne Dateizugriff.
    fn show_sample_start_screen(&mut self) {
        self.song_key = None;
        self.replace_song(song::Song::empty(), START_TITLE.into(), None);
        self.start_screen = true;
        let sample = |i: usize, title: &str, detail: &str, missing: bool| RecentItem {
            key: SongKey(format!("beispiel-{i}")),
            title: title.into(),
            path: PathBuf::from(format!("/Noten/{title}.mid")),
            detail: detail.into(),
            missing,
        };
        self.recent = vec![
            sample(
                0,
                "Queen - Bohemian Rhapsody",
                "5:55 · zuletzt geübt gerade eben",
                false,
            ),
            sample(1, "Für Elise", "2:54 · zuletzt geübt gestern", false),
            sample(
                2,
                "Gymnopédie No. 1",
                "3:20 · zuletzt geübt vor 3 Tagen",
                false,
            ),
            sample(
                3,
                "Ein sehr langer Songtitel, der in der Liste gekürzt werden muss",
                "4:06 · zuletzt geübt vor 2 Wochen",
                false,
            ),
            sample(4, "Alte Etüde", "1:12 · zuletzt geübt vor 3 Monaten", true),
        ];
    }

    /// Bibliothek übernehmen (beim Start): globale Einstellungen anwenden, Liste bauen. Ab
    /// jetzt gilt der Stand als gespeichert.
    fn attach_library(&mut self, library: Library, store: Option<Store>, notice: Option<String>) {
        self.show_note_names = library.globals.note_names;
        self.sidebar_choice.set(library.globals.sidebar);
        self.set_play_own(library.globals.play_own_notes);
        self.fonts.global = library.globals.soundfont.clone();
        self.fonts.global_out = library.globals.midi_out.clone();
        self.fonts.latency_ms = library.globals.midi_latency_ms.clone();
        self.input.chosen = library.globals.keyboard.clone();
        self.input.slot.choose(library.globals.keyboard.clone());
        if let Some(store) = &store
            && self.fonts.dir.is_none()
        {
            self.fonts.dir = Some(store.dir().join("soundfonts"));
        }
        self.fonts.refresh();
        self.library = library;
        self.store = store;
        self.library_notice = notice;
        self.capture_persisted();
        self.refresh_recent();
    }

    // ─────────── Bibliothek ───────────

    /// Einstellungen des offenen Songs, mit der Position `position_s`.
    fn song_settings(&self, position_s: f64) -> SongSettings {
        SongSettings {
            voices: library::voice_settings(&self.song.voices, &self.mix),
            speed_pct: self.speed_pct,
            loop_span: self.loop_range,
            loop_on: self.loop_on,
            position_s,
            soundfont: self.fonts.song.clone(),
            midi_out: self.fonts.song_out.clone(),
        }
    }

    /// Aktuellen Stand in die Bibliothek übernehmen (nur im Speicher).
    fn commit(&mut self, position_s: f64) {
        if let Some(key) = self.song_key.clone() {
            let settings = self.song_settings(position_s);
            self.library.update(&key, settings);
        }
        self.library.globals = Globals {
            note_names: self.show_note_names,
            sidebar: self.sidebar_choice.get(),
            play_own_notes: self.input.play_own,
            soundfont: self.fonts.global.clone(),
            midi_out: self.fonts.global_out.clone(),
            midi_latency_ms: self.fonts.latency_ms.clone(),
            keyboard: self.input.chosen.clone(),
        };
    }

    /// Aktuellen Stand als gespeichert merken.
    fn capture_persisted(&mut self) {
        let mut persisted = std::mem::take(&mut self.persisted);
        persisted.capture(self);
        self.persisted = persisted;
    }

    /// Läuft in jedem `poll`: Hat sich seit dem letzten Mal etwas geändert, geht es in die
    /// Bibliothek, und die Datei wird [`library::SAVE_DELAY_S`] nach der letzten Änderung
    /// geschrieben (`wake_after`, kein Timer-Thread). Gibt `true` zurück, wenn sich ein
    /// Hinweis geändert hat (View neu).
    fn persist(&mut self, t: f64, tx: &mut Tx) -> bool {
        if self.library_dirty || !self.persisted.matches(self) {
            self.library_dirty = false;
            self.capture_persisted();
            self.commit(self.persisted.position_s);
            self.save_debounce.poke(t);
        }
        if self.save_debounce.fire(t) {
            return self.save_library();
        }
        if let Some(due) = self.save_debounce.due() {
            tx.wake_after(Duration::from_secs_f64((due - t).max(0.0)));
        }
        false
    }

    /// Beim Beenden: aktueller Stand (Position auch während der Wiedergabe) sofort schreiben.
    pub fn save_now(&mut self) {
        let position = self.clock.position();
        self.capture_persisted();
        self.commit(position);
        self.save_debounce.cancel();
        self.save_library();
    }

    /// Bibliothek schreiben (ohne `Store` nichts). `true`, wenn sich der Hinweis geändert hat.
    fn save_library(&mut self) -> bool {
        let Some(store) = &self.store else {
            return false;
        };
        let next = match store.save(&self.library) {
            Ok(()) => self
                .library_notice
                .clone()
                .filter(|n| !n.starts_with(SAVE_FAILED)),
            Err(e) => {
                eprintln!("{}: {e}", store.file().display());
                Some(format!("{SAVE_FAILED}: {e}"))
            }
        };
        let changed = next != self.library_notice;
        self.library_notice = next;
        changed
    }

    /// Liste „Zuletzt geöffnet“ neu bauen (prüft, ob die Dateien noch da sind) und ins Menü.
    fn refresh_recent(&mut self) {
        let now = unix_now();
        self.recent = self
            .library
            .recent(library::RECENT_LEN)
            .into_iter()
            .map(|e| RecentItem {
                key: e.key.clone(),
                title: e.title.clone(),
                path: e.path.clone(),
                detail: format!(
                    "{} · zuletzt geübt {}",
                    display_clock::format_time(e.duration_s.ceil() as u32),
                    library::ago(now, e.last_opened)
                ),
                missing: !e.path.is_file(),
            })
            .collect();
        self.update_menu();
    }

    /// Menü Ablage mit der aktuellen Liste. Vor dem Start der App (aus `init`) lehnt Rune ab
    /// (`NotRunning`); `setup` ruft es deshalb noch einmal.
    fn update_menu(&self) {
        if let Some(handle) = &self.menu
            && let Err(e) = handle.set_menu(menu::items(&self.recent))
            && !matches!(e, rune::MenuError::NotRunning)
        {
            eprintln!("Menü: {e:?}");
        }
    }

    /// „Entfernen“: Song aus der Liste (seine Einstellungen bleiben).
    pub fn forget_recent(&mut self, key: &SongKey) {
        self.library.forget_recent(key);
        self.library_dirty = true;
        self.refresh_recent();
    }

    /// „Liste leeren“ (Einstellungen bleiben).
    pub fn clear_recent(&mut self) {
        self.library.clear_recent();
        self.library_dirty = true;
        self.refresh_recent();
    }

    /// Gespeicherte Einstellungen auf den gerade geladenen Song anwenden: Stimmen per ID (neue
    /// mit Vorschlag), Tempo, Loop und Position, soweit sie in den Song passen.
    fn apply_settings(&mut self, saved: &SongSettings) {
        self.fonts.song = saved.soundfont.clone();
        self.fonts.song_out = saved.midi_out.clone();
        self.mix = library::restore_mix(&self.song.voices, &saved.voices);
        self.speed_pct = saved.speed_pct.clamp(25.0, 100.0);
        self.clock.set_speed(f64::from(self.speed_pct) / 100.0);
        let grid_end = self
            .bars
            .starts()
            .last()
            .copied()
            .unwrap_or(self.song.duration_s);
        self.loop_range = library::fitting_loop(saved.loop_span, grid_end);
        self.loop_on = saved.loop_on && self.loop_range.is_some();
        self.clock.seek(library::fitting_position(
            saved.position_s,
            self.song.duration_s,
        ));
        self.clock.set_loop(self.active_loop());
        if let Some(l) = self.active_loop()
            && self.clock.position() >= l.end
        {
            self.clock.seek(l.start);
        }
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

    /// Setzt die Live-Werte direkt für die angezeigte Position (ohne Thread).
    fn show_now(&self) {
        let frame = self.timeline.frame(self.shown_position());
        self.live.show(&frame, &mut ShowCache::default());
    }

    /// Was die Anzeige zeigt: beim Ziehen die Vorschau, sonst die Uhr.
    pub fn shown_position(&self) -> f64 {
        self.scrub.position(self.clock.as_ref())
    }

    // ─────────── Loop & Sprünge ───────────

    /// Der Loop, der an der Uhr gilt.
    pub fn active_loop(&self) -> Option<LoopSpan> {
        self.loop_range.filter(|_| self.loop_on)
    }

    /// Loop-Einstellung an die Uhr geben. Liegt die Position hinter einem eingeschalteten
    /// Loop, springt sie auf A (sonst griffe er nicht, siehe [`LoopSpan`]).
    fn apply_loop(&mut self) {
        let span = self.active_loop();
        self.clock.set_loop(span);
        if let Some(l) = span
            && self.clock.position() >= l.end
        {
            self.clock.seek(l.start);
        }
        self.clock_changed();
    }

    pub fn set_loop(&mut self, span: Option<LoopSpan>, on: bool) {
        self.loop_range = span;
        self.loop_on = on && span.is_some();
        self.apply_loop();
    }

    /// Taste A: Loop-Beginn auf den nächsten Takt. Ohne Loop: ein Takt lang und noch aus (man
    /// spielt weiter bis zum Ende der Passage und drückt B).
    pub fn mark_loop_start(&mut self) {
        let a = self.bars.nearest(self.clock.position());
        let end = match self.loop_range {
            Some(l) if l.end > a => Some(l.end),
            _ => self.bars.next(a),
        };
        if let Some(span) = end.and_then(|end| LoopSpan::new(a, end)) {
            self.set_loop(Some(span), self.loop_on);
        }
    }

    /// Taste B: Loop-Ende auf den nächsten Takt (mindestens ein Takt hinter A), Loop an.
    pub fn mark_loop_end(&mut self) {
        let mut b = self.bars.nearest(self.clock.position());
        let a = match self.loop_range {
            Some(l) => l.start,
            None => self.bars.prev(b).unwrap_or(0.0),
        };
        if b <= a {
            match self.bars.next(a) {
                Some(next) => b = next,
                None => return,
            }
        }
        if let Some(span) = LoopSpan::new(a, b) {
            self.set_loop(Some(span), true);
        }
    }

    /// Taste L: Loop an/aus. Ohne Loop: Loop über den aktuellen Takt.
    pub fn toggle_loop(&mut self) {
        match self.loop_range {
            Some(span) => self.set_loop(Some(span), !self.loop_on),
            None => {
                let bar = self.bars.bar_at(self.clock.position());
                self.set_loop(bar, true);
            }
        }
    }

    /// ←: an den Anfang des Takts, kurz danach an den des vorigen.
    pub fn bar_back(&mut self) {
        let tolerance = BACK_TOLERANCE_S * self.clock.speed();
        let target = self.bars.back_target(self.clock.position(), tolerance);
        self.seek(target);
    }

    /// →: an den Anfang des nächsten Takts.
    pub fn bar_forward(&mut self) {
        if let Some(target) = self.bars.next(self.clock.position()) {
            self.seek(target.min(self.timeline.duration_s));
        }
    }

    fn progress_time(&self, at: f32) -> f64 {
        f64::from(at.clamp(0.0, 1.0)) * self.timeline.duration_s
    }

    /// Ziehen auf der Fortschrittsleiste. Ohne Shift folgt die Anzeige der Maus (Vorschau), die
    /// Uhr bekommt erst beim Loslassen ein Seek; ein Klick ist dasselbe ohne Bewegung. Mit
    /// Shift wird ein Loop auf Takten aufgezogen und beim Loslassen eingeschaltet. Abgebrochen
    /// (Escape): nichts ändert sich. Gibt `true` zurück, wenn sich nur Live-Werte geändert
    /// haben (kein View-Rebuild nötig).
    pub fn progress_drag(&mut self, drag: ProgressDrag) -> bool {
        let t = self.progress_time(drag.at);
        if drag.shift {
            let span = self.bars.span_around(self.progress_time(drag.start), t);
            match drag.phase {
                Phase::Down | Phase::Move => self.loop_preview = span,
                Phase::Up => {
                    self.loop_preview = None;
                    if !drag.cancelled && span.is_some() {
                        self.set_loop(span, true);
                    }
                }
            }
            return false;
        }
        match drag.phase {
            Phase::Down | Phase::Move => {
                self.scrub.set(Some(t));
                self.clock_changed();
                true
            }
            Phase::Up => {
                self.scrub.set(None);
                if drag.cancelled {
                    self.clock_changed();
                } else {
                    self.seek(t);
                }
                true
            }
        }
    }

    pub fn toggle_play(&mut self) {
        if self.start_screen {
            return;
        }
        self.input.notice = None;
        self.output_notice = None;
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

    /// Seitenleiste umschalten, ausgehend von dem, was bei `window_w` gerade zu sehen ist.
    pub fn toggle_sidebar(&mut self, window_w: f32) {
        self.sidebar_choice.set(Some(SidebarChoice {
            open: !sidebar_open(window_w, self.sidebar_choice.get()),
            narrow: style::is_narrow(window_w),
        }));
    }

    /// Für die View: Ist die Seitenleiste bei `window_w` offen? Hat das Fenster seit der Wahl
    /// die Schwelle überquert, wird die Wahl vergessen (danach gilt wieder die Automatik, auch
    /// wenn das Fenster zurückkommt).
    pub fn sidebar_open_at(&self, window_w: f32) -> bool {
        let choice = self.sidebar_choice.get();
        if choice.is_some_and(|c| c.narrow != style::is_narrow(window_w)) {
            self.sidebar_choice.set(None);
        }
        sidebar_open(window_w, self.sidebar_choice.get())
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
        // Andere sichtbare Stimmen oder neuer Song: andere Haltepunkte.
        self.apply_wait();
    }

    // ─────────── MIDI-Keyboard & Warte-Modus ───────────

    /// Wirkt der Warte-Modus gerade? Eingeschaltet, ein Gerät ist verbunden, ein Song offen.
    pub fn wait_active(&self) -> bool {
        self.input.wait_on && self.input.device().is_some() && !self.start_screen
    }

    /// Warte-Plan der sichtbaren Stimmen an die Uhr (oder keinen).
    fn apply_wait(&mut self) {
        let plan = self
            .wait_active()
            .then(|| Arc::new(self.timeline.wait_plan()));
        self.clock.set_wait(plan);
        self.clock_changed();
    }

    /// Taste W und Schalter: Warte-Modus an/aus. Ohne Gerät nichts (der Schalter ist dann
    /// ausgegraut).
    pub fn toggle_wait(&mut self) {
        if self.input.device().is_none() {
            return;
        }
        self.input.wait_on = !self.input.wait_on;
        if !self.input.wait_on {
            self.input.notice = None;
        }
        self.apply_wait();
    }

    pub fn set_play_own(&mut self, on: bool) {
        self.input.play_own = on;
        self.input.sound.store(on, Ordering::Relaxed);
    }

    /// Gerät aus dem Popup-Menü (Name).
    pub fn choose_device(&mut self, name: &str) {
        self.input.slot.choose(Some(name.to_owned()));
    }

    /// Neuer Gerätestand vom Watcher (in `poll`). Gerät weg, während der Warte-Modus wirkt:
    /// Wiedergabe anhalten und Hinweis. `true`, wenn sich etwas geändert hat (View neu).
    fn poll_devices(&mut self) -> bool {
        let Some(status) = self.input.slot.take_change() else {
            return false;
        };
        let was_waiting = self.wait_active();
        self.input.chosen.clone_from(&status.chosen);
        let lost = self
            .output
            .clone()
            .filter(|port| !status.outputs.contains(port));
        self.input.status = status;
        if let Some(port) = lost {
            self.output_lost(&port);
        }
        if self.input.device().is_some() {
            self.input.notice = None;
        } else if was_waiting {
            if self.clock.is_playing() {
                self.clock.pause();
            }
            self.input.notice = Some(DEVICE_LOST.into());
        }
        self.apply_wait();
        true
    }

    /// Headless-Szene `keyboard`: Fake-Gerät, Warte-Modus an, Wiedergabe kurz vor einem
    /// Haltepunkt, dessen Töne gedrückt plus ein falscher (Kontur, grün, rot).
    fn show_sample_keyboard(&mut self) {
        let status = DeviceStatus {
            names: vec!["Digital Piano".into(), "USB MIDI".into()],
            connected: Some("Digital Piano".into()),
            chosen: Some("Digital Piano".into()),
            outputs: vec!["USB MIDI".into()],
        };
        self.input.slot.publish(status.clone());
        self.input.status = status;
        self.input.wait_on = true;
        self.apply_wait();
        let plan = self.timeline.wait_plan();
        let Some(gate) = plan.gates.get(plan.first_from(2.0)).copied() else {
            return;
        };
        self.seek((gate.time - 0.1).max(0.0));
        self.toggle_play();
        let mut keyboard = input::FakeKeyboard::plug(&self.input.feed);
        for key in gate.keys.iter() {
            keyboard.down(key);
        }
        if let Some(wrong) =
            self.timeline.range.iter().find(|&k| {
                !practice::judge(&self.timeline.onsets, gate.time, k, practice::window(1.0))
            })
        {
            keyboard.down(wrong);
        }
    }

    // ─────────── Klangquelle ───────────

    /// Ordner neu lesen (beim Öffnen des Menüs: im Finder Hinzugefügtes erscheint).
    pub fn refresh_fonts(&mut self) {
        self.fonts.refresh();
    }

    /// SoundFont aus dem Menü. Die alte spielt weiter, bis die neue geladen ist (Hintergrund),
    /// dann übernimmt die neue an derselben Stelle.
    pub fn choose_font(&mut self, name: &str) {
        self.fonts.choose(name.to_owned());
        self.output_notice = None;
        self.reload_font_if_needed();
    }

    /// MIDI-Ausgang aus dem Menü als Klangquelle. Wie bei einer SoundFont spielt die alte
    /// Quelle, bis der neue Stream läuft.
    pub fn choose_output(&mut self, port: &str) {
        self.fonts.choose_output(port.to_owned());
        self.output_notice = None;
        self.reload_font_if_needed();
    }

    /// Latenz-Ausgleich des gewählten Ausgangs (ms). Wirkt sofort auf die Anzeige.
    pub fn set_latency(&mut self, ms: f64) {
        if let Some(port) = self.fonts.wanted_output().map(str::to_owned) {
            self.set_latency_of(&port, ms);
        }
    }

    fn set_latency_of(&mut self, port: &str, ms: f64) {
        self.fonts.set_latency(port, ms);
        if self.output.as_deref() == Some(port) {
            self.clock
                .set_display_delay(self.fonts.latency(port) / 1000.0);
            self.clock_changed();
        }
    }

    /// Sync-Test, ↑/↓: Latenz-Ausgleich der spielenden Klangquelle um `delta_ms` ändern,
    /// gespeichert wie über das Menü. Nur ein MIDI-Ausgang hat einen.
    pub fn nudge_latency(&mut self, delta_ms: f64) {
        if let Some(port) = self.output.clone() {
            let ms = self.fonts.latency(&port) + delta_ms;
            self.set_latency_of(&port, ms);
        }
    }

    /// Latenz-Ausgleich der spielenden Klangquelle (ms), `None` ohne MIDI-Ausgang.
    pub fn playing_latency(&self) -> Option<f64> {
        self.output.as_deref().map(|p| self.fonts.latency(p))
    }

    /// Der spielende MIDI-Ausgang ist weg: anhalten, auf die SoundFont zurück, Hinweis.
    fn output_lost(&mut self, port: &str) {
        eprintln!("MIDI-Ausgang {port}: getrennt, zurück auf die SoundFont");
        if self.clock.is_playing() {
            self.clock.pause();
        }
        self.output_notice = Some(output_lost_notice(port));
        if self.fonts.wanted_output() == Some(port) {
            self.fonts.drop_output();
        }
        self.reload_font_if_needed();
        self.clock_changed();
    }

    /// Beenden: Ein externes Gerät bekommt sofort All Notes Off (der Sende-Thread endet mit
    /// der Uhr), bevor der Prozess geht.
    pub fn silence_output(&mut self) {
        if self.output.take().is_some()
            && let Driver::Threaded { switch, .. } = &self.driver
        {
            drop(switch.switch_to(Arc::new(WallClock::new())));
            self.audio_live = false;
        }
    }

    /// „Nur für diesen Song“: an = die gerade gewählte gilt für diesen Song; aus = wieder die
    /// globale (lädt, wenn sie eine andere ist).
    pub fn toggle_font_for_song(&mut self) {
        if self.start_screen {
            return;
        }
        if self.fonts.own() {
            self.fonts.song = None;
            self.fonts.song_out = None;
        } else {
            let out = self.fonts.wanted_output().map(str::to_owned);
            self.fonts.song = self.fonts.wanted_file().map(|f| f.name.clone());
            self.fonts.song_out = out;
        }
        self.reload_font_if_needed();
    }

    /// Lädt neu, wenn die gewünschte Klangquelle (SoundFont oder MIDI-Ausgang) nicht die
    /// spielende ist.
    fn reload_font_if_needed(&mut self) {
        let wanted = self.fonts.wanted_sound();
        let loaded = match &self.output {
            Some(port) => Some(Sound::Midi(port.clone())),
            None => self.font.as_ref().map(|f| Sound::Font(f.path.clone())),
        };
        if wanted.is_some() && wanted != loaded {
            self.fonts.load_kind = if self.audio_live {
                LoadKind::Switch
            } else {
                LoadKind::Start
            };
            self.start_audio_loading(self.wake.clone());
        }
    }

    /// „SoundFont hinzufügen…“ und Drag-and-drop: in den Ordner kopieren und nehmen. Im Fenster
    /// im Hintergrund (erst lesen, dann kopieren, dann umschalten), headless sofort ohne Ton.
    pub fn add_soundfont(&mut self, path: &Path) {
        let Some(dir) = self.fonts.dir.clone() else {
            self.fonts.set_notice(Some(
                "SoundFont nicht hinzugefügt: kein SoundFont-Ordner".into(),
            ));
            return;
        };
        if matches!(self.driver, Driver::Threaded { .. }) {
            // Scheitert es ohne laufenden Ton, kommt der Grund wie beim Start („Ohne Ton“).
            self.fonts.import = Some(path.to_path_buf());
            self.fonts.load_kind = LoadKind::Import;
            self.start_audio_loading(self.wake.clone());
            return;
        }
        match soundfonts::import(path, &dir) {
            Ok(dest) => {
                self.fonts.refresh();
                if let Some(name) = dest.file_name() {
                    self.fonts.choose(name.to_string_lossy().into_owned());
                }
            }
            Err(e) => self
                .fonts
                .set_notice(Some(format!("SoundFont nicht hinzugefügt: {e}"))),
        }
    }

    /// „Ordner im Finder zeigen“.
    pub fn reveal_fonts(&mut self) {
        let Some(dir) = self.fonts.dir.clone() else {
            return;
        };
        if let Err(e) = (self.fonts.reveal)(&dir) {
            self.fonts.set_notice(Some(e));
        }
    }

    /// In `poll`: Hinweis zur Klangquelle nach [`FONT_NOTICE_S`] ausblenden. `true`, wenn er
    /// gerade verschwunden ist (View neu).
    fn expire_font_notice(&mut self, t: f64, tx: &mut Tx) -> bool {
        if self.fonts.notice.is_none() {
            return false;
        }
        let until = *self.fonts.notice_until.get_or_insert(t + FONT_NOTICE_S);
        if t >= until {
            self.fonts.set_notice(None);
            return true;
        }
        tx.wake_after(Duration::from_secs_f64(until - t));
        false
    }

    /// Öffnet eine MIDI-Datei. Ist sie nicht lesbar, bleibt der alte Song (oder der
    /// Startbildschirm), mit Hinweis. Kennt die Bibliothek den Song (per Hash, sonst per
    /// Pfad), kommen seine Einstellungen zurück; vorher gehen die des alten Songs hinein.
    pub fn open_song(&mut self, path: &Path) {
        let loaded = std::fs::read(path)
            .map_err(song::LoadError::Io)
            .and_then(|bytes| Ok((song::Song::from_bytes(&bytes)?, SongKey::of(&bytes))));
        let (song, key) = match loaded {
            Ok(loaded) => loaded,
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                self.song_notice = Some(format!("{} nicht geöffnet: {e}", title_of(path)));
                return;
            }
        };
        eprint!("{}: {}", path.display(), song.voice_summary());
        // Der alte Song mit seiner Position (auch mitten in der Wiedergabe).
        self.commit(self.clock.position());
        let title = title_of(path);
        let (_, saved) = self
            .library
            .open(&key, path, &title, song.duration_s, unix_now());
        self.song_key = Some(key);
        self.start_screen = false;
        self.replace_song(song, title, saved.as_ref());
        self.library_dirty = true;
        self.refresh_recent();
    }

    /// Neuer Song: Wiedergabe stoppt. Mit gespeicherten Einstellungen gelten diese, sonst
    /// Position 0 und neuer Vorschlag, das Tempo bleibt. Im Fenster startet ein neuer
    /// Audio-Stream (siehe [`Self::start_audio_loading`]).
    fn replace_song(&mut self, song: song::Song, title: String, saved: Option<&SongSettings>) {
        self.clock.pause();
        self.clock.seek(0.0);
        self.song = Arc::new(song);
        self.song_title = title;
        self.song_notice = None;
        self.mix = mix::suggest_mix(&self.song.voices);
        self.chords = Arc::new(song_chords(&self.song));
        self.bars = Arc::new(Bars::of(&self.song));
        self.loop_range = None;
        self.loop_on = false;
        self.loop_preview = None;
        self.scrub.set(None);
        self.clock.set_loop(None);
        self.fonts.song = None;
        self.fonts.song_out = None;
        if let Some(saved) = saved {
            self.apply_settings(saved);
        }
        if let Driver::Threaded { switch, .. } = &self.driver {
            // Stumm weiter, bis der neue Stream läuft: Die alte AudioClock spielte noch den
            // alten Song. Sie (und ihr Stream) fällt hier, im UI-Thread.
            switch.switch_to(Arc::new(WallClock::new()));
            self.audio_live = false;
            self.fonts.load_kind = LoadKind::Start;
            // Ohne Waker lief `setup` noch nicht (Datei per Finder beim Start, `on_open_files`
            // vor dem ersten Frame): `setup` startet das Laden gleich selbst, mit Waker und
            // für diesen Song. Sonst lüde die SoundFont zweimal.
            if self.wake.is_some() {
                self.start_audio_loading(self.wake.clone());
            }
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
        let source = self.font_source();
        if self.font.is_none() {
            self.audio_notice = Some(LOADING_NOTICE.to_string());
        }
        self.fonts.loading = match &source {
            FontSource::Reuse(_) | FontSource::Missing(_) => None,
            FontSource::Midi(port) => Some(port.clone()),
            FontSource::Path(p) | FontSource::Import { src: p, .. } => {
                p.file_name().map(|n| n.to_string_lossy().into_owned())
            }
        };
        let starters = (self.starter, self.midi_starter);
        match rune::task::spawn_reply("audio", wake, move || load_audio(&song, source, starters)) {
            Ok(reply) => self.audio_load = Some(reply),
            Err(e) => self.install_audio(Err(format!("Laden nicht gestartet: {e}"))),
        }
    }

    /// Welche SoundFont der nächste Stream bekommt: eine hinzuzufügende, sonst `--soundfont`,
    /// sonst die gewählte (bzw. erste) im Ordner. Ist sie schon geladen, wird sie
    /// wiederverwendet.
    fn font_source(&mut self) -> FontSource {
        if let Some(src) = self.fonts.import.take() {
            return match self.fonts.dir.clone() {
                Some(dir) => FontSource::Import { src, dir },
                None => FontSource::Missing("kein SoundFont-Ordner".into()),
            };
        }
        if let Some(port) = self.fonts.wanted_output() {
            return FontSource::Midi(port.to_owned());
        }
        let path = self
            .fonts
            .cli
            .clone()
            .or_else(|| self.fonts.wanted_file().map(|f| f.path.clone()));
        match path {
            Some(path) => match &self.font {
                Some(font) if font.path == path => FontSource::Reuse(font.clone()),
                _ => FontSource::Path(path),
            },
            None => FontSource::Missing(match &self.fonts.dir {
                Some(dir) => format!("keine SoundFont (*.sf2) in {}", dir.display()),
                None => "kein SoundFont-Ordner".into(),
            }),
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
        let kind = self.fonts.load_kind;
        self.fonts.load_kind = LoadKind::Start;
        let loading = self.fonts.loading.take();
        match result {
            Ok(output) if output.output.is_some() => {
                let port = output.output.clone().unwrap_or_default();
                eprintln!("Audio: {}", output.description);
                if self.sync_test
                    && let Some(clock) = &output.sync
                {
                    spawn_sync_report(clock);
                }
                self.fonts.set_notice(None);
                self.input.slot.exclude(Some(port.clone()));
                let delay = self.fonts.latency(&port) / 1000.0;
                self.output = Some(port);
                self.install_clock(Ok(output.clock));
                self.clock.set_display_delay(delay);
                self.clock_changed();
            }
            // MIDI-Ausgang nicht zu öffnen: zurück auf die SoundFont (spielt sie noch, bleibt
            // sie, sonst wird sie geladen).
            Err(reason)
                if loading.is_some()
                    && loading.as_deref() == self.fonts.wanted_output()
                    && kind != LoadKind::Import =>
            {
                eprintln!("MIDI-Ausgang: {reason}");
                self.fonts.drop_output();
                self.output_notice =
                    Some(format!("{reason} – Klangquelle zurück auf die SoundFont"));
                if !self.audio_live || self.output.is_some() {
                    self.fonts.load_kind = LoadKind::Start;
                    self.reload_font_if_needed();
                }
            }
            Ok(output) => {
                let Some(font) = output.font else {
                    return;
                };
                eprintln!("Audio: {}", output.description);
                if !output.missing.is_empty() {
                    eprintln!(
                        "SoundFont {}: es fehlen {} (Ersatz: das Preset mit der kleinsten Nummer, \
                         in GM-SoundFonts Programm 0)",
                        font.name,
                        output.missing.join(", ")
                    );
                }
                if self.sync_test
                    && let Some(clock) = &output.sync
                {
                    spawn_sync_report(clock);
                }
                if kind == LoadKind::Import {
                    self.fonts.refresh();
                    self.fonts.choose(font.name.clone());
                }
                self.fonts
                    .set_notice(soundfonts::missing_notice(&output.missing));
                self.font = Some(font);
                self.output = None;
                self.input.slot.exclude(None);
                self.install_clock(Ok(output.clock));
            }
            // Wechsel oder Hinzufügen gescheitert, während die alte SoundFont spielt: Sie
            // spielt weiter, die Wahl geht auf sie zurück.
            Err(reason) if kind != LoadKind::Start && self.audio_live => {
                eprintln!("SoundFont: {reason}");
                if kind == LoadKind::Switch
                    && let Some(font) = &self.font
                {
                    let name = font.name.clone();
                    self.fonts.choose(name);
                }
                self.fonts
                    .set_notice(Some(format!("SoundFont nicht geladen: {reason}")));
            }
            Err(reason) => self.install_clock(Err(reason)),
        }
    }

    /// Ton da: auf die Audio-Uhr umschalten (an der aktuellen Position, Play/Pause und Tempo
    /// bleiben) und die Gains der stummen Stimmen hinterherschicken. Kein Ton: stumm weiter mit
    /// der Wanduhr, Grund als Hinweis.
    fn install_clock(&mut self, clock: Result<Arc<dyn Clock>, String>) {
        match clock {
            Ok(clock) => {
                if let Driver::Threaded { switch, .. } = &self.driver {
                    // Die alte Uhr hält an (Noten los), klingt aber noch aus, bevor ihr Stream
                    // endet: nicht sofort fallen lassen.
                    retire_clock(switch.switch_to(clock));
                }
                self.audio_live = true;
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

/// `App::on_open_files`: Finder-Doppelklick, „Öffnen mit“, Datei aufs Dock-Symbol oder
/// `open -a myPiano x.mid`. Kommt beim Start (vor dem ersten Frame) und, wenn die App schon
/// läuft, ins offene Fenster. Es gilt die erste MIDI-Datei, andere werden ignoriert.
fn on_open_files(s: &mut State, files: &[PathBuf], _: &mut Tx) {
    match first_midi(files) {
        Some(path) => s.open_song(path),
        None => eprintln!("Öffnen: keine MIDI-Datei unter {files:?}"),
    }
}

/// Erste Datei mit Endung `.mid`/`.midi` (ohne Groß-/Kleinschreibung).
fn first_midi(files: &[PathBuf]) -> Option<&Path> {
    files.iter().map(PathBuf::as_path).find(|p| {
        p.extension()
            .is_some_and(|ext| MIDI_EXTENSIONS.iter().any(|m| ext.eq_ignore_ascii_case(m)))
    })
}

/// Läuft im Hintergrund: SoundFont laden (oder wiederverwenden, oder hinzufügen), Stream
/// starten. Jeder Fehler wird ein lesbarer Grund, nie ein Panic.
fn load_audio(
    song: &song::Song,
    source: FontSource,
    (starter, midi_starter): (AudioStarter, MidiStarter),
) -> AudioResult {
    let font = match source {
        FontSource::Midi(port) => return midi_starter(song, &port),
        FontSource::Reuse(font) => font,
        FontSource::Path(path) => audio::load_soundfont(&path)?,
        FontSource::Import { src, dir } => {
            let mut font = audio::load_soundfont(&src)?;
            let dest = soundfonts::import(&src, &dir)?;
            font.name = dest
                .file_name()
                .map_or_else(|| font.name.clone(), |n| n.to_string_lossy().into_owned());
            font.path = dest;
            font
        }
        FontSource::Missing(reason) => return Err(reason),
    };
    starter(song, font)
}

/// Eine abgelöste Uhr: kurz ausklingen lassen (Release der losgelassenen Noten), dann fällt sie
/// und mit ihr ihr Stream. Eigener Thread, damit der UI-Thread nicht wartet.
fn retire_clock(old: Arc<dyn Clock>) {
    let spawned = std::thread::Builder::new()
        .name("retire-clock".into())
        .spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(old);
        });
    if let Err(e) = spawned {
        eprintln!("Audio: alte Uhr sofort beendet ({e})");
    }
}

/// `--sync-test`: druckt jede Sekunde Puffergröße und Latenz, damit sie sich neben dem Hören
/// (Klick vs. Aufleuchten der Taste) ablesen lassen.
fn spawn_sync_report(clock: &Arc<audio::AudioClock>) {
    // Schwach: Die Uhr (und mit ihr Stream und MIDI-Sende-Thread) soll beim Quellenwechsel
    // fallen können, der Bericht endet dann.
    let weak = Arc::downgrade(clock);
    let spawned = std::thread::Builder::new()
        .name("sync-report".into())
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let Some(clock) = weak.upgrade() else {
                    return;
                };
                let p = clock.stats();
                if p.callbacks == 0 {
                    eprintln!("Sync-Test: Stream liefert noch keine Callbacks");
                    continue;
                }
                eprintln!(
                    "Sync-Test: Puffer {} Frames, Latenz (playback − callback) {:.1} ms, \
                     Latenz-Ausgleich {:.0} ms, Position {:.3} s, {} Callbacks",
                    p.buffer_frames,
                    p.latency_s * 1000.0,
                    clock.display_delay() * 1000.0,
                    clock.position(),
                    p.callbacks,
                );
            }
        });
    if let Err(e) = spawned {
        eprintln!("Sync-Test: Bericht-Thread nicht gestartet: {e}");
    }
}

/// Song für Tests (ohne Bibliothek); nicht lesbar → leerer Song.
#[cfg(test)]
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

/// Startzustand. Fenster: Bibliothek aus Application Support, dann der Song aus `--song` oder
/// der Startbildschirm (eine Datei per Finder kommt danach über `on_open_files`). Headless
/// (Snapshots, Traces): nie Audio und nie die echte Bibliothek, ohne `--song` `test.mid`.
fn initial_state(menu: Option<AppHandle<State>>) -> State {
    let headless = rune::is_headless();
    let sync_test = has_flag("--sync-test");
    let mut s = if sync_test {
        let mut s = State::new(song::Song::click_track(600), "Sync-Test".into(), headless);
        s.sync_test = true;
        s
    } else {
        State::start_screen_state(headless)
    };
    // Auch im Sync-Test die Bibliothek: Klangquelle (auch ein MIDI-Ausgang) und Latenz-Ausgleich
    // kommen von dort, und der eingestellte Ausgleich wird gemerkt.
    if !headless {
        s.menu = menu;
        let store = Store::default_location();
        // SoundFonts auch dann aus dem Ordner, wenn die Bibliothek nicht beschreibbar ist.
        s.fonts.dir = store.as_ref().map(|st| st.dir().join("soundfonts"));
        let loaded = store.as_ref().map(Store::load);
        let (library, notice, writable) = loaded.map_or((Library::default(), None, false), |l| {
            (l.library, l.notice, l.writable)
        });
        s.attach_library(library, store.filter(|_| writable), notice);
    }
    if sync_test {
        return s;
    }
    let song = arg_value("--song").or_else(|| headless.then(|| DEFAULT_SONG.to_string()));
    if let Some(path) = song {
        s.open_song(Path::new(&path));
    }
    s
}

/// Fenster: Display-Clock-Thread starten und die SoundFont im Hintergrund laden. Headless
/// treibt `poll` die virtuelle Uhr.
fn setup(s: &mut State, wake: Waker) {
    if let Driver::Threaded {
        display: display @ None,
        ..
    } = &mut s.driver
        && let Some(side) = s.input.side.take()
    {
        let spawned = DisplayClock::spawn(
            s.clock.clone(),
            s.scrub.clone(),
            Shown {
                timeline: s.timeline.clone(),
                targets: s.live.clone(),
            },
            wake.clone(),
            side,
        );
        let _ = s.input.display_thread.set(spawned.thread());
        *display = Some(spawned);
        // MIDI-Keyboard: im Main-Thread starten (CoreMIDI meldet neue Geräte über die
        // Run-Loop des Threads, der den ersten Client anlegt).
        if let Err(e) =
            input::spawn_watcher(s.input.feed.clone(), s.input.slot.clone(), wake.clone())
        {
            eprintln!("MIDI aus: {e}");
        }
    }
    s.wake = Some(wake.clone());
    s.start_audio_loading(Some(wake));
    s.update_menu();
}

/// Fenster: holt das Ergebnis des SoundFont-Ladens ab (der Waker hat einen Frame erzwungen) und
/// baut dann die View neu (Hinweis weg). Headless (Snapshots, Traces, Tests): virtuelle Zeit
/// `t` auf die Uhr geben; `true` nur, wenn die Wiedergabe am Songende angehalten hat.
fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let notice_changed = s.persist(t, tx) | s.expire_font_notice(t, tx);
    let devices_changed = s.poll_devices();
    if s.poll_audio_loading() {
        return true;
    }
    let Driver::Virtual(clock) = &s.driver else {
        return notice_changed || devices_changed;
    };
    clock.set_time(t);
    if let Some(side) = &mut s.input.side {
        side.drain(s.clock.as_ref(), &s.timeline, &s.live);
    }
    let ended = s.scrub.get().is_none()
        && display_clock::stop_at_end(clock.as_ref(), s.timeline.duration_s);
    s.show_now();
    tx.instant();
    ended || notice_changed || devices_changed
}

/// `App::on_quit` (⌘Q, Dock, letztes Fenster zu, Abmelden): Einstellungen sofort schreiben.
fn on_quit(s: &mut State, _: &mut Tx) {
    s.save_now();
    s.silence_output();
}

/// Fensterweite Tastenbelegung. Läuft als `on_key_capture` VOR dem fokussierten Element:
/// Die Leertaste ist immer Play/Pause, auch wenn ein Button den Fokus hat (sonst würde sie den
/// Button drücken). Ausnahmen: ein Textfeld hat den Fokus (gibt es noch keins) und Tasten-Repeats
/// (gedrückt gehaltene Leertaste soll nicht flackern).
fn on_key_capture(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let plain = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt);
    // Sync-Test: ↑/↓ verstellen den Latenz-Ausgleich um 1 ms (Shift: 10 ms), auch gehalten.
    // Hier statt in `on_key`, sonst nähme der fokussierte Tempo-Regler die Pfeile.
    if s.sync_test && plain && !tx.text_focused() {
        let step = if ev.mods.shift { 10.0 } else { 1.0 };
        match ev.key {
            Key::Up => {
                s.nudge_latency(step);
                return true;
            }
            Key::Down => {
                s.nudge_latency(-step);
                return true;
            }
            _ => {}
        }
    }
    let space = matches!(&ev.key, Key::Text(t) if t == " ");
    if !(plain && space) || tx.text_focused() {
        return false;
    }
    if !tx.key_repeat() {
        s.toggle_play();
    }
    true
}

/// Tasten, die der fokussierte Regler zuerst bekommt (← / → am Tempo-Regler bleiben dort):
/// A/B Loop-Beginn/-Ende, L Loop an/aus, W Warte-Modus an/aus, ← / → einen Takt zurück/vor.
fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || tx.text_focused() {
        return false;
    }
    match &ev.key {
        Key::Left => s.bar_back(),
        Key::Right => s.bar_forward(),
        Key::Text(t) if tx.key_repeat() && t.len() == 1 => {}
        Key::Text(t) if t.eq_ignore_ascii_case("a") => s.mark_loop_start(),
        Key::Text(t) if t.eq_ignore_ascii_case("b") => s.mark_loop_end(),
        Key::Text(t) if t.eq_ignore_ascii_case("l") => s.toggle_loop(),
        Key::Text(t) if t.eq_ignore_ascii_case("w") => s.toggle_wait(),
        _ => return false,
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
            // Loop über Takt 3–4 von test.mid (bei 120 BPM 4/4: 4–8 s), Position darin.
            ("loop", |s| {
                s.seek(5.0);
                let span = s.bars.span_around(4.0, 7.9);
                s.set_loop(span, true);
            }),
            // Review-Stand Schritt 7 (mit `--song "assets/midi/Queen - Bohemian Rhapsody.mid"`):
            // 1:41, Loop über die Takte um die Position an.
            ("review", |s| {
                s.seek(101.0);
                let span = s.bars.span_around(99.0, 104.0);
                s.set_loop(span, true);
            }),
            ("slow", |s| {
                s.set_speed_pct(50.0);
                s.toggle_play()
            }),
            // Startbildschirm mit Beispielen (einer davon nicht gefunden), headless ohne
            // Bibliothek.
            ("start", |s| s.show_sample_start_screen()),
            // MIDI-Keyboard (Fake) angesteckt, Warte-Modus an: hält am nächsten Haltepunkt nach
            // 2 s, dessen Töne und ein falscher gedrückt.
            ("keyboard", |s| s.show_sample_keyboard()),
            // Sync-Test mit (vorgetäuschtem) MIDI-Ausgang und 23 ms Latenz-Ausgleich.
            ("sync", |s| {
                s.sync_test = true;
                s.output = Some("MB PRO.DX".into());
                s.fonts.set_latency("MB PRO.DX", 23.0);
            }),
        ],
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        min_size: Some(style::MIN_WINDOW),
        ..AppSpec::new("myPiano", (1280.0, 800.0), || initial_state(None), ui::view)
    };
    menu::set_german_labels();
    let app = menu::items(&[])
        .into_iter()
        .fold(rune::App::new(spec), rune::App::menu_item)
        // Bedienleiste als Titelleiste: Inhalt bis ganz oben, Ampel in der Leiste zentriert,
        // Fenster ziehen über `.window_drag()` (siehe `ui::toolbar`).
        .titlebar(rune::Titlebar::new(style::TOOLBAR_H))
        .on_key_capture(on_key_capture)
        .on_open_files(on_open_files)
        .on_quit(on_quit);
    // Das Menü „Zuletzt geöffnet“ ändert sich zur Laufzeit: Der State bekommt die Handle.
    let handle = app.handle();
    app.init(move || initial_state(Some(handle))).run();
}

#[cfg(test)]
mod tests {
    use super::*;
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
                rune::PopupEntry::Submenu { title, menu, .. } => {
                    Some((title.clone(), menu.clone()))
                }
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
                rune::PopupEntry::Submenu { title, menu, .. } => {
                    Some((title.clone(), menu.clone()))
                }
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
            saved.contains("\"soundfont\": \"choose-gm.sf2\"")
                || saved.contains("\"soundfont\": null"),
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
        let first = start_audio_output(&song, audio::load_soundfont(Path::new(&a)).unwrap())
            .expect("Stream A");
        retire_clock(switch.switch_to(first.clock));
        switch.seek(7.25);
        let second = start_audio_output(&song, audio::load_soundfont(Path::new(&b)).unwrap())
            .expect("Stream B");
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
}
