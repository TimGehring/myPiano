//! Uhren ohne Ton: ein Anker mit austauschbarer Zeitquelle (Wanduhr, virtuelle Zeit).

use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::practice::{self, WaitPlan, Waiter};

use super::*;

/// Zustand einer Anker-Uhr: Anker, eingestellter Loop, Warte-Modus.
struct Anchored {
    anchor: ClockAnchor,
    span: Option<LoopSpan>,
    waiter: Waiter,
}

impl Anchored {
    /// Warte-Modus: Position bis `now` nachziehen. Haltepunkte, über die sie gelaufen ist, sind
    /// passiert (sie waren frei, sonst stünde sie davor), ein Loop-Umbruch setzt den `Waiter`
    /// auf A. Danach steht der Anker auf (Position, `now`) mit neuer Grenze. Ohne Warte-Modus
    /// nichts (der Anker bleibt, wie er ist).
    fn sync(&mut self, now: f64) {
        if !self.waiter.is_active() {
            return;
        }
        let a = self.anchor;
        let linear = a.linear(now);
        if let Some(l) = a.looping
            && linear >= l.end
        {
            self.waiter.seek(l.start);
        }
        let pos = a.fold(linear);
        self.waiter.advance_to(pos, practice::window(a.speed));
        self.anchor = ClockAnchor { pos, at: now, ..a };
        self.bound();
    }

    /// `until` neu: nächster Haltepunkt ab der Anker-Position.
    fn bound(&mut self) {
        let a = &mut self.anchor;
        a.until = a.pos + hold_distance(a.pos, a.looping, &self.waiter);
    }
}

/// Anker plus Zeitquelle; `WallClock` und `VirtualClock` unterscheiden sich nur in `now`.
struct AnchoredClock<F> {
    now: F,
    state: Mutex<Anchored>,
}

impl<F: Fn() -> f64 + Send + Sync> AnchoredClock<F> {
    fn new(now: F) -> Self {
        AnchoredClock {
            now,
            state: Mutex::new(Anchored {
                anchor: ClockAnchor::START,
                span: None,
                waiter: Waiter::default(),
            }),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, Anchored> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn anchor(&self) -> ClockAnchor {
        self.state().anchor
    }

    /// Neuer Anker; danach entscheidet [`ClockAnchor::engage`] neu, ob der Loop greift.
    /// `seeks`: Die Position springt, der Warte-Modus fängt dort neu an.
    fn update(&self, seeks: bool, f: impl FnOnce(&ClockAnchor, f64) -> ClockAnchor) {
        let now = (self.now)();
        let mut state = self.state();
        state.sync(now);
        let span = state.span;
        state.anchor = f(&state.anchor, now).engage(span);
        if seeks {
            let pos = state.anchor.pos;
            state.waiter.seek(pos);
        }
        state.bound();
    }
}

impl<F: Fn() -> f64 + Send + Sync> Clock for AnchoredClock<F> {
    fn position(&self) -> f64 {
        let now = (self.now)();
        let mut state = self.state();
        state.sync(now);
        state.anchor.position(now)
    }
    fn is_playing(&self) -> bool {
        self.anchor().playing
    }
    fn speed(&self) -> f64 {
        self.anchor().speed
    }
    fn play(&self) {
        self.update(false, |a, now| a.play(now));
    }
    fn pause(&self) {
        self.update(false, |a, now| a.pause(now));
    }
    fn seek(&self, pos_s: f64) {
        self.update(true, |a, now| a.seek(now, pos_s));
    }
    fn set_speed(&self, speed: f64) {
        self.update(false, |a, now| a.set_speed(now, speed));
    }
    fn set_loop(&self, span: Option<LoopSpan>) {
        let now = (self.now)();
        let mut state = self.state();
        state.sync(now);
        state.span = span;
        state.anchor = state.anchor.rebase(now).engage(span);
        state.bound();
    }
    fn loop_span(&self) -> Option<LoopSpan> {
        self.state().span
    }
    fn is_looping(&self) -> bool {
        self.anchor().looping.is_some()
    }
    fn set_wait(&self, plan: Option<Arc<WaitPlan>>) {
        let now = (self.now)();
        let mut state = self.state();
        state.sync(now);
        state.anchor = state.anchor.rebase(now);
        let pos = state.anchor.pos;
        state.waiter.set_plan(plan, pos);
        state.bound();
    }
    fn wait_plan(&self) -> Option<Arc<WaitPlan>> {
        self.state().waiter.plan().cloned()
    }
    /// Zählt für den Warte-Modus. Gibt der Anschlag den Haltepunkt frei, an dem die Uhr steht,
    /// läuft sie ab jetzt weiter (der Anker steht nach `sync` auf jetzt).
    fn note_input(&self, key: u8, velocity: u8, _sound: bool) {
        let now = (self.now)();
        let mut state = self.state();
        if !state.waiter.is_active() || velocity == 0 {
            return;
        }
        state.sync(now);
        let (pos, speed) = (state.anchor.pos, state.anchor.speed);
        state.waiter.press(key, pos, practice::window(speed));
        state.bound();
    }
}

/// Uhr auf Basis von `Instant`, wenn es keinen Ton gibt.
pub struct WallClock(AnchoredClock<Box<dyn Fn() -> f64 + Send + Sync>>);

impl WallClock {
    pub fn new() -> WallClock {
        let start = Instant::now();
        WallClock(AnchoredClock::new(Box::new(move || {
            start.elapsed().as_secs_f64()
        })))
    }
}

impl Default for WallClock {
    fn default() -> WallClock {
        WallClock::new()
    }
}

/// Uhr mit von außen gesetzter Zeit (`set_time`), für Runes virtuelle Zeit und Tests.
pub struct VirtualClock {
    inner: AnchoredClock<Box<dyn Fn() -> f64 + Send + Sync>>,
    time: std::sync::Arc<Mutex<f64>>,
}

impl Default for VirtualClock {
    fn default() -> VirtualClock {
        VirtualClock::new()
    }
}

impl VirtualClock {
    pub fn new() -> VirtualClock {
        let time = std::sync::Arc::new(Mutex::new(0.0));
        let source = time.clone();
        VirtualClock {
            inner: AnchoredClock::new(Box::new(move || {
                *source.lock().unwrap_or_else(|e| e.into_inner())
            })),
            time,
        }
    }

    /// Setzt die Uhrzeit (Sekunden seit Start, z. B. `t` aus Runes `poll`).
    pub fn set_time(&self, t: f64) {
        *self.time.lock().unwrap_or_else(|e| e.into_inner()) = t;
    }
}

macro_rules! delegate_clock {
    ($ty:ty, $($field:tt)+) => {
        impl Clock for $ty {
            fn position(&self) -> f64 { self.$($field)+.position() }
            fn is_playing(&self) -> bool { self.$($field)+.is_playing() }
            fn speed(&self) -> f64 { self.$($field)+.speed() }
            fn play(&self) { self.$($field)+.play() }
            fn pause(&self) { self.$($field)+.pause() }
            fn seek(&self, pos_s: f64) { self.$($field)+.seek(pos_s) }
            fn set_speed(&self, speed: f64) { self.$($field)+.set_speed(speed) }
            fn set_loop(&self, span: Option<LoopSpan>) { self.$($field)+.set_loop(span) }
            fn loop_span(&self) -> Option<LoopSpan> { self.$($field)+.loop_span() }
            fn is_looping(&self) -> bool { self.$($field)+.is_looping() }
            fn set_wait(&self, plan: Option<Arc<WaitPlan>>) { self.$($field)+.set_wait(plan) }
            fn wait_plan(&self) -> Option<Arc<WaitPlan>> { self.$($field)+.wait_plan() }
            fn note_input(&self, key: u8, velocity: u8, sound: bool) {
                self.$($field)+.note_input(key, velocity, sound)
            }
        }
    };
}
delegate_clock!(WallClock, 0);
delegate_clock!(VirtualClock, inner);
