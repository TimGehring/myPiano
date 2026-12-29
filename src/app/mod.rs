//! Zustand der App (`State`) und seine Teile: ein Untermodul pro Thema.

mod aids;
mod help;
mod hooks;
mod keyboard;
mod open_song;
mod persist;
mod roll_window;
pub mod scenes;
mod shortcuts;
mod sound;
mod touch;
mod transport;
mod voices;

// Gemeinsame Importe: Die Untermodule holen sie (und einander) per `use super::*`.
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::Thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{AppHandle, Key, KeyEvent, Phase, Tx, Waker};

use crate::adapters::{
    cpal_output, font_level, library_file, midir_in, midir_out, soundfont_dir, soundfont_synth,
};
use crate::bars::Bars;
use crate::display::{DisplayClock, InputSide, LiveTargets, Scrub, ShowCache, Shown};
use crate::hands::HandMode;
use crate::input::{DeviceStatus, InputFeed, StatusSlot};
use crate::lang::Lang;
use crate::library::{Debounce, FontLevel, Globals, Library, SidebarChoice, SongKey, SongSettings};
use crate::playback::{Clock, LoopSpan, SwitchClock, VirtualClock, WallClock};
use crate::ports::{KeyboardWatcher, LibraryStore};
use crate::song::mix::{self, Preset, VoiceMix};
use crate::theory::NoteNaming;
use crate::theory::chords::ChordTimeline;
use crate::timeline::Timeline;
use crate::{engine, hands, input, library, menu, practice, song, soundfonts, style};

pub use aids::*;
pub use help::*;
pub(crate) use hooks::*;
pub use keyboard::*;
pub(crate) use open_song::*;
pub use persist::*;
pub use roll_window::RollWindow;
pub use shortcuts::*;
pub use sound::*;
pub use touch::*;
pub use transport::*;
#[cfg(test)]
use voices::sidebar_open;
pub use voices::{HAND_SPLIT_MAX, HAND_SPLIT_MIN, SplitScope};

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
    /// Index in `Song::notes` (für den Klick auf eine Note, Schritt 18).
    pub index: usize,
    pub midi: u8,
    /// Notenname in der Schreibweise der Tonart an ihrem Beginn (`Song::note_name`).
    pub name: &'static str,
    pub start: f32,
    pub duration: f32,
    pub voice: usize,
    /// Farbe, Hand und blass (aus [`voice_looks`]).
    pub look: style::VoiceLook,
    /// Hand von Hand gesetzt (Klick in der Roll): heller Rand.
    pub edited: bool,
    /// Dynamik-Stufe (`song::dynamics`), `None`: ohne (flache Stimme oder Anzeige aus).
    pub level: Option<u8>,
}

/// Aussehen pro Stimme: Farbplatz (beide Hände teilen einen), Hand, blass im Übemodus.
pub fn voice_looks(song: &song::Song, mode: HandMode) -> Vec<style::VoiceLook> {
    hands::color_slots(&song.voices)
        .into_iter()
        .zip(&song.voices)
        .map(|(slot, v)| style::VoiceLook {
            slot,
            hand: v.hand,
            faded: mode.accompanies(v),
        })
        .collect()
}

/// Live-Ziele für eine Timeline, mit dem Glow in der Farbe jeder Stimme.
/// `pedal`: Spannen für das Pedal-Zeichen (leer, wenn die Pedal-Anzeige aus ist).
fn live_targets(
    timeline: &Timeline,
    looks: &[style::VoiceLook],
    pedal: Arc<Vec<song::pedal::PedalSpan>>,
) -> LiveTargets {
    LiveTargets::new(timeline)
        .with_voice_colors(
            looks
                .iter()
                .map(|&l| style::rgb(style::look_rgb(l)))
                .collect(),
        )
        .with_pedal(pedal)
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

pub struct State {
    pub song: Arc<song::Song>,
    /// Anzeigename des Songs (Dateiname ohne Endung).
    pub song_title: String,
    /// Pro Stimme: sichtbar und hörbar (Index = `song.voices`).
    pub mix: Vec<VoiceMix>,
    /// Übemodus: welche Hand geübt wird (nur mit `song.hands`, sonst `Both`).
    pub hand_mode: HandMode,
    /// Akkord-Zeitleiste des Songs, einmal beim Laden berechnet (unabhängig von `mix`).
    pub chords: Arc<ChordTimeline>,
    /// Noten der sichtbaren Stimmen, wie die Roll sie zeichnet.
    pub notes: Arc<Vec<RollNote>>,
    pub timeline: Arc<Timeline>,
    pub clock: Arc<dyn Clock>,
    driver: Driver,
    pub live: LiveTargets,
    pub show_note_names: bool,
    /// Gewähltes Notennamen-System (Menü „Aa“), `None`: Standard, siehe [`State::note_naming`].
    pub note_naming_choice: Option<NoteNaming>,
    /// Sprache des Systems, nur von `main` bestimmt (headless und in Tests deutsch, siehe
    /// [`initial_state`]).
    pub system_lang: Lang,
    /// Gewählte Sprache der Oberfläche (Menü „Aa“), `None`: wie das System.
    pub ui_lang_choice: Option<Lang>,
    /// Akkord-Markierungen in der Roll (Menü „Aa“).
    pub show_chord_marks: bool,
    /// Dynamik: Balken je nach Velocity heller/dunkler (Menü „Aa“, `docs/design/dynamics.md`).
    pub show_dynamics: bool,
    /// Pedal-Spur am rechten Rand der Roll (Menü „Aa“).
    pub show_pedal: bool,
    /// Haltepedal der sichtbaren Stimmen (aus [`build_view_data`]).
    pub pedal: Arc<Vec<song::pedal::PedalSpan>>,
    /// Keine Stimme des Songs hat Dynamik: Die Anzeige bleibt weg, das Menü sagt warum.
    pub dynamics_flat: bool,
    /// Der Song hat ein Haltepedal (sonst sagt das Menü „nicht in dieser Datei“).
    pub has_pedal: bool,
    /// Gibt es das native Menü (Ablage, Hilfe)? Startwert [`crate::platform::NATIVE_MENU`]
    /// (nur macOS). Ohne zeigt die Bedienleiste den Menü-Knopf, und ⌘-Kürzel (Strg) laufen über
    /// `on_key`. Ein Feld statt `cfg`, damit die Tests beide Wege auf jedem System prüfen.
    pub native_menu: bool,
    /// Stimmenzeile unter der Maus: In der schmalen Seitenleiste zeigt nur sie ihren
    /// Lautstärke-Regler.
    pub voice_hover: Option<usize>,
    /// Seitenleiste per Button auf- oder zugeklappt (siehe [`voices::sidebar_open`]). Die View vergisst
    /// die Wahl, sobald das Fenster die Schwelle überquert ([`State::sidebar_open_at`]), daher
    /// `Cell`.
    pub sidebar_choice: Cell<Option<SidebarChoice>>,
    pub speed_pct: f32,
    /// Hinweis, wenn (noch) kein Ton läuft: „Lädt Klänge…“ oder der Grund.
    pub audio_notice: Option<String>,
    /// Hinweis, wenn eine Datei nicht geöffnet werden konnte.
    pub song_notice: Option<String>,
    /// Geladene SoundFont, für den Stream des nächsten Songs.
    font: Option<soundfont_synth::LoadedFont>,
    /// Klangquelle: SoundFonts im Ordner und Wahl.
    pub fonts: FontState,
    /// Startet den Ton (in Tests ersetzt).
    starter: AudioStarter,
    /// Startet den Ton an einem MIDI-Ausgang (in Tests ersetzt).
    midi_starter: MidiStarter,
    /// Misst den Lautstärke-Ausgleich einer neuen SoundFont (in Tests ersetzt).
    font_meter: FontMeter,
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
    pub(crate) sync_test: bool,
    /// Zählt `view()`-Aufrufe (Test: während der Wiedergabe keine).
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
    store: Option<Box<dyn LibraryStore>>,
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
    // ─────────── Erklären & Orientierung (Schritt 14) ───────────
    /// Tooltip unter der Maus (eigener Hinweis-Stil, siehe `ui::hint`).
    pub hint: HintState,
    /// Offene „i“-Box in der Seitenleiste.
    pub info: Option<InfoTopic>,
    /// Tastenkürzel-Übersicht offen (Taste ?, Menü Hilfe).
    pub shortcuts_open: bool,
    /// Menü Hilfe → Erste Schritte: Erster-Start-Bildschirm auch mit gefüllter Bibliothek.
    pub welcome_requested: bool,
    /// Der MIDI-Ausgang, der zuletzt getrennt wurde (Chip rot, „Erneut verbinden“), bis eine
    /// neue Klangquelle gewählt wird.
    pub lost_output: Option<String>,
    /// Übe-Hilfen: Vorzähler, Tempo steigern (Schritt 15).
    pub aids: AidsState,
    // ─────────── Touch, iPad (Schritt 20 Teil 2, `docs/design/ipad-touch.md`) ───────────
    /// Touch-Oberfläche: Startwert [`crate::platform::TOUCH`] (nur iOS). Ein Feld statt `cfg`,
    /// damit Tests und Snapshots die iPad-Oberfläche auf dem Mac prüfen; am Mac `false`, und
    /// dann ist alles wie vor Schritt 20.
    pub touch: bool,
    /// Zustand der Touch-Oberfläche (Panel, Tempo-Popover, Lautstärke-Regler, Tastatur).
    pub tap: TouchState,
}

/// Was die Roll aus den sichtbaren Stimmen zeichnet (siehe [`build_view_data`]).
pub(crate) struct ViewData {
    timeline: Arc<Timeline>,
    notes: Arc<Vec<RollNote>>,
    looks: Vec<style::VoiceLook>,
    /// Haltepedal der sichtbaren Stimmen.
    pedal: Arc<Vec<song::pedal::PedalSpan>>,
    /// Keine Stimme des Songs hat Dynamik (Menü „Aa“ sagt es).
    flat: bool,
    /// Der Song hat ein Haltepedal (auf irgendeiner Stimme).
    has_pedal: bool,
}

/// Was die Roll aus den sichtbaren Stimmen zeichnet: Timeline (Tastenbereich, Glow), Noten (mit
/// Dynamik-Stufe, wenn `dynamics` an ist) und das Haltepedal.
fn build_view_data(
    song: &song::Song,
    mix: &[VoiceMix],
    chords: &Arc<ChordTimeline>,
    mode: HandMode,
    naming: NoteNaming,
    dynamics: bool,
) -> ViewData {
    let range = mix::visible_range(song, mix);
    let timeline =
        Timeline::new(song, mix, chords.clone(), range, PX_PER_SECOND).practicing(song, mode);
    let looks = voice_looks(song, mode);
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
    let levels = song::dynamics::Dynamics::analyze(song);
    let shown: Vec<usize> = (0..song.voices.len())
        .filter(|&v| mix.get(v).is_some_and(|m| m.visible))
        .collect();
    let all: Vec<usize> = (0..song.voices.len()).collect();
    let notes = song
        .notes
        .iter()
        .enumerate()
        .filter(|(_, n)| visible(n))
        .filter(|(_, n)| range.contains(n.midi))
        .map(|(index, n)| RollNote {
            index,
            edited: song.note_hand_edited(index),
            midi: n.midi,
            name: song.note_name(n, naming),
            start: n.start_s as f32,
            duration: n.duration_s as f32,
            voice: n.voice,
            look: looks
                .get(n.voice)
                .copied()
                .unwrap_or(style::VoiceLook::plain(n.voice)),
            level: levels.level(index).filter(|_| dynamics),
        })
        .collect();
    ViewData {
        timeline: Arc::new(timeline),
        notes: Arc::new(notes),
        looks,
        pedal: Arc::new(song::pedal::sustain_spans(song, &shown)),
        flat: levels.is_flat(),
        has_pedal: !song::pedal::sustain_spans(song, &all).is_empty(),
    }
}

impl State {
    /// `headless`: virtuelle Uhr ohne Ton. Sonst Wanduhr, bis [`State::install_audio`] die
    /// Audio-Uhr bringt.
    fn new(song: song::Song, title: String, headless: bool) -> State {
        let song = Arc::new(song);
        let mix = mix::suggest_mix(&song.voices);
        let naming = NoteNaming::default();
        let chords = Arc::new(song_chords(&song, naming));
        let ViewData {
            timeline,
            notes,
            looks,
            pedal,
            flat,
            has_pedal,
        } = build_view_data(&song, &mix, &chords, HandMode::Both, naming, true);
        let (clock, driver, audio_notice): (Arc<dyn Clock>, Driver, _) = if headless {
            let clock = Arc::new(VirtualClock::new());
            (clock.clone(), Driver::Virtual(clock), None)
        } else {
            let switch = Arc::new(SwitchClock::new(Arc::new(WallClock::new())));
            let driver = Driver::Threaded {
                display: None,
                switch: switch.clone(),
            };
            (
                switch,
                driver,
                Some(crate::i18n::current().sound.loading.to_string()),
            )
        };
        let bars = Arc::new(Bars::of(&song));
        let s = State {
            song,
            song_title: title,
            mix,
            hand_mode: HandMode::Both,
            chords,
            notes,
            live: live_targets(&timeline, &looks, pedal.clone()),
            timeline,
            clock,
            driver,
            show_note_names: true,
            note_naming_choice: None,
            system_lang: Lang::German,
            ui_lang_choice: None,
            show_chord_marks: true,
            show_dynamics: true,
            show_pedal: true,
            pedal,
            dynamics_flat: flat,
            has_pedal,
            native_menu: crate::platform::NATIVE_MENU,
            voice_hover: None,
            sidebar_choice: Cell::new(None),
            speed_pct: 100.0,
            audio_notice,
            song_notice: None,
            font: None,
            fonts: FontState::new(),
            starter: start_audio_output,
            midi_starter: start_midi_output,
            font_meter: font_level::measure,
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
            hint: HintState::default(),
            info: None,
            shortcuts_open: false,
            welcome_requested: false,
            lost_output: None,
            aids: AidsState::new(100.0),
            touch: crate::platform::TOUCH,
            tap: TouchState::default(),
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
}

#[cfg(test)]
mod tests;
