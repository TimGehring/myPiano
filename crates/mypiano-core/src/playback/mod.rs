//! Wiedergabe-Zeitachse: Wo im Song sind wir gerade?
//!
//! Reines Rust ohne Rune und Audio (siehe `docs/architecture.md`). Positionen sind immer
//! Song-Sekunden. Das Übe-Tempo (`speed`) bestimmt nur, wie schnell die Position wächst.
//!
//! - [`WallClock`]: echte Uhr (`Instant`), wenn es keinen Ton gibt (keine SoundFont, kein Gerät).
//! - [`VirtualClock`]: Zeit wird von außen gesetzt (Runes `poll` headless, Tests).
//! - [`Sequencer`]: macht aus dem Song MIDI-Events für den Synth (`advance`, `seek`, Gains pro
//!   Stimme).
//! - [`Transport`]: Sequencer + Play/Pause + Tempo, verarbeitet [`Command`]s und rendert über
//!   einen [`Synth`]. Läuft im Audio-Callback (`audio`), ist aber selbst ohne Soundkarte testbar.
//! - [`LoopSpan`]: Loop A–B. Der Sequencer bricht an B sample-genau auf A um, die Anker tragen
//!   den aktiven Loop und falten ihre Extrapolation (siehe [[0008-loop-und-fortschrittsleiste]]).
//! - Warte-Modus: Mit einem [`WaitPlan`] hält die Uhr vor jedem Haltepunkt, bis seine Tasten
//!   angeschlagen sind (`practice::Waiter`). Der `Transport` hält sample-genau, die Anker tragen
//!   die Grenze als `until` (siehe [[0012-midi-keyboard-und-warte-modus]]).
//! - Vorzähler: [`CountIn`] ist ein Bereich vor der Startstelle (bzw. vor A), in dem die
//!   Song-Noten stumm sind und es klickt (siehe [[0018-vorzaehler-und-tempo-steigern]]).

mod anchored;
mod clock;
pub mod count_in;
mod sequencer;
mod switch;
mod transport;

pub use anchored::{VirtualClock, WallClock};
pub use clock::{Clock, ClockAnchor, LoopSpan, STALL_S, hold_distance};
pub use count_in::{Click, CountIn, CountInSettings};
pub use sequencer::{MidiEvent, Sequencer};
pub use switch::SwitchClock;
pub use transport::{Command, Synth, Transport};

#[cfg(test)]
mod tests;
