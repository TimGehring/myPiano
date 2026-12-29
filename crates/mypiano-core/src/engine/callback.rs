//! Der Inhalt des Audio-Callbacks: Befehle anwenden, rendern, Anker veröffentlichen.

use std::sync::Arc;

use crate::playback::{Command, MidiEvent, Synth, Transport};
use crate::practice::WaitPlan;
use crate::song::ControlKind;

use super::*;

/// Alles, was im Audio-Callback läuft.
pub struct Engine<S> {
    pub(super) transport: Transport,
    pub(super) synth: S,
    /// Eigener Synth für die Töne vom MIDI-Keyboard („Meine Töne über die App spielen“): Ein
    /// Seek (`Reset`) des Song-Synths schneidet sie so nicht ab, und kein Kanal des Songs wird
    /// belegt.
    pub(super) live: S,
    links: EngineLinks,
    /// Alter Warte-Plan, der noch nicht zurück in den UI-Thread passte (wird nie hier
    /// freigegeben).
    pub(super) pending_trash: Option<Arc<WaitPlan>>,
    left: Vec<f32>,
    right: Vec<f32>,
    live_left: Vec<f32>,
    live_right: Vec<f32>,
    sample_rate: f64,
    channels: usize,
    applied: u64,
    callbacks: u64,
    /// Stille-Wächter für den Song- und den Live-Synth (Ruhe-CPU, siehe [`Quiet`]).
    song_quiet: Quiet,
    live_quiet: Quiet,
    /// Clipper am Ausgang (nur beim eingebauten Klang, siehe [`Engine::with_master`]).
    master: Master,
}

/// Unter diesem Pegel (−100 dB) gilt ein Sample als Stille.
const QUIET_LEVEL: f32 = 1e-5;
/// So lange Stille ohne Befehl, bis ein Synth schlafen darf.
const QUIET_AFTER_S: f64 = 0.5;

/// Stille-Wächter: Liefert ein Synth [`QUIET_AFTER_S`] lang nur Stille und kam seitdem kein
/// Befehl, wird er nicht mehr gerendert; die Engine schreibt Nullen. Der nächste Befehl weckt
/// ihn (er rendert im selben Puffer weiter). Hall und Ausklang laufen also voll aus, und was
/// eingefroren wird, ist nicht mehr zu hören. Spart im Stand das Rendern zweier Synths pro
/// Puffer (Ruhe-CPU, Schritt 17).
#[derive(Default)]
struct Quiet {
    /// Frames Stille seit dem letzten hörbaren Sample oder Befehl.
    silent: usize,
    asleep: bool,
}

impl Quiet {
    fn wake(&mut self) {
        self.silent = 0;
        self.asleep = false;
    }

    /// Nach dem Rendern: Stille zählen; `may_sleep` (Song-Synth: nur im Stand).
    fn observe(&mut self, left: &[f32], right: &[f32], limit: usize, may_sleep: bool) {
        if left.iter().chain(right).all(|x| x.abs() < QUIET_LEVEL) {
            self.silent += left.len();
        } else {
            self.silent = 0;
        }
        self.asleep = may_sleep && self.silent >= limit;
    }
}

impl<S: Synth> Engine<S> {
    pub fn new(
        transport: Transport,
        synth: S,
        live: S,
        links: EngineLinks,
        sample_rate: u32,
        channels: usize,
    ) -> Engine<S> {
        Engine {
            transport,
            synth,
            live,
            links,
            pending_trash: None,
            left: vec![0.0; MAX_FRAMES],
            right: vec![0.0; MAX_FRAMES],
            live_left: vec![0.0; MAX_FRAMES],
            live_right: vec![0.0; MAX_FRAMES],
            sample_rate: f64::from(sample_rate),
            channels: channels.max(1),
            applied: 0,
            callbacks: 0,
            song_quiet: Quiet::default(),
            live_quiet: Quiet::default(),
            master: Master::off(),
        }
    }

    /// Mit Master-Stufe am Ausgang (eingebauter Klang). Ohne bleibt sie aus.
    pub fn with_master(mut self, master: Master) -> Engine<S> {
        self.master = master;
        self
    }

    /// Neue Warte-Pläne übernehmen. Der alte geht über den Rückgabe-Ring zurück; passt er nicht,
    /// bleibt er hier liegen, und neue warten, bis Platz ist.
    fn take_plans(&mut self) {
        loop {
            if let Some(old) = self.pending_trash.take()
                && let Err(rtrb::PushError::Full(old)) = self.links.trash.push(old)
            {
                self.pending_trash = Some(old);
                return;
            }
            let Ok(plan) = self.links.plans.pop() else {
                return;
            };
            self.pending_trash = self.transport.set_wait_plan(plan);
        }
    }

    /// Ein Ton oder das Pedal vom Keyboard: auf dem eigenen Synth (Anschlag und Treten nur mit
    /// `sound`, Loslassen und Lösen immer, damit nichts hängt, wenn der Schalter inzwischen aus
    /// ist).
    fn play_live(&mut self, command: Command) {
        if let Command::SustainInput { value, sound } = command
            && (sound || value < 64)
        {
            self.live.midi(MidiEvent::Control {
                channel: 0,
                kind: ControlKind::Controller {
                    controller: 64,
                    value: value.min(127),
                },
            });
        }
        if let Command::NoteInput {
            key,
            velocity,
            sound,
        } = command
        {
            let key = key & 0x7f;
            if velocity == 0 {
                self.live.midi(MidiEvent::NoteOff { channel: 0, key });
            } else if sound {
                self.live.midi(MidiEvent::NoteOn {
                    channel: 0,
                    key,
                    velocity: velocity.min(127),
                });
            }
        }
    }

    /// Läuft die Wiedergabe (auch im Vorzähler)? Für die Messung im Callback
    /// (`scripts/perf.sh`), getrennt nach Wiedergabe und Stand.
    pub fn is_playing(&self) -> bool {
        self.transport.is_playing()
    }

    /// Ein cpal-Callback: Befehle anwenden, `data` (interleaved) füllen, Anker veröffentlichen.
    /// `playback_s`: Stream-Zeit, zu der das erste Frame von `data` zu hören ist.
    pub fn process(&mut self, data: &mut [f32], playback_s: f64, latency_s: f64) {
        self.synth.begin_buffer(playback_s, self.sample_rate);
        self.live.begin_buffer(playback_s, self.sample_rate);
        self.take_plans();
        while let Ok((seq, command)) = self.links.commands.pop() {
            // Jeder Befehl kann den Song-Synth betreffen (Play, Seek, Lautstärke, Neuanschlag);
            // der Live-Synth hört nur auf Töne vom Keyboard.
            self.song_quiet.wake();
            if matches!(
                command,
                Command::NoteInput { .. } | Command::SustainInput { .. }
            ) {
                self.live_quiet.wake();
            }
            if let Command::SetOutputGain(gain) = command {
                self.master.set_gain(gain, self.sample_rate);
            }
            self.play_live(command);
            self.transport.apply(command, &mut self.synth);
            self.applied = seq;
        }
        let anchor = ClockAnchor {
            pos: self.transport.linear(),
            at: playback_s,
            speed: self.transport.speed(),
            playing: self.transport.is_playing(),
            looping: self.transport.engaged_loop(),
            until: self.transport.until_linear(),
        };
        let floor = self.transport.floor();
        let frames = data.len() / self.channels;
        let quiet_limit = (QUIET_AFTER_S * self.sample_rate) as usize;
        for chunk in data.chunks_mut(MAX_FRAMES * self.channels) {
            let n = chunk.len() / self.channels;
            let (left, right) = (&mut self.left[..n], &mut self.right[..n]);
            let playing = self.transport.is_playing();
            if self.song_quiet.asleep && !playing {
                // Im Stand rückt `Transport::render` nichts vor, es rendert nur den Synth.
                left.fill(0.0);
                right.fill(0.0);
            } else {
                self.transport
                    .render(self.sample_rate, &mut self.synth, left, right);
                self.song_quiet.observe(left, right, quiet_limit, !playing);
            }
            let (live_left, live_right) = (&mut self.live_left[..n], &mut self.live_right[..n]);
            if self.live_quiet.asleep {
                live_left.fill(0.0);
                live_right.fill(0.0);
            } else {
                self.live.render(live_left, live_right);
                self.live_quiet
                    .observe(live_left, live_right, quiet_limit, true);
            }
            for i in 0..n {
                left[i] += live_left[i];
                right[i] += live_right[i];
            }
            self.master.apply(left, right);
            for (i, frame) in chunk.chunks_exact_mut(self.channels).enumerate() {
                match frame {
                    [mono] => *mono = 0.5 * (left[i] + right[i]),
                    [l, r, rest @ ..] => {
                        *l = left[i];
                        *r = right[i];
                        rest.fill(0.0);
                    }
                    [] => {}
                }
            }
        }
        self.callbacks += 1;
        self.links.publish.write(Published {
            anchor,
            applied: self.applied,
            buffer_frames: frames as u32,
            latency_s,
            callbacks: self.callbacks,
            floor,
            wraps: self.transport.wraps(),
        });
    }
}
