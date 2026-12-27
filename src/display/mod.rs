//! Display-Clock: liest die Song-Position aus einer [`Clock`] und setzt daraus die Live-Werte
//! der UI (Roll-Offset, Tasten-Glow, Zeitanzeige), ohne `view()` neu aufzurufen.
//!
//! Die Berechnung „Position → Frame“ ist die reine Funktion [`Timeline::frame`] (`timeline`).
//! Der Thread ([`DisplayClock::spawn`]) und Runes headless `poll` schreiben den Frame über
//! [`LiveTargets::show`] in die Live-Werte.
//!
//! Töne vom MIDI-Keyboard holt [`InputSide`] ab (im Thread, headless in `poll`): Kontur der
//! gedrückten Tasten, Feedback grün/rot und Weitergabe an die Uhr (Warte-Modus, Ton).

mod input_side;
mod live_targets;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, Thread};
use std::time::Duration;

use rune::Waker;

use crate::playback::Clock;
use crate::timeline::{Timeline, stop_at_end};

pub use input_side::InputSide;
pub use live_targets::{LiveTargets, ShowCache};

/// Takt des Display-Clock-Threads während der Wiedergabe.
const TICK: Duration = Duration::from_micros(8_333); // ~120 Hz

/// Vorschau-Position beim Ziehen auf der Fortschrittsleiste: Solange sie gesetzt ist, zeigt
/// die Display-Clock sie statt der Uhr (die Uhr bekommt erst beim Loslassen ein Seek). Klone
/// teilen sich den Wert; lock-frei (`f64`-Bits, NaN = keine).
#[derive(Clone)]
pub struct Scrub(Arc<AtomicU64>);

impl Default for Scrub {
    fn default() -> Self {
        Scrub(Arc::new(AtomicU64::new(f64::NAN.to_bits())))
    }
}

impl Scrub {
    pub fn set(&self, pos: Option<f64>) {
        let bits = pos.filter(|p| p.is_finite()).unwrap_or(f64::NAN).to_bits();
        self.0.store(bits, Ordering::Relaxed);
    }

    pub fn get(&self) -> Option<f64> {
        let pos = f64::from_bits(self.0.load(Ordering::Relaxed));
        (!pos.is_nan()).then_some(pos)
    }

    /// Was gerade zu zeigen ist: die Vorschau, sonst die Uhr.
    pub fn position(&self, clock: &dyn Clock) -> f64 {
        self.get().unwrap_or_else(|| clock.position())
    }
}

/// Was die Display-Clock gerade zeigt: Timeline und die Live-Werte, an die die View bindet.
/// Ändert sich die Stimmenwahl oder der Song, kommt ein neues `Shown` (siehe
/// [`DisplayClock::show`]); der Thread läuft dabei weiter.
pub struct Shown {
    pub timeline: Arc<Timeline>,
    pub targets: LiveTargets,
}

/// Griff auf den laufenden Display-Clock-Thread.
pub struct DisplayClock {
    thread: Thread,
    shown: Arc<Mutex<Arc<Shown>>>,
}

impl DisplayClock {
    /// Startet den Thread. Er rechnet während der Wiedergabe mit ~120 Hz und schläft (`park`)
    /// bei Pause. Nach jeder Änderung an der Clock [`Self::wake`] aufrufen. Am Songende hält er
    /// die Clock an und ruft `rebuild`, damit die View den Play-Button aktualisiert. `input`:
    /// Töne vom Keyboard; ein Anschlag weckt ihn (`unpark`), auch während der Wiedergabe.
    pub fn spawn(
        clock: Arc<dyn Clock>,
        scrub: Scrub,
        shown: Shown,
        rebuild: Waker,
        mut input: InputSide,
    ) -> DisplayClock {
        let shown = Arc::new(Mutex::new(Arc::new(shown)));
        let slot = shown.clone();
        let handle = thread::Builder::new()
            .name("display-clock".into())
            .spawn(move || {
                let current = || slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let mut now = current();
                let mut frame = now.timeline.empty_frame();
                let mut cache = ShowCache::default();
                let measure = crate::perf::on();
                loop {
                    let tick = measure.then(std::time::Instant::now);
                    // Pro Tick ein `Arc`-Klon; nur bei einem neuen `Shown` wird allokiert.
                    let next = current();
                    if !Arc::ptr_eq(&next, &now) {
                        now = next;
                        frame = now.timeline.empty_frame();
                        cache = ShowCache::default();
                    }
                    let scrubbing = scrub.get();
                    if scrubbing.is_none() && stop_at_end(clock.as_ref(), now.timeline.duration_s) {
                        rebuild();
                    }
                    input.drain(clock.as_ref(), &now.timeline, &now.targets);
                    let pos = scrubbing.unwrap_or_else(|| clock.position());
                    now.timeline.frame_into(pos, &mut frame);
                    now.targets.show(&frame, &mut cache);
                    if let Some(tick) = tick {
                        crate::perf::display_tick(tick.elapsed());
                    }
                    if clock.is_playing() {
                        // Nicht `sleep`: Ein Anschlag (`unpark`) soll sofort ankommen.
                        thread::park_timeout(TICK);
                    } else {
                        // Ein `wake()` zwischen `is_playing` und `park` geht nicht verloren:
                        // `unpark` vorher lässt das nächste `park` sofort zurückkehren.
                        thread::park();
                    }
                }
            })
            .expect("Display-Clock-Thread starten");
        DisplayClock {
            thread: handle.thread().clone(),
            shown,
        }
    }

    pub fn wake(&self) {
        self.thread.unpark();
    }

    /// Der Thread (der Keyboard-Feed weckt ihn nach jedem Anschlag).
    pub fn thread(&self) -> Thread {
        self.thread.clone()
    }

    /// Tauscht Timeline und Live-Ziele aus (neue Stimmenwahl, neuer Song) und weckt den Thread.
    pub fn show(&self, shown: Shown) {
        *self.shown.lock().unwrap_or_else(|e| e.into_inner()) = Arc::new(shown);
        self.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::KeyRange;
    use crate::song::Voice;
    use crate::song::mix::VoiceMix;
    use crate::style;
    use crate::timeline::tests::{song, timeline};
    use live_targets::DEFAULT_GLOW;

    #[test]
    fn live_targets_receive_the_frame() {
        let t = timeline();
        let live = LiveTargets::new(&t);
        let mut cache = ShowCache::default();
        live.show(&t.frame(1.2), &mut cache);
        assert_eq!(live.roll_offset.get(), [0.0, 120.0]);
        assert_eq!(live.key_glow[t.range.index(64).unwrap()].get(), 1.0);
        assert_eq!(live.key_glow[t.range.index(67).unwrap()].get(), 0.0);
        // Glow in der Farbe der Stimme (wie in der Roll), nie geleuchtet: `DEFAULT_GLOW`.
        let e4 = live.key_color[t.range.index(64).unwrap()].get();
        assert_eq!(e4, style::rgb(style::voice_rgb(0)));
        assert_eq!(
            live.key_color[t.range.index(67).unwrap()].get(),
            DEFAULT_GLOW
        );
        // Aktuelle Zeit live, Gesamtdauer statisch daneben (Schritt 7: Gesamtzeit in text-3).
        assert_eq!(&*live.time.get(), "0:01");
        assert_eq!(live.total, "0:03");
    }

    /// Akkorde kommen aus der Zeitleiste, auch von ausgeblendeten Stimmen.
    #[test]
    fn chords_follow_the_position_independent_of_visibility() {
        // C-Dur 0–1 s, Am 1–2 s, Schlagraster 0,5 s; Stimme 1 (Begleitung) ist ausgeblendet.
        let mut s = song(&[
            (72, 0.0, 2.0),
            (48, 0.0, 1.0),
            (52, 0.0, 1.0),
            (55, 0.0, 1.0),
            (45, 1.0, 1.0),
            (48, 1.0, 1.0),
            (52, 1.0, 1.0),
        ]);
        for n in s.notes.iter_mut().skip(1) {
            n.voice = 1;
        }
        s.voices = vec![Voice::for_test(0, 0, 1), Voice::for_test(1, 0, 6)];
        s.beats = crate::song::Beat::regular(0.5, 4, s.duration_s);
        let mix = [VoiceMix::SHOWN, VoiceMix::HEARD];
        let t = Timeline::new(
            &s,
            &mix,
            Arc::new(s.chords(crate::theory::NoteNaming::German)),
            KeyRange::for_notes([72]),
            100.0,
        );
        let names = |pos| {
            let f = t.frame(pos);
            (
                f.chord.as_deref().map(str::to_owned),
                f.next_chord.as_deref().map(str::to_owned),
            )
        };
        assert_eq!(names(0.2), (Some("C".into()), Some("Am".into())));
        assert_eq!(names(1.5), (Some("Am".into()), None));

        let live = LiveTargets::new(&t);
        let mut cache = ShowCache::default();
        live.show(&t.frame(0.2), &mut cache);
        assert_eq!((&*live.chord.get(), &*live.next_chord.get()), ("C", "Am"));
        live.show(&t.frame(1.5), &mut cache);
        assert_eq!((&*live.chord.get(), &*live.next_chord.get()), ("Am", ""));
        live.show(&t.frame(2.5), &mut cache);
        assert_eq!((&*live.chord.get(), &*live.next_chord.get()), ("", ""));
    }
}
