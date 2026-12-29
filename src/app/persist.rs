//! Bibliothek: Einstellungen merken und speichern, Liste „Zuletzt geöffnet“, Menü.

use super::*;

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
pub(crate) struct Persisted {
    mix: Vec<VoiceMix>,
    speed_pct: f32,
    loop_range: Option<LoopSpan>,
    loop_on: bool,
    position_s: f64,
    note_names: bool,
    note_naming: Option<NoteNaming>,
    ui_lang: Option<Lang>,
    chord_marks: bool,
    dynamics: bool,
    pedal: bool,
    sidebar: Option<SidebarChoice>,
    play_own: bool,
    font_global: Option<String>,
    font_song: Option<String>,
    out_global: Option<String>,
    out_song: Option<String>,
    latency_ms: Vec<(String, f64)>,
    keyboard: Option<String>,
    hand_mode: HandMode,
    hand_split: Option<u8>,
    hand_edits: crate::hands::HandEdits,
    count_in: crate::playback::CountInSettings,
    ramp: crate::aids::RampSettings,
}

impl Persisted {
    /// Gleich dem aktuellen Stand? Die Position zählt nur bei Pause: Während der Wiedergabe
    /// ändert sie sich jeden Frame.
    pub(crate) fn matches(&self, s: &State) -> bool {
        self.mix == s.mix
            && self.speed_pct == s.speed_pct
            && self.loop_range == s.loop_range
            && self.loop_on == s.loop_on
            && self.note_names == s.show_note_names
            && self.note_naming == s.note_naming_choice
            && self.ui_lang == s.ui_lang_choice
            && self.chord_marks == s.show_chord_marks
            && self.dynamics == s.show_dynamics
            && self.pedal == s.show_pedal
            && self.sidebar == s.sidebar_choice.get()
            && self.play_own == s.input.play_own
            && self.font_global == s.fonts.global
            && self.font_song == s.fonts.song
            && self.out_global == s.fonts.global_out
            && self.out_song == s.fonts.song_out
            && self.latency_ms == s.fonts.latency_ms
            && self.keyboard == s.input.chosen
            && self.hand_mode == s.hand_mode
            && self.hand_split == s.global_hand_split()
            && self.hand_edits == s.song.hand_edits
            && self.count_in == s.aids.count_in
            && self.ramp == s.aids.ramp.settings
            && (s.clock.is_playing() || self.position_s == s.clock.position())
    }

    /// Aktuellen Stand übernehmen (`mix` ohne neue Allokation, wenn die Länge passt).
    pub(crate) fn capture(&mut self, s: &State) {
        self.mix.clone_from(&s.mix);
        self.speed_pct = s.speed_pct;
        self.loop_range = s.loop_range;
        self.loop_on = s.loop_on;
        self.note_names = s.show_note_names;
        self.note_naming = s.note_naming_choice;
        self.ui_lang = s.ui_lang_choice;
        self.chord_marks = s.show_chord_marks;
        self.dynamics = s.show_dynamics;
        self.pedal = s.show_pedal;
        self.sidebar = s.sidebar_choice.get();
        self.play_own = s.input.play_own;
        self.font_global.clone_from(&s.fonts.global);
        self.font_song.clone_from(&s.fonts.song);
        self.out_global.clone_from(&s.fonts.global_out);
        self.out_song.clone_from(&s.fonts.song_out);
        self.latency_ms.clone_from(&s.fonts.latency_ms);
        self.keyboard.clone_from(&s.input.chosen);
        self.hand_mode = s.hand_mode;
        self.hand_split = s.global_hand_split();
        self.hand_edits.clone_from(&s.song.hand_edits);
        self.count_in = s.aids.count_in;
        self.ramp = s.aids.ramp.settings;
        if !s.clock.is_playing() {
            self.position_s = s.clock.position();
        }
    }
}

/// Jetzt in Unix-Sekunden (für „zuletzt geöffnet“).
pub(crate) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl State {
    /// Bibliothek übernehmen (beim Start): globale Einstellungen anwenden, Liste bauen. Ab
    /// jetzt gilt der Stand als gespeichert.
    pub(crate) fn attach_library(
        &mut self,
        library: Library,
        store: Option<Box<dyn LibraryStore>>,
        notice: Option<String>,
    ) {
        self.show_note_names = library.globals.note_names;
        self.set_ui_lang(library.globals.ui_lang);
        self.set_note_naming(library.globals.note_naming);
        self.show_chord_marks = library.globals.chord_marks;
        self.set_show_pedal(library.globals.pedal);
        self.set_show_dynamics(library.globals.dynamics);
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
    pub(crate) fn song_settings(&self, position_s: f64) -> SongSettings {
        SongSettings {
            voices: library::voice_settings(&self.song.voices, &self.mix),
            speed_pct: self.speed_pct,
            loop_span: self.loop_range,
            loop_on: self.loop_on,
            position_s,
            soundfont: self.fonts.song.clone(),
            midi_out: self.fonts.song_out.clone(),
            hand_mode: self.hand_mode,
            hand_split: self.global_hand_split(),
            hand_edits: self.song.hand_edits.clone(),
            count_in: self.aids.count_in,
            tempo_ramp: self.aids.ramp.settings,
            volumes_saved: true,
        }
    }

    /// Aktuellen Stand in die Bibliothek übernehmen (nur im Speicher).
    pub(crate) fn commit(&mut self, position_s: f64) {
        if let Some(key) = self.song_key.clone() {
            let settings = self.song_settings(position_s);
            self.library.update(&key, settings);
        }
        self.library.globals = Globals {
            note_names: self.show_note_names,
            ui_lang: self.ui_lang_choice,
            note_naming: self.note_naming_choice,
            chord_marks: self.show_chord_marks,
            dynamics: self.show_dynamics,
            pedal: self.show_pedal,
            sidebar: self.sidebar_choice.get(),
            play_own_notes: self.input.play_own,
            soundfont: self.fonts.global.clone(),
            midi_out: self.fonts.global_out.clone(),
            midi_latency_ms: self.fonts.latency_ms.clone(),
            keyboard: self.input.chosen.clone(),
        };
    }

    /// Aktuellen Stand als gespeichert merken.
    pub(crate) fn capture_persisted(&mut self) {
        let mut persisted = std::mem::take(&mut self.persisted);
        persisted.capture(self);
        self.persisted = persisted;
    }

    /// Läuft in jedem `poll`: Hat sich seit dem letzten Mal etwas geändert, geht es in die
    /// Bibliothek, und die Datei wird [`library::SAVE_DELAY_S`] nach der letzten Änderung
    /// geschrieben (`wake_after`, kein Timer-Thread). Gibt `true` zurück, wenn sich ein
    /// Hinweis geändert hat (View neu).
    pub(crate) fn persist(&mut self, t: f64, tx: &mut Tx) -> bool {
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
    pub(crate) fn save_library(&mut self) -> bool {
        let Some(store) = &self.store else {
            return false;
        };
        let next = match store.save(&self.library) {
            Ok(()) => self
                .library_notice
                .clone()
                .filter(|n| !n.starts_with(self.texts().songs.save_failed)),
            Err(e) => {
                eprintln!("{}: {e}", store.file().display());
                Some(format!("{}: {e}", self.texts().songs.save_failed))
            }
        };
        let changed = next != self.library_notice;
        self.library_notice = next;
        changed
    }

    /// Liste „Zuletzt geöffnet“ neu bauen (prüft, ob die Dateien noch da sind) und ins Menü.
    pub(crate) fn refresh_recent(&mut self) {
        let now = unix_now();
        self.recent = self
            .library
            .recent(library::RECENT_LEN)
            .into_iter()
            .map(|e| RecentItem {
                key: e.key.clone(),
                title: e.title.clone(),
                path: e.path.clone(),
                detail: (self.texts().songs.recent_detail)(
                    &crate::timeline::format_time(e.duration_s.ceil() as u32),
                    library::ago(now, e.last_opened),
                ),
                missing: !e.path.is_file(),
            })
            .collect();
        self.update_menu();
    }

    /// Menü Ablage mit der aktuellen Liste. Vor dem Start der App (aus `init`) lehnt Rune ab
    /// (`NotRunning`); `setup` ruft es deshalb noch einmal.
    pub(crate) fn update_menu(&self) {
        if let Some(handle) = &self.menu
            && let Err(e) = handle.set_menu(menu::items(self.texts(), &self.recent))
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
    pub(crate) fn apply_settings(&mut self, saved: &SongSettings) {
        self.fonts.song = saved.soundfont.clone();
        self.fonts.song_out = saved.midi_out.clone();
        // Erst trennen (andere Noten je Hand), dann die Auswahl der Stimmen.
        if saved.hand_split.is_some() || !saved.hand_edits.is_empty() {
            let mut song = (*self.song).clone();
            let split = song.set_hand_split(saved.hand_split);
            let edits = song.set_hand_edits(saved.hand_edits.clone());
            if split || edits {
                self.song = Arc::new(song);
            }
        }
        self.hand_mode = if self.song.hands.is_some() {
            saved.hand_mode
        } else {
            HandMode::Both
        };
        self.mix = library::restore_mix(&self.song.voices, &saved.voices);
        if !saved.volumes_saved {
            // Bibliothek vor Schritt 16: Standard-Lautstärken (die mitspielende Hand leiser).
            self.mix = self
                .hand_mode
                .standard_volumes(&self.mix, &self.song.voices);
        }
        self.speed_pct = saved.speed_pct.clamp(25.0, 100.0);
        self.clock.set_speed(f64::from(self.speed_pct) / 100.0);
        // Übe-Hilfen; „Tempo steigern“ macht beim gespeicherten Tempo weiter.
        self.aids.count_in = saved.count_in;
        self.aids.ramp = crate::aids::TempoRamp::new(saved.tempo_ramp, self.speed_pct);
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
        self.clock.set_loop(self.clock_loop());
        if let Some(l) = self.active_loop()
            && self.clock.position() >= l.end
        {
            self.clock.seek(l.start);
        }
    }
}
