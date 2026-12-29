//! Wechsel von der Wanduhr zur Audio-Uhr zur Laufzeit.

use std::sync::Arc;

use crate::practice::WaitPlan;

use super::*;

/// Eine Uhr, die sich zur Laufzeit austauschen lässt: Die App startet mit der `WallClock` und
/// wechselt zur `AudioClock`, sobald die SoundFont im Hintergrund geladen ist. Display-Clock und
/// UI behalten dasselbe `Arc`.
pub struct SwitchClock {
    inner: std::sync::RwLock<std::sync::Arc<dyn Clock>>,
}

impl SwitchClock {
    pub fn new(clock: std::sync::Arc<dyn Clock>) -> SwitchClock {
        SwitchClock {
            inner: std::sync::RwLock::new(clock),
        }
    }

    fn current(&self) -> std::sync::Arc<dyn Clock> {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Wechselt zu `next` und übergibt Tempo, Loop, Warte-Plan, Position und Play/Pause: Die
    /// neue Uhr macht dort weiter, wo die alte gerade steht (die alte wird angehalten).
    /// Angeschlagene Tasten eines Haltepunkts gehen dabei verloren.
    /// Gibt die alte Uhr zurück (angehalten), damit sie der Aufrufer fallen lässt, wann er
    /// will (siehe `retire_clock` in `main`).
    pub fn switch_to(&self, next: std::sync::Arc<dyn Clock>) -> std::sync::Arc<dyn Clock> {
        let mut inner = self.inner.write().unwrap_or_else(|e| e.into_inner());
        let old = inner.clone();
        let playing = old.is_playing();
        if playing {
            old.pause();
        }
        next.set_speed(old.speed());
        next.set_loop(old.loop_span());
        next.set_wait(old.wait_plan());
        next.seek(old.position());
        if playing {
            next.play();
        }
        *inner = next;
        old
    }
}

impl Clock for SwitchClock {
    fn position(&self) -> f64 {
        self.current().position()
    }
    fn is_playing(&self) -> bool {
        self.current().is_playing()
    }
    fn speed(&self) -> f64 {
        self.current().speed()
    }
    fn play(&self) {
        self.current().play()
    }
    fn pause(&self) {
        self.current().pause()
    }
    fn seek(&self, pos_s: f64) {
        self.current().seek(pos_s)
    }
    fn set_speed(&self, speed: f64) {
        self.current().set_speed(speed)
    }
    fn set_voice_gain(&self, voice: usize, gain: f32) {
        self.current().set_voice_gain(voice, gain)
    }
    fn set_output_gain(&self, gain: f32) {
        self.current().set_output_gain(gain)
    }
    fn set_loop(&self, span: Option<LoopSpan>) {
        self.current().set_loop(span)
    }
    fn loop_span(&self) -> Option<LoopSpan> {
        self.current().loop_span()
    }
    fn is_looping(&self) -> bool {
        self.current().is_looping()
    }
    fn set_wait(&self, plan: Option<Arc<WaitPlan>>) {
        self.current().set_wait(plan)
    }
    fn wait_plan(&self) -> Option<Arc<WaitPlan>> {
        self.current().wait_plan()
    }
    fn note_input(&self, key: u8, velocity: u8, sound: bool) {
        self.current().note_input(key, velocity, sound)
    }
    fn sustain_input(&self, value: u8, sound: bool) {
        self.current().sustain_input(value, sound)
    }
    fn play_counted(&self, count_in: CountIn) {
        self.current().play_counted(count_in)
    }
    /// Zählt die aktuelle Uhr; nach einem Wechsel beginnt sie neu (die App übernimmt einen
    /// kleineren Wert nur, siehe `State::poll_passes`).
    fn loop_passes(&self) -> u64 {
        self.current().loop_passes()
    }
    fn set_display_delay(&self, delay_s: f64) {
        self.current().set_display_delay(delay_s)
    }
    fn stalled(&self) -> bool {
        self.current().stalled()
    }
    fn display_delay(&self) -> f64 {
        self.current().display_delay()
    }
}
