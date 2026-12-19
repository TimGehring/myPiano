//! Töne vom MIDI-Keyboard im Display-Clock-Thread: Kontur, Feedback, Weitergabe an die Uhr.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::input::InputFeed;
use crate::playback::Clock;
use crate::practice::{self, KeySet};
use crate::timeline::Timeline;

use super::LiveTargets;

/// Liest die Töne vom Keyboard ([`InputFeed`]) und verteilt sie: Kontur der gedrückten Tasten,
/// Feedback (nur während der Wiedergabe, auch beim Warten), [`Clock::note_input`] (Warte-Modus,
/// „über die App spielen“). Lebt im Display-Clock-Thread, headless im `State`.
pub struct InputSide {
    feed: InputFeed,
    /// „Meine Töne über die App spielen“, gesetzt vom UI-Thread.
    sound: Arc<AtomicBool>,
    /// Falsche Anschläge während der Wiedergabe (für „Tempo steigern, nur wenn fehlerfrei“).
    wrong: Arc<AtomicU32>,
    held: KeySet,
    generation: u64,
}

impl InputSide {
    pub fn new(feed: InputFeed, sound: Arc<AtomicBool>, wrong: Arc<AtomicU32>) -> InputSide {
        InputSide {
            feed,
            sound,
            wrong,
            held: KeySet::EMPTY,
            generation: 0,
        }
    }

    /// Alles abholen und verteilen. Hat die Verbindung gewechselt (Gerät weg oder neu), gelten
    /// vorher alle gedrückten Tasten als losgelassen: Ein abgezogenes Gerät schickt kein Note Off.
    pub fn drain(&mut self, clock: &dyn Clock, timeline: &Timeline, targets: &LiveTargets) {
        let sound = self.sound.load(Ordering::Relaxed);
        if self.feed.reconnected(&mut self.generation) {
            for key in self.held.iter() {
                clock.note_input(key, 0, sound);
            }
            self.held = KeySet::EMPTY;
        }
        let held = &mut self.held;
        let wrong = &self.wrong;
        self.feed.drain(|msg| {
            if msg.velocity > 0 {
                *held = held.with(msg.key);
                clock.note_input(msg.key, msg.velocity, sound);
                if clock.is_playing() {
                    let window = practice::window(clock.speed());
                    let ok = practice::judge(&timeline.onsets, clock.position(), msg.key, window);
                    targets.flash(msg.key, ok);
                    if !ok {
                        wrong.fetch_add(1, Ordering::Relaxed);
                    }
                }
            } else {
                *held = held.without(msg.key);
                clock.note_input(msg.key, 0, sound);
            }
        });
        targets.show_pressed(self.held);
    }
}
