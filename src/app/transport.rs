//! Wiedergabe bedienen: Play/Pause, Sprung, Tempo, Loop A–B, Takt vor/zurück, Fortschrittsleiste.

use super::*;

/// ← springt an den Anfang des vorigen Takts statt des aktuellen, wenn dieser erst so kurz
/// (Echtzeit-Sekunden) läuft.
pub(crate) const BACK_TOLERANCE_S: f64 = 0.25;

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

impl State {
    /// Nach jeder Änderung an der Clock: Live-Werte nachziehen.
    pub(crate) fn clock_changed(&self) {
        match &self.driver {
            Driver::Threaded {
                display: Some(display),
                ..
            } => display.wake(),
            Driver::Threaded { display: None, .. } | Driver::Virtual(_) => self.show_now(),
        }
    }

    /// Setzt die Live-Werte direkt für die angezeigte Position (ohne Thread).
    pub(crate) fn show_now(&self) {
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
    pub(crate) fn apply_loop(&mut self) {
        let span = self.clock_loop();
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

    pub(crate) fn progress_time(&self, at: f32) -> f64 {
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
        self.tap.notice = None;
        if self.clock.is_playing() {
            self.clock.pause();
        } else {
            self.reload_after_memory();
            if self.clock.position() >= self.timeline.duration_s {
                self.clock.seek(0.0); // am Ende: von vorn
            }
            // Vorzähler vor der Startstelle (Schritt 15).
            match self.count_in_at(self.clock.position()) {
                Some(count_in) => self.clock.play_counted(count_in),
                None => self.clock.play(),
            }
        }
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

    /// Tempo-Regler (von Hand): „Tempo steigern“ übernimmt den Wert als neuen Stand.
    pub fn set_speed_pct(&mut self, pct: f32) {
        self.apply_speed(pct);
        self.aids.ramp.adopt(self.speed_pct);
    }

    /// Tempo an die Uhr (auch von „Tempo steigern“).
    pub(crate) fn apply_speed(&mut self, pct: f32) {
        self.speed_pct = pct.clamp(25.0, 100.0);
        self.clock.set_speed(f64::from(self.speed_pct) / 100.0);
        self.clock_changed();
    }
}
