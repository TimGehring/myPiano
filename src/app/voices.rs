//! Spurwahl (sichtbar/hörbar, Presets) und Seitenleiste.

use super::*;

/// Trennpunkt der Hände: nur Tasten A0–C8.
pub const HAND_SPLIT_MIN: u8 = 21;
pub const HAND_SPLIT_MAX: u8 = 108;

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

    /// Manueller Trennpunkt der Hände (`None`: automatisch), falls verstellbar.
    pub fn hand_split(&self) -> Option<u8> {
        self.song.hands.and_then(|h| h.split())
    }

    /// Trennpunkt setzen oder zurück zur Automatik. Nur die Noten wechseln die Hand (Stimmen
    /// und Auswahl bleiben); Roll und Warte-Plan neu, der Ton startet mit dem neu geteilten
    /// Song an derselben Stelle neu (wie beim SoundFont-Wechsel).
    pub fn set_hand_split(&mut self, split: Option<u8>) {
        let split = split.map(|k| k.clamp(HAND_SPLIT_MIN, HAND_SPLIT_MAX));
        let mut song = (*self.song).clone();
        if !song.set_hand_split(split) {
            return;
        }
        self.song = Arc::new(song);
        self.rebuild_view_data();
        self.restart_sound();
    }

    /// −/+ am Trennpunkt: von der Automatik aus erst der passende Punkt
    /// ([`hands::suggest_split`]), dann um `delta` Halbtöne.
    pub fn nudge_hand_split(&mut self, delta: i8) {
        let Some(base) = hands::suggest_split(&self.song) else {
            return;
        };
        let key = base.saturating_add_signed(delta);
        self.set_hand_split(Some(key));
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

    /// Roll und Timeline aus `mix` neu bauen und der Display-Clock geben.
    pub(crate) fn rebuild_view_data(&mut self) {
        let (timeline, notes, looks) =
            build_view_data(&self.song, &self.mix, &self.chords, self.hand_mode);
        let live = live_targets(&timeline, &looks);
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
