//! Übe-Hilfen (Schritt 15): „Tempo steigern“ als reine Zustandsmaschine. Den Vorzähler
//! beschreibt [`crate::playback::CountIn`]; siehe [[0018-vorzaehler-und-tempo-steigern]].

pub use crate::playback::CountInSettings;

/// Tempo-Grenzen wie am Regler (Prozent).
pub const MIN_PCT: u32 = 25;
pub const MAX_PCT: u32 = 100;
/// Start und Ziel ändern sich in diesen Schritten.
pub const PCT_STEP: u32 = 5;
pub const MIN_STEP_PCT: u32 = 1;
pub const MAX_STEP_PCT: u32 = 20;

/// Einstellungen für „Tempo steigern“ (pro Song).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RampSettings {
    pub on: bool,
    pub start_pct: u32,
    pub target_pct: u32,
    pub step_pct: u32,
    /// Nur nach einem Durchlauf ohne falsche Note steigern (nur mit Keyboard prüfbar).
    pub clean_only: bool,
}

impl Default for RampSettings {
    fn default() -> RampSettings {
        RampSettings {
            on: false,
            start_pct: 60,
            target_pct: 100,
            step_pct: 5,
            clean_only: false,
        }
    }
}

impl RampSettings {
    /// In die Grenzen gebracht: Start und Ziel 25–100, Start ≤ Ziel, Schritt 1–20.
    pub fn fitted(self) -> RampSettings {
        let target_pct = self.target_pct.clamp(MIN_PCT, MAX_PCT);
        RampSettings {
            target_pct,
            start_pct: self.start_pct.clamp(MIN_PCT, target_pct),
            step_pct: self.step_pct.clamp(MIN_STEP_PCT, MAX_STEP_PCT),
            ..self
        }
    }

    /// Start um `steps` × 5 % (das Ziel rückt mit, wenn der Start darüber wandert).
    pub fn nudge_start(self, steps: i32) -> RampSettings {
        let start_pct = nudge(self.start_pct, steps * PCT_STEP as i32, MIN_PCT, MAX_PCT);
        RampSettings {
            start_pct,
            target_pct: self.target_pct.max(start_pct),
            ..self
        }
    }

    /// Ziel um `steps` × 5 % (der Start rückt mit, wenn das Ziel darunter wandert).
    pub fn nudge_target(self, steps: i32) -> RampSettings {
        let target_pct = nudge(self.target_pct, steps * PCT_STEP as i32, MIN_PCT, MAX_PCT);
        RampSettings {
            target_pct,
            start_pct: self.start_pct.min(target_pct),
            ..self
        }
    }

    /// Schritt um `steps` × 1 %.
    pub fn nudge_step(self, steps: i32) -> RampSettings {
        RampSettings {
            step_pct: nudge(self.step_pct, steps, MIN_STEP_PCT, MAX_STEP_PCT),
            ..self
        }
    }
}

fn nudge(value: u32, by: i32, min: u32, max: u32) -> u32 {
    (i64::from(value) + i64::from(by)).clamp(i64::from(min), i64::from(max)) as u32
}

/// Was „Tempo steigern“ gerade zeigt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RampStatus {
    Running { pass: u32, pct: f32, target: u32 },
    Reached { pass: u32, target: u32 },
}

impl RampStatus {
    /// „Durchlauf 3 · 70 % → 100 %“ bzw. „Durchlauf 9 · Zieltempo erreicht“.
    pub fn text(&self) -> String {
        match *self {
            RampStatus::Running { pass, pct, target } => {
                format!("Durchlauf {pass} · {} % → {target} %", pct.round())
            }
            RampStatus::Reached { pass, .. } => {
                format!("Durchlauf {pass} · Zieltempo erreicht")
            }
        }
    }
}

/// „Tempo steigern“: nach jedem Loop-Durchlauf um `step_pct`, bis `target_pct` erreicht ist.
/// Die App meldet Durchläufe ([`Self::pass_done`]) und setzt das zurückgegebene Tempo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TempoRamp {
    pub settings: RampSettings,
    /// Laufender Durchlauf ab 1.
    pass: u32,
    current: f32,
}

impl TempoRamp {
    /// Mit `current_pct` als Stand (z. B. das Tempo beim Laden des Songs), Durchlauf 1.
    pub fn new(settings: RampSettings, current_pct: f32) -> TempoRamp {
        TempoRamp {
            settings: settings.fitted(),
            pass: 1,
            current: current_pct,
        }
    }

    /// Von vorn: Durchlauf 1, Start-Tempo (das die App setzt).
    pub fn start(&mut self) -> f32 {
        self.pass = 1;
        self.current = self.settings.start_pct as f32;
        self.current
    }

    pub fn pass(&self) -> u32 {
        self.pass
    }

    pub fn current_pct(&self) -> f32 {
        self.current
    }

    pub fn reached(&self) -> bool {
        self.current >= self.settings.target_pct as f32
    }

    pub fn status(&self) -> RampStatus {
        let target = self.settings.target_pct;
        if self.reached() {
            RampStatus::Reached {
                pass: self.pass,
                target,
            }
        } else {
            RampStatus::Running {
                pass: self.pass,
                pct: self.current,
                target,
            }
        }
    }

    /// Ein Durchlauf ist vorbei. `wrong`: falsche Noten darin (`None` = kein Keyboard, die
    /// Bedingung „nur wenn fehlerfrei“ ist dann nicht prüfbar und gilt als erfüllt). Gibt das
    /// neue Tempo zurück, wenn es sich ändert.
    pub fn pass_done(&mut self, wrong: Option<u32>) -> Option<f32> {
        self.pass += 1;
        if !self.settings.on || self.reached() {
            return None;
        }
        if self.settings.clean_only && wrong.is_some_and(|w| w > 0) {
            return None;
        }
        let target = self.settings.target_pct as f32;
        self.current = (self.current + self.settings.step_pct as f32).min(target);
        Some(self.current)
    }

    /// Tempo-Regler von Hand bewegt: Das ist ab jetzt der Stand.
    pub fn adopt(&mut self, pct: f32) {
        self.current = pct;
    }

    /// Neue Einstellungen. Gibt das Tempo zurück, das jetzt gelten soll: eingeschaltet oder
    /// anderer Start → von vorn mit dem Start-Tempo; Ziel unter dem Stand → das Ziel.
    pub fn configure(&mut self, settings: RampSettings) -> Option<f32> {
        let settings = settings.fitted();
        let old = std::mem::replace(&mut self.settings, settings);
        if !settings.on {
            return None;
        }
        if !old.on || old.start_pct != settings.start_pct {
            return Some(self.start());
        }
        let target = settings.target_pct as f32;
        if self.current > target {
            self.current = target;
            return Some(target);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on() -> RampSettings {
        RampSettings {
            on: true,
            ..RampSettings::default()
        }
    }

    /// Standard 60/100/5: neun Durchläufe bis zum Ziel, dann bleibt es.
    #[test]
    fn steps_up_each_pass_until_the_target() {
        let mut r = TempoRamp::new(RampSettings::default(), 100.0);
        assert_eq!(r.configure(on()), Some(60.0));
        assert_eq!(r.status().text(), "Durchlauf 1 · 60 % → 100 %");
        for want in [65.0, 70.0, 75.0, 80.0, 85.0, 90.0, 95.0] {
            assert_eq!(r.pass_done(None), Some(want));
        }
        assert_eq!(r.status().text(), "Durchlauf 8 · 95 % → 100 %");
        assert_eq!(r.pass_done(None), Some(100.0));
        assert!(r.reached());
        assert_eq!(r.status().text(), "Durchlauf 9 · Zieltempo erreicht");
        assert_eq!(r.pass_done(None), None);
        assert_eq!(r.pass(), 10);
    }

    /// Der letzte Schritt landet genau auf dem Ziel.
    #[test]
    fn the_last_step_stops_at_the_target() {
        let mut r = TempoRamp::new(
            RampSettings {
                step_pct: 15,
                target_pct: 80,
                ..on()
            },
            60.0,
        );
        assert_eq!(r.pass_done(None), Some(75.0));
        assert_eq!(r.pass_done(None), Some(80.0));
        assert_eq!(r.pass_done(None), None);
    }

    /// „nur wenn fehlerfrei“: falsche Noten halten das Tempo, ohne Keyboard zählt es nicht.
    #[test]
    fn clean_only_waits_for_a_pass_without_mistakes() {
        let mut r = TempoRamp::new(
            RampSettings {
                clean_only: true,
                ..on()
            },
            60.0,
        );
        assert_eq!(r.pass_done(Some(2)), None);
        assert_eq!(r.current_pct(), 60.0);
        assert_eq!(r.pass(), 2, "der Durchlauf zählt trotzdem");
        assert_eq!(r.pass_done(Some(0)), Some(65.0));
        assert_eq!(r.pass_done(None), Some(70.0), "ohne Keyboard nicht prüfbar");
        // Ohne Bedingung zählen Fehler nicht.
        let mut r = TempoRamp::new(on(), 60.0);
        assert_eq!(r.pass_done(Some(5)), Some(65.0));
    }

    /// Regler von Hand: neuer Stand, von dort geht es weiter.
    #[test]
    fn a_manual_tempo_becomes_the_current_value() {
        let mut r = TempoRamp::new(on(), 60.0);
        r.pass_done(None);
        r.adopt(82.0);
        assert_eq!(r.pass_done(None), Some(87.0));
        r.adopt(100.0);
        assert!(r.reached());
        assert_eq!(r.pass_done(None), None);
    }

    /// Ausgeschaltet zählt es nur.
    #[test]
    fn off_does_nothing() {
        let mut r = TempoRamp::new(RampSettings::default(), 70.0);
        assert_eq!(r.pass_done(None), None);
        assert_eq!(r.current_pct(), 70.0);
    }

    #[test]
    fn settings_stay_in_bounds() {
        let s = RampSettings::default();
        assert_eq!(s.nudge_start(-10).start_pct, 25);
        let up = s.nudge_start(20);
        assert_eq!((up.start_pct, up.target_pct), (100, 100));
        let down = s.nudge_target(-10);
        assert_eq!((down.start_pct, down.target_pct), (50, 50));
        assert_eq!(s.nudge_step(-10).step_pct, 1);
        assert_eq!(s.nudge_step(30).step_pct, 20);
        let odd = RampSettings {
            start_pct: 90,
            target_pct: 70,
            step_pct: 0,
            ..s
        }
        .fitted();
        assert_eq!((odd.start_pct, odd.target_pct, odd.step_pct), (70, 70, 1));
    }

    /// Neues Ziel unter dem Stand: sofort das Ziel; anderer Start: von vorn.
    #[test]
    fn changing_settings() {
        let mut r = TempoRamp::new(on(), 60.0);
        r.pass_done(None);
        r.pass_done(None);
        assert_eq!(r.configure(on().nudge_target(-7)), Some(65.0));
        assert!(r.reached());
        assert_eq!(r.configure(r.settings.nudge_start(1)), Some(65.0));
        assert_eq!(r.pass(), 1);
        assert_eq!(r.configure(r.settings.nudge_step(2)), None);
    }
}
