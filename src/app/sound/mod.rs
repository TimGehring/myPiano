//! Klangquelle: SoundFonts, MIDI-Ausgang, Latenz-Ausgleich (Wahl).

mod loading;

use super::*;

pub use loading::*;

/// Stufen im Untermenü „Latenz-Ausgleich“ (ms), dazu ±1 ms.
pub const LATENCY_STEPS_MS: [u32; 14] = [0, 5, 10, 15, 20, 25, 30, 40, 50, 60, 80, 100, 150, 200];

/// Wie lange der Hinweis zur Klangquelle stehen bleibt (Sekunden).
pub(crate) const FONT_NOTICE_S: f64 = 6.0;

/// Woher die SoundFont für den nächsten Stream kommt.
pub(crate) enum FontSource {
    /// Schon geladen (gleicher Pfad): nur ein neuer Stream.
    Reuse(soundfont_synth::LoadedFont),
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
pub(crate) enum LoadKind {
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
    pub(crate) load_kind: LoadKind,
    /// Wartet auf den nächsten Ladevorgang: diese Datei hinzufügen.
    import: Option<PathBuf>,
    /// Fehlende Instrumente oder ein Fehler beim Wechsel/Hinzufügen. Verschwindet nach
    /// [`FONT_NOTICE_S`] (`notice_until`, in `poll` gesetzt).
    pub notice: Option<String>,
    notice_until: Option<f64>,
    /// „Ordner im Finder zeigen“ (in Tests ersetzt, nie ein echter Finder).
    pub(crate) reveal: fn(&Path) -> Result<(), String>,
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
pub(crate) enum Sound {
    Font(PathBuf),
    Midi(String),
}

impl FontState {
    pub(crate) fn new() -> FontState {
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
            reveal: soundfont_dir::reveal,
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
    pub(crate) fn choose_output(&mut self, port: String) {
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
    pub(crate) fn drop_output(&mut self) {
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

    pub(crate) fn set_latency(&mut self, port: &str, ms: f64) {
        let ms = ms.clamp(0.0, library::MAX_LATENCY_MS).round();
        match self.latency_ms.iter_mut().find(|(n, _)| n == port) {
            Some(e) => e.1 = ms,
            None => self.latency_ms.push((port.to_owned(), ms)),
        }
    }

    /// Was spielen soll: ein gewählter Ausgang, sonst `--soundfont`, sonst die gewählte (bzw.
    /// erste) SoundFont.
    pub(crate) fn wanted_sound(&self) -> Option<Sound> {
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
            .map(soundfont_dir::list)
            .unwrap_or_default();
    }

    pub(crate) fn set_notice(&mut self, notice: Option<String>) {
        self.notice = notice;
        self.notice_until = None;
    }

    /// SoundFont wählen: für den Song, wenn er eine eigene Wahl hat, sonst global. Ein
    /// gewählter MIDI-Ausgang gilt dann nicht mehr.
    pub(crate) fn choose(&mut self, name: String) {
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

impl State {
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
        self.lost_output = None;
        self.reload_font_if_needed();
    }

    /// MIDI-Ausgang aus dem Menü als Klangquelle. Wie bei einer SoundFont spielt die alte
    /// Quelle, bis der neue Stream läuft.
    pub fn choose_output(&mut self, port: &str) {
        self.fonts.choose_output(port.to_owned());
        self.output_notice = None;
        self.lost_output = None;
        self.reload_font_if_needed();
    }

    /// Lautstärke-Ausgleich der SoundFont, die gerade spielt (`None`: MIDI-Ausgang, still,
    /// nicht gemessen).
    pub fn font_level(&self) -> Option<&FontLevel> {
        if self.output.is_some() || !self.audio_live {
            return None;
        }
        let sha = self.font.as_ref()?.sha256.as_deref()?;
        library::font_by_hash(&self.library.fonts, sha)
    }

    /// Nachjustierung der spielenden SoundFont (dB, ganzzahlig, ±[`library::TRIM_MAX_DB`]).
    /// Wirkt sofort (kurze Rampe im Audio-Thread) und wird mit ihr gespeichert.
    pub fn set_font_trim(&mut self, trim_db: f64) {
        let Some(sha) = self.font_level().map(|l| l.sha256.clone()) else {
            return;
        };
        if let Some(level) = self.library.set_font_trim(&sha, trim_db.round()) {
            self.clock
                .set_output_gain(level.gain(font_level::REFERENCE_LUFS));
            self.library_dirty = true;
        }
    }

    /// Latenz-Ausgleich des gewählten Ausgangs (ms). Wirkt sofort auf die Anzeige.
    pub fn set_latency(&mut self, ms: f64) {
        if let Some(port) = self.fonts.wanted_output().map(str::to_owned) {
            self.set_latency_of(&port, ms);
        }
    }

    pub(crate) fn set_latency_of(&mut self, port: &str, ms: f64) {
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
    pub(crate) fn output_lost(&mut self, port: &str) {
        eprintln!("MIDI-Ausgang {port}: getrennt, zurück auf die SoundFont");
        if self.clock.is_playing() {
            self.clock.pause();
        }
        self.output_notice = Some((self.texts().sound.output_lost)(port));
        self.lost_output = Some(port.to_owned());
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

    /// Den Ton mit dem aktuellen Song neu starten (andere Noten, z. B. neuer Trennpunkt der
    /// Hände), gleiche Klangquelle. Wie ein SoundFont-Wechsel: Der alte Stream spielt, bis der
    /// neue läuft, dann übernimmt er an derselben Stelle. Nur im Fenster.
    pub(crate) fn restart_sound(&mut self) {
        if !matches!(self.driver, Driver::Threaded { .. }) || self.wake.is_none() {
            return;
        }
        self.fonts.load_kind = if self.audio_live {
            LoadKind::Switch
        } else {
            LoadKind::Start
        };
        self.start_audio_loading(self.wake.clone());
    }

    /// Lädt neu, wenn die gewünschte Klangquelle (SoundFont oder MIDI-Ausgang) nicht die
    /// spielende ist.
    pub(crate) fn reload_font_if_needed(&mut self) {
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
            self.fonts
                .set_notice(Some(self.texts().sound.font_not_added_no_dir.into()));
            return;
        };
        if matches!(self.driver, Driver::Threaded { .. }) {
            // Scheitert es ohne laufenden Ton, kommt der Grund wie beim Start („Ohne Ton“).
            self.fonts.import = Some(path.to_path_buf());
            self.fonts.load_kind = LoadKind::Import;
            self.start_audio_loading(self.wake.clone());
            return;
        }
        match soundfont_dir::import(path, &dir) {
            Ok(dest) => {
                self.fonts.refresh();
                if let Some(name) = dest.file_name() {
                    self.fonts.choose(name.to_string_lossy().into_owned());
                }
            }
            Err(e) => self
                .fonts
                .set_notice(Some((self.texts().sound.font_not_added)(&e))),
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
    pub(crate) fn expire_font_notice(&mut self, t: f64, tx: &mut Tx) -> bool {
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
}
