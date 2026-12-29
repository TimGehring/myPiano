//! Spurwahl (sichtbar/hörbar, Presets) und Seitenleiste.

use super::*;

/// Trennpunkt der Hände: nur Tasten A0–C8.
pub const HAND_SPLIT_MIN: u8 = hands::SPLIT_MIN;
pub const HAND_SPLIT_MAX: u8 = hands::SPLIT_MAX;

/// Wofür −/+ am Trennpunkt gelten (siehe [`State::split_scope`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SplitScope {
    /// Der ganze Song (kein Loop).
    Global,
    /// Der aktive Loop, auf Takte gerundet: Song-Sekunden und Taktnummern (ab 1).
    Section {
        start: f64,
        end: f64,
        bars: (usize, usize),
    },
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

impl State {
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

    /// Lautsprecher: stumm bzw. wieder laut mit der gemerkten Lautstärke.
    pub fn toggle_audible(&mut self, voice: usize) {
        let mut mix = self.mix.clone();
        if let Some(m) = mix.get_mut(voice) {
            *m = m.toggled_audible();
        }
        self.set_mix(mix);
    }

    /// Lautstärke-Regler einer Stimme (0–100 %); über 0 hebt er Stumm auf.
    pub fn set_voice_volume(&mut self, voice: usize, pct: f32) {
        let mut mix = self.mix.clone();
        if let Some(m) = mix.get_mut(voice) {
            *m = m.with_volume(pct.round().clamp(0.0, 100.0) as u8);
        }
        self.set_mix(mix);
    }

    /// Maus über einer Stimmenzeile (für den Regler in der schmalen Seitenleiste).
    pub fn hover_voice(&mut self, voice: usize, inside: bool) {
        if inside {
            self.voice_hover = Some(voice);
        } else if self.voice_hover == Some(voice) {
            self.voice_hover = None;
        }
    }

    /// Übemodus wählen (nur mit Händen): wirkt wie ein Preset auf die Hände (siehe
    /// [`HandMode::apply`]), dazu blasse Hand in der Roll und Warte-Plan nur für die geübte.
    pub fn set_hand_mode(&mut self, mode: HandMode) {
        if self.song.hands.is_none() || mode == self.hand_mode {
            return;
        }
        self.hand_mode = mode;
        let mix = mode.apply(&self.mix, &self.song.voices);
        self.send_gains(&mix);
        self.mix = mix;
        self.rebuild_view_data();
    }

    /// Wofür −/+ am Trennpunkt gerade gelten: mit aktivem Loop für dessen Takte, sonst für
    /// den ganzen Song ([[0022-trennpunkt-pro-abschnitt]]).
    pub fn split_scope(&self) -> SplitScope {
        let adjustable = self.song.hands.is_some_and(|h| h.adjustable());
        match self
            .active_loop()
            .filter(|_| adjustable)
            .and_then(|l| self.bars.span_around(l.start, l.end))
        {
            Some(span) => SplitScope::Section {
                start: span.start,
                end: span.end,
                bars: self.bars.bar_numbers(span),
            },
            None => SplitScope::Global,
        }
    }

    /// Globaler Trennpunkt der Hände (`None`: automatisch), falls verstellbar. Gespeichert als
    /// `hand_split`.
    pub fn global_hand_split(&self) -> Option<u8> {
        self.song.hands.and_then(|h| h.split())
    }

    /// Trennpunkt im aktuellen Bereich ([`State::split_scope`]): der eigene des Abschnitts genau
    /// über dem Loop, sonst der globale (`None`: automatisch).
    pub fn hand_split(&self) -> Option<u8> {
        match self.split_scope() {
            SplitScope::Section { start, end, .. } => self
                .song
                .hand_edits
                .exact(start, end)
                .map_or(self.global_hand_split(), |s| s.split),
            SplitScope::Global => self.global_hand_split(),
        }
    }

    /// Gibt es im Loop-Bereich eine Korrektur, die „Zurücksetzen“ entfernen würde?
    pub fn section_edited(&self) -> bool {
        match self.split_scope() {
            SplitScope::Section { start, end, .. } => self.song.hand_edits.touches(start, end),
            SplitScope::Global => false,
        }
    }

    /// Den Song für eine Korrektur der Hände ändern (`edit` gibt `true` bei einer Änderung).
    /// Nur die Noten wechseln die Hand (Stimmen und Auswahl bleiben); Roll und Warte-Plan
    /// neu, der Ton startet mit dem neu geteilten Song an derselben Stelle neu (wie beim
    /// SoundFont-Wechsel).
    fn edit_hands(&mut self, edit: impl FnOnce(&mut song::Song) -> bool) -> bool {
        let mut song = (*self.song).clone();
        if !edit(&mut song) {
            return false;
        }
        self.song = Arc::new(song);
        self.rebuild_view_data();
        self.restart_sound();
        true
    }

    /// Trennpunkt im aktuellen Bereich setzen oder dort zurück zur Automatik.
    pub fn set_hand_split(&mut self, split: Option<u8>) {
        let split = split.map(|k| k.clamp(HAND_SPLIT_MIN, HAND_SPLIT_MAX));
        match self.split_scope() {
            SplitScope::Section { start, end, .. } => {
                self.edit_hands(|song| song.set_section_split(start, end, split))
            }
            SplitScope::Global => self.edit_hands(|song| song.set_hand_split(split)),
        };
    }

    /// −/+ am Trennpunkt: von der Automatik aus erst der passende Punkt
    /// ([`hands::suggest_split`], im Loop [`hands::suggest_split_in`]), dann um `delta`
    /// Halbtöne.
    pub fn nudge_hand_split(&mut self, delta: i8) {
        let base = match self.split_scope() {
            SplitScope::Section { start, end, .. } => {
                hands::suggest_split_in(&self.song, start, end)
            }
            SplitScope::Global => hands::suggest_split(&self.song),
        };
        let Some(base) = base else {
            return;
        };
        let key = base.saturating_add_signed(delta);
        self.set_hand_split(Some(key));
    }

    /// „Zurücksetzen“ im Loop: Abschnitt und Einzelnoten dort weg, die Noten folgen wieder
    /// dem globalen Trennpunkt.
    pub fn reset_section_split(&mut self) {
        if let SplitScope::Section { start, end, .. } = self.split_scope() {
            self.edit_hands(|song| song.clear_section(start, end));
        }
    }

    /// Klick auf eine Note der Klavierstimme bei Pause (Index in `self.notes`): Sie wechselt
    /// die Hand, ein zweiter Klick nimmt das zurück. `true`, wenn sich etwas geändert hat.
    pub fn toggle_note_hand(&mut self, roll_index: usize) -> bool {
        if self.clock.is_playing() {
            return false;
        }
        let Some(note) = self.notes.get(roll_index).filter(|n| n.look.hand.is_some()) else {
            return false;
        };
        let index = note.index;
        self.edit_hands(|song| song.toggle_note_hand(index))
    }

    pub fn apply_preset(&mut self, preset: Preset) {
        self.set_mix(preset.mix(&self.song.voices));
    }

    /// Neue Auswahl übernehmen. Hörbar: Gain an den Audio-Thread (nur für geänderte Stimmen).
    /// Sichtbar: Roll, Timeline und Live-Ziele neu, die Uhr bleibt unberührt (Position und
    /// Play/Pause bleiben, auch während der Wiedergabe).
    pub(crate) fn set_mix(&mut self, mix: Vec<VoiceMix>) {
        self.send_gains(&mix);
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

    /// Gains für die Stimmen, deren Lautstärke sich gegenüber `self.mix` ändert.
    fn send_gains(&self, mix: &[VoiceMix]) {
        for (voice, (old, new)) in self.mix.iter().zip(mix).enumerate() {
            if old.gain() != new.gain() {
                self.clock.set_voice_gain(voice, new.gain());
            }
        }
    }

    /// Sprache der Oberfläche: die gewählte, sonst die des Systems.
    pub fn lang(&self) -> Lang {
        self.ui_lang_choice.unwrap_or(self.system_lang)
    }

    /// Texte der Oberfläche in der geltenden Sprache.
    pub fn texts(&self) -> &'static crate::i18n::Texts {
        crate::i18n::texts(self.lang())
    }

    /// Notennamen-System, das gilt: das gewählte, sonst das der Sprache.
    pub fn note_naming(&self) -> NoteNaming {
        self.note_naming_choice
            .unwrap_or_else(|| self.lang().note_naming())
    }

    /// Notennamen-System wählen (`None`: wie die Sprache).
    pub(crate) fn set_note_naming(&mut self, choice: Option<NoteNaming>) {
        let before = self.note_naming();
        self.note_naming_choice = choice;
        self.respell_if_changed(before);
    }

    /// Sprache wählen (`None`: wie das System), auch beim Start (Bibliothek, Systemsprache).
    /// Ohne Neustart: Stimmennamen, Akkorde (folgen die Tonnamen der Sprache), „Zuletzt
    /// geöffnet“ und das native Menü bekommen die neue Sprache. Offene Hinweise behalten ihren
    /// Text, bis sie verschwinden; nur „Lädt Klänge…“ wechselt mit.
    pub(crate) fn set_ui_lang(&mut self, choice: Option<Lang>) {
        let (before, naming_before) = (self.lang(), self.note_naming());
        let loading_before = self.texts().sound.loading;
        self.ui_lang_choice = choice;
        let lang = self.lang();
        crate::i18n::set_current(lang);
        if lang == before {
            return;
        }
        if self.audio_notice.as_deref() == Some(loading_before) {
            self.audio_notice = Some(self.texts().sound.loading.to_string());
        }
        // Die Stimmennamen stehen nur in der View (nicht in der Roll), die baut sich neu.
        Arc::make_mut(&mut self.song).name_voices(lang);
        self.respell_if_changed(naming_before);
        crate::menu::set_system_labels(self.texts());
        self.refresh_recent();
    }

    /// Hat sich das geltende Notennamen-System seit `before` geändert, bekommen Akkorde und
    /// Notenbalken neue Namen; die Erkennung selbst läuft nicht neu. `true`, wenn neu gebaut.
    fn respell_if_changed(&mut self, before: NoteNaming) -> bool {
        let naming = self.note_naming();
        if naming == before {
            return false;
        }
        self.chords = Arc::new(
            self.chords
                .as_ref()
                .clone()
                .spelled(&self.song.keys, naming),
        );
        self.rebuild_view_data();
        true
    }

    /// Pedal-Anzeige an/aus (Menü „Aa“): Spur in der Roll und Zeichen über der Klaviatur.
    pub fn set_show_pedal(&mut self, on: bool) {
        if self.show_pedal != on {
            self.show_pedal = on;
            self.rebuild_view_data();
        }
    }

    /// Dynamik-Anzeige an/aus (Menü „Aa“): Die Noten bekommen ihre Stufen neu.
    pub fn set_show_dynamics(&mut self, on: bool) {
        if self.show_dynamics != on {
            self.show_dynamics = on;
            self.rebuild_view_data();
        }
    }

    /// Roll und Timeline aus `mix` neu bauen und der Display-Clock geben.
    pub(crate) fn rebuild_view_data(&mut self) {
        let ViewData {
            timeline,
            notes,
            looks,
            pedal,
            flat,
            has_pedal,
        } = build_view_data(
            &self.song,
            &self.mix,
            &self.chords,
            self.hand_mode,
            self.note_naming(),
            self.show_dynamics,
        );
        self.pedal = pedal;
        self.dynamics_flat = flat;
        self.has_pedal = has_pedal;
        let shown_pedal = if self.show_pedal {
            self.pedal.clone()
        } else {
            Arc::default()
        };
        let live = live_targets(&timeline, &looks, shown_pedal);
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
}
