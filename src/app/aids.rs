//! Übe-Hilfen (Schritt 15): Vorzähler und „Tempo steigern“ bedienen. Die Regeln stehen im
//! Kern (`playback::CountIn`, `aids::TempoRamp`), hier nur Zustand, Uhr und Anzeige.

use super::*;

use crate::aids::{RampSettings, RampStatus, TempoRamp};
use crate::playback::{CountIn, CountInSettings};

/// Übe-Hilfen eines Songs (gespeichert pro Song) und was „Tempo steigern“ gerade zählt.
pub struct AidsState {
    pub count_in: CountInSettings,
    /// Taktzahl, die Taste V beim Einschalten nimmt (die zuletzt gewählte, Standard 1).
    last_bars: u32,
    pub ramp: TempoRamp,
    /// Zuletzt gesehener Stand von [`Clock::loop_passes`].
    seen_passes: u64,
    /// Stand des Zählers falscher Noten zu Beginn des laufenden Durchlaufs.
    wrong_at_pass: u32,
}

impl AidsState {
    pub(crate) fn new(speed_pct: f32) -> AidsState {
        AidsState {
            count_in: CountInSettings::default(),
            last_bars: 1,
            ramp: TempoRamp::new(RampSettings::default(), speed_pct),
            seen_passes: 0,
            wrong_at_pass: 0,
        }
    }
}

/// Was der Kontext-Satz der Übe-Hilfen sagt (mit `**fett**`), `None` = nichts an. `ramp_on`
/// ohne `ramp` (kein Loop): Steigern wartet auf einen Loop.
pub fn aids_context(
    count_in: CountInSettings,
    ramp_on: bool,
    ramp: Option<RampStatus>,
    keys: bool,
) -> Option<String> {
    let mut parts = Vec::new();
    if count_in.on() {
        let bars = if count_in.bars == 1 {
            "1 Takt"
        } else {
            "2 Takte"
        };
        parts.push(if count_in.each_pass {
            format!("myPiano zählt **{bars}** vor, auch vor jedem Loop-Durchlauf.")
        } else {
            format!("myPiano zählt vor dem Start **{bars}** vor.")
        });
    }
    match ramp {
        Some(status) => parts.push(format!("Tempo steigern: **{}**", status.text())),
        None if ramp_on && keys => parts.push(
            "Tempo steigern wirkt erst mit einem Loop: setze ihn mit **A** und **B**.".into(),
        ),
        // Touch ohne Tastatur: Loop per langem Druck auf die Leiste.
        None if ramp_on => parts.push(
            "Tempo steigern wirkt erst mit einem Loop: halte dazu die **Fortschrittsleiste** \
             gedrückt."
                .into(),
        ),
        None => {}
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

impl State {
    // ─────────── Vorzähler ───────────

    /// Segment Aus / 1 Takt / 2 Takte.
    pub fn set_count_in_bars(&mut self, bars: u32) {
        let bars = bars.min(CountInSettings::MAX_BARS);
        if bars > 0 {
            self.aids.last_bars = bars;
        }
        self.aids.count_in.bars = bars;
        self.apply_loop();
    }

    /// Taste V: Vorzähler aus ↔ zuletzt gewählte Taktzahl.
    pub fn toggle_count_in(&mut self) {
        if self.start_screen {
            return;
        }
        let bars = if self.aids.count_in.on() {
            0
        } else {
            self.aids.last_bars
        };
        self.set_count_in_bars(bars);
    }

    /// Schalter „vor jedem Loop-Durchlauf“.
    pub fn set_count_in_each_pass(&mut self, on: bool) {
        self.aids.count_in.each_pass = on;
        self.apply_loop();
    }

    /// Vorzähler für einen Start an `at`, wenn er an ist.
    pub(crate) fn count_in_at(&self, at: f64) -> Option<CountIn> {
        self.aids.count_in.before(&self.song.beats, at)
    }

    /// Der Loop, wie die Uhr ihn bekommt (mit Vorzähler vor jedem Durchlauf).
    pub fn clock_loop(&self) -> Option<LoopSpan> {
        self.active_loop()
            .map(|l| self.aids.count_in.apply_to(&self.song.beats, l))
    }

    // ─────────── Tempo steigern ───────────

    /// „Tempo steigern“ wirkt nur mit eingeschaltetem Loop.
    pub fn ramp_available(&self) -> bool {
        self.active_loop().is_some() && !self.start_screen
    }

    /// „nur wenn fehlerfrei“ ist nur mit Keyboard prüfbar.
    pub fn ramp_clean_available(&self) -> bool {
        self.input.device().is_some()
    }

    /// Was die Seitenleiste zeigt: Stand, wenn Steigern an ist und wirkt.
    pub fn ramp_status(&self) -> Option<RampStatus> {
        (self.aids.ramp.settings.on && self.ramp_available()).then(|| self.aids.ramp.status())
    }

    /// Neue Einstellungen; eingeschaltet oder neuer Start setzt das Start-Tempo.
    pub fn set_ramp(&mut self, settings: RampSettings) {
        if let Some(pct) = self.aids.ramp.configure(settings) {
            self.apply_speed(pct);
        }
        self.aids.seen_passes = self.clock.loop_passes();
        self.aids.wrong_at_pass = self.input.wrong_notes();
    }

    pub fn toggle_ramp(&mut self) {
        if !self.ramp_available() && !self.aids.ramp.settings.on {
            return;
        }
        let s = self.aids.ramp.settings;
        self.set_ramp(RampSettings { on: !s.on, ..s });
    }

    pub fn toggle_ramp_clean(&mut self) {
        let s = self.aids.ramp.settings;
        self.set_ramp(RampSettings {
            clean_only: !s.clean_only,
            ..s
        });
    }

    pub fn nudge_ramp(&mut self, which: RampField, steps: i32) {
        let s = self.aids.ramp.settings;
        self.set_ramp(match which {
            RampField::Start => s.nudge_start(steps),
            RampField::Target => s.nudge_target(steps),
            RampField::Step => s.nudge_step(steps),
        });
    }

    /// In `poll`: Sind seit dem letzten Mal Loop-Durchläufe zu Ende gegangen, bekommt „Tempo
    /// steigern“ jeden mit den falschen Noten darin. `true`, wenn sich die Anzeige ändert
    /// (Tempo-Regler, „Durchlauf N“): View neu, einmal pro Durchlauf.
    pub(crate) fn poll_passes(&mut self) -> bool {
        let passes = self.clock.loop_passes();
        if passes < self.aids.seen_passes {
            // Andere Uhr (neuer Stream): zählt von vorn.
            self.aids.seen_passes = passes;
        }
        let done = passes - self.aids.seen_passes;
        if done == 0 {
            return false;
        }
        self.aids.seen_passes = passes;
        let wrong_now = self.input.wrong_notes();
        let wrong = wrong_now.wrapping_sub(self.aids.wrong_at_pass);
        self.aids.wrong_at_pass = wrong_now;
        if self.ramp_status().is_none() {
            return false;
        }
        let keyboard = self.ramp_clean_available();
        let mut tempo = None;
        for i in 0..done {
            // Mehrere auf einmal (sehr kurzer Loop): die Fehler gehören zum ersten.
            let w = keyboard.then_some(if i == 0 { wrong } else { 0 });
            tempo = self.aids.ramp.pass_done(w).or(tempo);
        }
        if let Some(pct) = tempo {
            self.apply_speed(pct);
        }
        true
    }
}

/// Welcher Stepper von „Tempo steigern“.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RampField {
    Start,
    Target,
    Step,
}
