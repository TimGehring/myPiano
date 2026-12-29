//! Wiedergabe-Engine im Audio-Thread und ihre Uhr, ohne Gerät und ohne Synthesizer. Der Ton
//! ist die Master-Clock.
//!
//! ```text
//! UI-Thread ──(seq, Command)──▶ rtrb ──▶ Audio-Callback: Engine
//!                                         Transport (Sequencer) → Synth → Samples
//! Display-Clock ◀── triple_buffer ◀────── Published { anchor, applied, … }
//! ```
//!
//! - [`Engine`] ist der Inhalt des Callbacks: testbar mit einem Fake-Synth. Den echten Stream
//!   öffnet `adapters::cpal_output`, den Synthesizer liefert `adapters::soundfont_synth` (oder
//!   `midi_out::OutSink` für ein externes Gerät).
//! - [`AudioClock`] ist der [`Clock`] für UI und Display-Clock. Er schickt Befehle und liest
//!   den zuletzt veröffentlichten Anker.
//!
//! **Zeitbasis:** Anker-Zeiten (`ClockAnchor::at`) sind Sekunden auf der Uhr des Streams
//! (`StreamInstant`, auf macOS `mach_absolute_time`). Der Callback bekommt dafür den Zeitpunkt,
//! an dem sein erstes Sample tatsächlich aus dem Gerät kommt (`timestamp().playback`, enthält
//! Puffer, Geräte-Latenz und Safety-Offset). Die Display-Clock liest „jetzt“ über
//! [`StreamNow`] auf derselben Uhr. So ist die Ausgabelatenz eingerechnet, ohne zwei Uhren
//! ineinander umzurechnen.
//!
//! **Echtzeit:** Im Callback keine Allokation, kein Lock, keine Ausgabe. Puffer werden in
//! [`Engine::new`] angelegt, Befehle kommen über `rtrb`, der Anker geht über `triple_buffer`.

mod audio_clock;
mod callback;
mod master;

use std::sync::Arc;

use rtrb::{Consumer, Producer, RingBuffer};

use crate::playback::{ClockAnchor, Command, STALL_S};
use crate::practice::WaitPlan;

pub use audio_clock::{AudioClock, StreamNow};
pub use callback::Engine;
pub use master::{GAIN_RAMP_S, MAX_GAIN, Master, SOFT_CLIP_THRESHOLD, soft_clip};

/// Platz für Befehle, die der Audio-Thread noch nicht abgeholt hat. Er holt bei jedem Puffer
/// (alle paar ms) alle ab; 256 reichen auch für schnelles Ziehen am Tempo-Regler und für
/// schnelles Spielen auf dem Keyboard (ein Befehl pro Anschlag und pro Loslassen).
const COMMAND_CAPACITY: usize = 256;

/// Warte-Pläne auf dem Weg zum Audio-Thread und alte auf dem Rückweg (zum Freigeben).
const PLAN_CAPACITY: usize = 4;

const TRASH_CAPACITY: usize = 8;

/// Frames pro Render-Durchgang. Größere cpal-Puffer werden in mehreren Durchgängen gefüllt.
const MAX_FRAMES: usize = 4096;

/// Was der Audio-Thread nach jedem Puffer veröffentlicht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Published {
    /// Song-Position des ersten Samples dieses Puffers, `at` = wann es zu hören ist. `pos` ist
    /// **linear** (ohne Loop-Umbruch gezählt), `looping` der aktive Loop zum Falten.
    pub anchor: ClockAnchor,
    /// Laufende Nummer des letzten verarbeiteten Befehls.
    pub applied: u64,
    pub buffer_frames: u32,
    /// `playback − callback`: Puffer + Geräte-Latenz.
    pub latency_s: f64,
    /// Anzahl der Callbacks bisher (0 = Stream läuft noch nicht).
    pub callbacks: u64,
    /// Lineare Position des letzten Play/Seek. Davor hat der Ton nicht begonnen, also geht auch
    /// die extrapolierte Position nie darunter (siehe [`Published::position`]).
    pub floor: f64,
    /// Loop-Umbrüche bisher (nach diesem Puffer), für `Clock::loop_passes`.
    pub wraps: u64,
}

impl Published {
    /// Song-Position zur Stream-Zeit `now`.
    ///
    /// Bewusst **ohne** Klemme auf `now ≥ at` (anders als [`ClockAnchor::position`]): `at` liegt
    /// um die Ausgabelatenz in der Zukunft, und die ist meist länger als ein Puffer (gemessen
    /// 14 ms gegenüber 11,6 ms). Mit Klemme stünde die Position bis zum nächsten Puffer still,
    /// die Roll ruckelte im Puffertakt. `now < at` heißt einfach: gerade ist ein früheres
    /// Sample zu hören. Nur direkt nach Play/Seek gibt es kein früheres, daher `floor`.
    ///
    /// Gefaltet wird erst danach: Linear ist die Extrapolation über einen Loop-Umbruch hinweg
    /// stetig, vorwärts (über B hinaus → ab A) wie rückwärts (kurz nach dem Umbruch ist noch
    /// das Ende vor B zu hören). Im Warte-Modus endet sie am nächsten Haltepunkt
    /// (`anchor.until`), dort steht auch der Ton.
    ///
    /// Steht der Stream ([`Published::stalled`]), läuft die Position nicht weiter: Ohne neue
    /// Puffer ist auch nichts mehr zu hören (Wächter für Unterbrechungen, [[ipad-port]] Nr. 12).
    pub fn position(&self, now: f64) -> f64 {
        let a = &self.anchor;
        let now = if self.callbacks > 0 {
            now.min(a.at + STALL_S)
        } else {
            now
        };
        let linear = if a.playing {
            (a.pos + (now - a.at) * a.speed).max(self.floor)
        } else {
            a.pos
        };
        a.fold(linear.min(a.until))
    }
}

impl Published {
    /// Spielt die Uhr, aber seit [`STALL_S`] nach dem letzten Puffer kam keiner mehr?
    pub fn stalled(&self, now: f64) -> bool {
        self.anchor.playing && self.callbacks > 0 && now > self.anchor.at + STALL_S
    }
}

impl Default for Published {
    fn default() -> Self {
        Published {
            anchor: ClockAnchor::START,
            applied: 0,
            buffer_frames: 0,
            latency_s: 0.0,
            callbacks: 0,
            floor: 0.0,
            wraps: 0,
        }
    }
}

// ───────────────────────────── Engine (Audio-Thread) ─────────────────────────────

/// Die Ringpuffer zwischen [`AudioClock`] (UI-Seite) und [`Engine`] (Audio-Thread).
pub struct EngineLinks {
    commands: Consumer<(u64, Command)>,
    plans: Consumer<Option<Arc<WaitPlan>>>,
    trash: Producer<Arc<WaitPlan>>,
    publish: triple_buffer::Input<Published>,
}

/// Die UI-Seite der Ringpuffer, für [`AudioClock::new`].
pub struct ClockLinks {
    commands: Producer<(u64, Command)>,
    plans: Producer<Option<Arc<WaitPlan>>>,
    trash: Consumer<Arc<WaitPlan>>,
    published: triple_buffer::Output<Published>,
}

/// Legt alle Ringpuffer für einen Stream an.
pub fn links() -> (EngineLinks, ClockLinks) {
    let (commands_in, commands_out) = RingBuffer::new(COMMAND_CAPACITY);
    let (plans_in, plans_out) = RingBuffer::new(PLAN_CAPACITY);
    let (trash_in, trash_out) = RingBuffer::new(TRASH_CAPACITY);
    let (publish, published) = triple_buffer::TripleBuffer::new(&Published::default()).split();
    (
        EngineLinks {
            commands: commands_out,
            plans: plans_out,
            trash: trash_in,
            publish,
        },
        ClockLinks {
            commands: commands_in,
            plans: plans_in,
            trash: trash_out,
            published,
        },
    )
}

#[cfg(test)]
pub(crate) mod tests;
