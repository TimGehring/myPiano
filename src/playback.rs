//! Wiedergabe-Zeitachse: Wo im Song sind wir gerade?
//!
//! Reines Rust ohne Rune und Audio (siehe `docs/architecture.md`). Positionen sind immer
//! Song-Sekunden. Das Übe-Tempo (`speed`) bestimmt nur, wie schnell die Position wächst.
//!
//! - [`WallClock`]: echte Uhr (`Instant`), bis Schritt 3 der `AudioClock` sie ersetzt.
//! - [`VirtualClock`]: Zeit wird von außen gesetzt (Runes `poll` headless, Tests).

use std::sync::Mutex;
use std::time::Instant;

/// Gemeinsame Sicht auf eine Wiedergabe-Uhr. Alle Methoden nehmen `&self`, damit UI-Thread und
/// Display-Clock-Thread dieselbe Uhr über ein `Arc` teilen können.
pub trait Clock: Send + Sync {
    /// Aktuelle Song-Position in Sekunden.
    fn position(&self) -> f64;
    fn is_playing(&self) -> bool;
    fn speed(&self) -> f64;
    fn play(&self);
    fn pause(&self);
    /// Springt zu `pos_s` (Song-Sekunden); Play/Pause bleibt, wie es ist.
    fn seek(&self, pos_s: f64);
    /// Übe-Tempo, 1.0 = Originaltempo.
    fn set_speed(&self, speed: f64);

    fn toggle(&self) {
        if self.is_playing() {
            self.pause()
        } else {
            self.play()
        }
    }
}

/// Bezugspunkt: Bei Uhrzeit `at` war die Position `pos`; seitdem läuft sie mit `speed`,
/// falls `playing`. Jede Zustandsänderung setzt einen neuen Anker, so gibt es keine Sprünge.
/// Später auch das Format, in dem der Audio-Thread seine Position veröffentlicht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClockAnchor {
    pub pos: f64,
    pub at: f64,
    pub speed: f64,
    pub playing: bool,
}

impl ClockAnchor {
    pub const START: ClockAnchor = ClockAnchor {
        pos: 0.0,
        at: 0.0,
        speed: 1.0,
        playing: false,
    };

    pub fn position(&self, now: f64) -> f64 {
        if self.playing {
            self.pos + (now - self.at).max(0.0) * self.speed
        } else {
            self.pos
        }
    }

    /// Neuer Anker bei `now`, der an der aktuellen Position weiterläuft.
    fn rebase(&self, now: f64) -> ClockAnchor {
        ClockAnchor {
            pos: self.position(now),
            at: now,
            ..*self
        }
    }

    pub fn play(&self, now: f64) -> ClockAnchor {
        ClockAnchor {
            playing: true,
            ..self.rebase(now)
        }
    }

    pub fn pause(&self, now: f64) -> ClockAnchor {
        ClockAnchor {
            playing: false,
            ..self.rebase(now)
        }
    }

    pub fn seek(&self, now: f64, pos: f64) -> ClockAnchor {
        ClockAnchor {
            pos: pos.max(0.0),
            at: now,
            ..*self
        }
    }

    pub fn set_speed(&self, now: f64, speed: f64) -> ClockAnchor {
        ClockAnchor {
            speed: speed.max(0.0),
            ..self.rebase(now)
        }
    }
}

/// Anker plus Zeitquelle; `WallClock` und `VirtualClock` unterscheiden sich nur in `now`.
struct AnchoredClock<F> {
    now: F,
    anchor: Mutex<ClockAnchor>,
}

impl<F: Fn() -> f64 + Send + Sync> AnchoredClock<F> {
    fn new(now: F) -> Self {
        AnchoredClock {
            now,
            anchor: Mutex::new(ClockAnchor::START),
        }
    }

    fn anchor(&self) -> ClockAnchor {
        *self.anchor.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn update(&self, f: impl FnOnce(&ClockAnchor, f64) -> ClockAnchor) {
        let now = (self.now)();
        let mut anchor = self.anchor.lock().unwrap_or_else(|e| e.into_inner());
        *anchor = f(&anchor, now);
    }
}

impl<F: Fn() -> f64 + Send + Sync> Clock for AnchoredClock<F> {
    fn position(&self) -> f64 {
        self.anchor().position((self.now)())
    }
    fn is_playing(&self) -> bool {
        self.anchor().playing
    }
    fn speed(&self) -> f64 {
        self.anchor().speed
    }
    fn play(&self) {
        self.update(|a, now| a.play(now));
    }
    fn pause(&self) {
        self.update(|a, now| a.pause(now));
    }
    fn seek(&self, pos_s: f64) {
        self.update(|a, now| a.seek(now, pos_s));
    }
    fn set_speed(&self, speed: f64) {
        self.update(|a, now| a.set_speed(now, speed));
    }
}

/// Uhr auf Basis von `Instant`. Platzhalter bis zum `AudioClock` (Schritt 3).
pub struct WallClock(AnchoredClock<Box<dyn Fn() -> f64 + Send + Sync>>);

impl WallClock {
    pub fn new() -> WallClock {
        let start = Instant::now();
        WallClock(AnchoredClock::new(Box::new(move || {
            start.elapsed().as_secs_f64()
        })))
    }
}

/// Uhr mit von außen gesetzter Zeit (`set_time`), für Runes virtuelle Zeit und Tests.
pub struct VirtualClock {
    inner: AnchoredClock<Box<dyn Fn() -> f64 + Send + Sync>>,
    time: std::sync::Arc<Mutex<f64>>,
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
        }
    };
}
delegate_clock!(WallClock, 0);
delegate_clock!(VirtualClock, inner);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paused_clock_stands_still() {
        let c = VirtualClock::new();
        c.set_time(5.0);
        assert_eq!(c.position(), 0.0);
        assert!(!c.is_playing());
    }

    #[test]
    fn play_pause_seek_and_speed() {
        let c = VirtualClock::new();
        c.set_time(1.0);
        c.play();
        c.set_time(3.0);
        assert_eq!(c.position(), 2.0);

        c.set_speed(0.5); // ab hier halb so schnell, ohne Sprung
        assert_eq!(c.position(), 2.0);
        c.set_time(5.0);
        assert_eq!(c.position(), 3.0);

        c.pause();
        c.set_time(9.0);
        assert_eq!(c.position(), 3.0);

        c.seek(10.0);
        assert_eq!(c.position(), 10.0);
        c.play();
        c.set_time(10.0);
        assert_eq!(c.position(), 10.5);
        assert_eq!(c.speed(), 0.5);
    }

    #[test]
    fn toggle_flips_playing() {
        let c = VirtualClock::new();
        c.toggle();
        assert!(c.is_playing());
        c.toggle();
        assert!(!c.is_playing());
    }

    #[test]
    fn wall_clock_advances_while_playing() {
        let c = WallClock::new();
        c.play();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let p = c.position();
        assert!((0.015..1.0).contains(&p), "{p}");
        c.pause();
        let p = c.position();
        std::thread::sleep(std::time::Duration::from_millis(10));
        assert_eq!(c.position(), p);
    }
}
