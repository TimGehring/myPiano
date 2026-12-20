//! Touch-Bedienung (iPad, Schritt 20 Teil 2, `docs/design/ipad-touch.md`): Panel „Stimmen &
//! Üben“, Tempo-Popover, Lautstärke per Tipp, Loop-Griffe und langer Druck auf der Leiste,
//! Tooltips per langem Druck, Hardware-Tastatur, Unterbrechungen und Speicherwarnung.
//!
//! Alles hier wirkt nur mit [`State::touch`] (am Mac `false`); die Mac-Wege bleiben, wie sie
//! sind.

use super::*;
use crate::adapters::app_files;
use crate::bars::LoopEdge;

/// Hinweis über der Roll, wenn der Ton unterbrochen wurde (Anruf, Siri, App-Wechsel).
pub const INTERRUPTED_NOTICE: &str = "Ton unterbrochen – Play spielt weiter";

/// Eine SoundFont ab dieser Dateigröße gilt als groß (Speicherwarnung, kein Wechsel mit
/// Doppelbelegung; [[ipad-port]] „Speicher“).
pub const LARGE_FONT_BYTES: u64 = 256 * 1024 * 1024;

/// Hinweis, wenn eine große SoundFont wegen Speichermangel entladen wurde.
pub const MEMORY_NOTICE: &str = "Klänge wegen Speichermangel entladen – Play lädt sie neu";

#[derive(Debug, Default, Clone)]
pub struct TouchState {
    /// Panel „Stimmen & Üben“ offen (☰).
    pub panel_open: bool,
    /// Tempo-Popover offen (Tempo-Knopf).
    pub tempo_open: bool,
    /// Stimme, deren Lautstärke-Regler aufgeklappt ist (Tipp auf den Wert).
    pub volume_open: Option<usize>,
    /// Eine Hardware-Tastatur hat eine Taste geschickt: Erst dann zeigt die App Kürzel
    /// (Tooltips, Menü, „Drück ?“). Rune meldet nicht, ob eine Tastatur angeschlossen ist.
    pub keyboard: bool,
    /// Sicherer Bereich `[oben, rechts, unten, links]` für iPad-Snapshots auf dem Mac (Scenes
    /// `ipad…`); `None`: was Rune meldet (`Cx::safe_area`).
    pub preview_safe_area: Option<[f32; 4]>,
    /// Griff, der gerade gezogen wird (die Vorschau steht in `State::loop_preview`).
    pub dragging: Option<LoopEdge>,
    /// Ordner, in den geöffnete Songs kopiert werden (iOS: `Documents/Songs`, siehe
    /// [`crate::adapters::song_files`]); `None`: Songs bleiben, wo sie sind (Mac).
    pub song_dir: Option<PathBuf>,
    /// Speicherwarnung während der Wiedergabe: bei der nächsten Pause Klänge freigeben.
    pub memory_low: bool,
    /// Hinweis über der Roll (Ton unterbrochen, Speicher), verschwindet mit Play.
    pub notice: Option<String>,
}

impl State {
    /// Dürfen Texte Tastenkürzel nennen? Am Mac immer, auf dem iPad erst mit Tastatur.
    pub fn keys_known(&self) -> bool {
        !self.touch || self.tap.keyboard
    }

    /// Eine Taste kam an (`on_key_capture`). Auf dem iPad heißt das: Es gibt eine Tastatur.
    /// `true`, wenn die View neu muss (Kürzel erscheinen).
    pub(crate) fn saw_key(&mut self) -> bool {
        let first = self.touch && !self.tap.keyboard;
        if first {
            self.tap.keyboard = true;
        }
        first
    }

    /// ☰: Panel auf/zu. Öffnen schließt das Tempo-Popover.
    pub fn toggle_panel(&mut self) {
        self.tap.panel_open = !self.tap.panel_open;
        self.tap.tempo_open = false;
        self.tap.volume_open = None;
    }

    /// × oder Tipp neben das Panel.
    pub fn close_panel(&mut self) {
        self.tap.panel_open = false;
        self.tap.volume_open = None;
    }

    /// Tempo-Knopf: Popover auf/zu. Öffnen schließt das Panel.
    pub fn toggle_tempo(&mut self) {
        self.tap.tempo_open = !self.tap.tempo_open;
        if self.tap.tempo_open {
            self.close_panel();
        }
    }

    pub fn close_tempo(&mut self) {
        self.tap.tempo_open = false;
    }

    /// Tipp auf den Lautstärke-Wert: Regler unter der Zeile auf, erneut zu; eine andere Zeile
    /// klappt die offene zu.
    pub fn toggle_volume(&mut self, voice: usize) {
        self.tap.volume_open = (self.tap.volume_open != Some(voice)).then_some(voice);
    }

    /// Tipp auf eine Stimmen-Zeile: Ist der Regler einer anderen offen, klappt er zu.
    pub fn tap_voice_row(&mut self, voice: usize) {
        if self.tap.volume_open.is_some_and(|open| open != voice) {
            self.tap.volume_open = None;
        }
    }

    /// Langer Druck auf ein Element mit Tooltip (`Phase::Down` an der Schwelle, `Up` beim
    /// Loslassen): zeigt ihn, solange der Finger liegt.
    pub fn touch_hint(&mut self, key: &str, phase: Phase) {
        match phase {
            Phase::Down => self.show_hint_now(key),
            Phase::Move => {}
            Phase::Up => self.hide_hint(key),
        }
    }

    /// Einen Loop-Griff ziehen: `at` = Anteil der Leiste (0–1). Die Kante rastet auf Takte
    /// ([`Bars::move_loop_edge`]); Vorschau während des Ziehens, beim Loslassen gilt der Loop
    /// und ist an. Abgebrochen: bleibt, wie er war.
    pub fn loop_handle_drag(&mut self, edge: LoopEdge, phase: Phase, at: f32, cancelled: bool) {
        let Some(span) = self.loop_range else {
            return;
        };
        let moved = self.bars.move_loop_edge(span, edge, self.progress_time(at));
        match phase {
            Phase::Down | Phase::Move => {
                self.tap.dragging = Some(edge);
                self.loop_preview = moved;
            }
            Phase::Up => {
                self.tap.dragging = None;
                self.loop_preview = None;
                if !cancelled && moved.is_some() {
                    self.set_loop(moved, true);
                }
            }
        }
    }

    /// Langer Druck auf die Fortschrittsleiste: Loop über zwei Takte ab dem gedrückten, an
    /// (ersetzt einen vorhandenen). Danach lassen sich die Griffe ziehen.
    pub fn loop_at_press(&mut self, at: f32) {
        if self.start_screen {
            return;
        }
        if let Some(span) = self.bars.bars_from(self.progress_time(at), 2) {
            self.set_loop(Some(span), true);
        }
    }

    /// Aus `poll` (nur Touch): Steht der Ton, obwohl die Uhr spielt (Anruf, Siri, anderer
    /// Ton hat die Audio-Session übernommen), hält die App an, statt stumm weiterzulaufen. Nach
    /// dem Ende der Unterbrechung spielt sie nicht von selbst weiter. `true` = View neu.
    pub(crate) fn poll_interruption(&mut self) -> bool {
        if !self.touch || !self.clock.is_playing() || !self.clock.stalled() {
            return false;
        }
        self.interrupt();
        true
    }

    /// Anhalten wegen einer Unterbrechung (Ton steht, App im Hintergrund), mit Hinweis.
    pub(crate) fn interrupt(&mut self) {
        if self.clock.is_playing() {
            self.clock.pause();
            self.clock_changed();
            self.tap.notice = Some(INTERRUPTED_NOTICE.to_string());
        }
    }

    /// `App::on_visibility` (nur iOS registriert): Geht die App in den Hintergrund, hält sie an
    /// und speichert sofort (iOS beendet Apps im Hintergrund ohne Nachricht, `on_quit` kommt
    /// dann nicht).
    pub(crate) fn visibility_changed(&mut self, visible: bool) {
        if !visible {
            self.interrupt();
            self.save_now();
        }
    }
}

// ─────────── iOS: Dateien, Speicher ───────────

impl State {
    /// iOS (aus `main`): Dokumentordner der App. Songs werden nach `Songs/` kopiert, SoundFonts
    /// liegen in `SoundFonts/`; beides sieht man im Finder am Mac über USB, nicht in der
    /// Dateien-App (`LSSupportsOpeningDocumentsInPlace = NO`, [[ipad-port]] Nr. 2 und 8).
    pub(crate) fn use_documents(&mut self, documents: &Path) {
        self.tap.song_dir = Some(documents.join(SONGS_DIR));
        self.fonts.dir = Some(documents.join(SOUNDFONTS_DIR));
        self.fonts.refresh();
    }

    /// Beim Öffnen (iOS): Liegt der Song nicht im App-Ordner, kommt eine Kopie dorthin, und
    /// gemerkt wird deren Pfad. Ein Pfad aus der Dateiauswahl ist nach dem Öffnen nicht mehr
    /// lesbar, „Zuletzt geöffnet“ bräche sonst. Scheitert das Kopieren, öffnet der Song von
    /// seinem Ort. Am Mac (`song_dir == None`) der Pfad, wie er ist.
    pub(crate) fn keep_song_copy(&mut self, path: &Path) -> PathBuf {
        let Some(dir) = self.tap.song_dir.clone() else {
            return path.to_path_buf();
        };
        match app_files::copy_into(path, &dir) {
            Ok(copy) => {
                // „Öffnen in…“ legt die Datei in `Documents/Inbox`; nach der Kopie räumen.
                if path.parent().and_then(Path::file_name) == Some(INBOX_DIR.as_ref())
                    && copy != path
                {
                    let _ = std::fs::remove_file(path);
                }
                copy
            }
            Err(e) => {
                eprintln!("Song nicht in den App-Ordner kopiert: {e}");
                path.to_path_buf()
            }
        }
    }

    /// `App::on_open_url` (iOS: „Öffnen in…“/Teilen aus Dateien, Mail, Safari): eine
    /// `file://`-URL; MIDI öffnet den Song (mit Kopie), eine SoundFont kommt in den Ordner.
    /// Andere Links werden ignoriert.
    pub fn open_url(&mut self, url: &str) {
        let Some(path) = file_url_path(url) else {
            eprintln!("Link ignoriert: {url}");
            return;
        };
        if soundfonts::is_soundfont(&path) {
            self.add_soundfont(&path);
        } else if is_midi(&path) {
            self.open_song(&path);
        } else {
            self.song_notice = Some(format!(
                "{} nicht geöffnet: keine MIDI-Datei",
                path.file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
            ));
        }
    }

    /// `App::on_memory_warning`: Während der Wiedergabe wird nie entladen (nur gemerkt, bis
    /// sie steht). Im Stand gibt eine große SoundFont ihren Speicher frei. `true` = View neu.
    pub fn memory_warning(&mut self) -> bool {
        if !self.touch {
            return false;
        }
        if self.clock.is_playing() {
            self.tap.memory_low = true;
            return false;
        }
        self.release_large_font()
    }

    /// Aus `poll`: Kam die Warnung während der Wiedergabe, jetzt nachholen, sobald sie steht.
    pub(crate) fn poll_memory(&mut self) -> bool {
        if !self.tap.memory_low || self.clock.is_playing() {
            return false;
        }
        self.tap.memory_low = false;
        self.release_large_font()
    }

    /// Eine große SoundFont (≥ [`LARGE_FONT_BYTES`]) fällt: erst die alte Uhr samt Synth weg,
    /// dann (falls es eine gibt) die kleinste kleine laden, nur für diese Sitzung (die Wahl in
    /// der Bibliothek bleibt). So liegen nie zwei große gleichzeitig im Speicher. Ohne kleine
    /// bleibt es still, bis Play die gewählte wieder lädt.
    fn release_large_font(&mut self) -> bool {
        let Some(font) = &self.font else {
            return false;
        };
        if file_size(&font.path) < LARGE_FONT_BYTES {
            return false;
        }
        let large = font.path.clone();
        if let Driver::Threaded { switch, .. } = &self.driver {
            sound::drop_clock(switch.switch_to(Arc::new(WallClock::new())));
        }
        self.font = None;
        self.audio_live = false;
        let small = self
            .fonts
            .files
            .iter()
            .map(|f| (file_size(&f.path), &f.path))
            .filter(|&(size, path)| size < LARGE_FONT_BYTES && *path != large)
            .min_by_key(|&(size, _)| size)
            .map(|(_, path)| path.clone());
        match small {
            Some(path) => {
                self.fonts.cli = Some(path);
                self.fonts.load_kind = sound::LoadKind::Start;
                self.start_audio_loading(self.wake.clone());
                self.tap.notice = Some(SMALL_FONT_NOTICE.to_string());
            }
            None => self.tap.notice = Some(MEMORY_NOTICE.to_string()),
        }
        true
    }

    /// Play nach [`MEMORY_NOTICE`]: die gewählte SoundFont wieder laden.
    pub(crate) fn reload_after_memory(&mut self) {
        if self.touch && self.font.is_none() && !self.audio_live && self.audio_load.is_none() {
            self.fonts.load_kind = sound::LoadKind::Start;
            self.start_audio_loading(self.wake.clone());
        }
    }
}

/// Unterordner im Dokumentordner (iOS).
pub const SONGS_DIR: &str = "Songs";
pub const SOUNDFONTS_DIR: &str = "SoundFonts";
/// Hierhin legt iOS Dateien aus „Öffnen in…“.
const INBOX_DIR: &str = "Inbox";

/// Hinweis, wenn statt der großen eine kleine SoundFont spielt.
pub const SMALL_FONT_NOTICE: &str =
    "Wenig Speicher: spielt mit kleinerer SoundFont, bis die App neu startet";

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

fn is_midi(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| MIDI_EXTENSIONS.iter().any(|m| m.eq_ignore_ascii_case(e)))
}

/// Pfad einer `file://`-URL (Prozent-Kodierung aufgelöst, auch UTF-8); andere Schemata,
/// fremde Hosts oder kaputte Kodierung: `None`.
pub fn file_url_path(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let rest = rest.split(['?', '#']).next()?;
    let mut bytes = Vec::with_capacity(rest.len());
    let mut it = rest.bytes();
    while let Some(b) = it.next() {
        if b == b'%' {
            let hex = [it.next()?, it.next()?];
            let hex = std::str::from_utf8(&hex).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

/// `App::on_open_url` (iOS).
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn on_open_url(s: &mut State, url: &str, _: &mut Tx) {
    s.open_url(url);
}

/// `App::on_memory_warning` (iOS).
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn on_memory_warning(s: &mut State, _: &mut Tx) -> bool {
    s.memory_warning()
}

/// `App::on_visibility` (nur iOS).
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn on_visibility(s: &mut State, visible: bool, _: &mut Tx) {
    s.visibility_changed(visible);
}
