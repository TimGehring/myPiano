//! Der Inhalt des Audio-Callbacks: Befehle anwenden, rendern, Anker veröffentlichen.

use std::sync::Arc;

use crate::playback::{Command, MidiEvent, Synth, Transport};
use crate::practice::WaitPlan;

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
        }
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

    /// Ein Ton vom Keyboard: auf dem eigenen Synth (Anschlag nur mit `sound`, Loslassen immer,
    /// damit nichts hängt, wenn der Schalter inzwischen aus ist).
    fn play_live(&mut self, command: Command) {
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
        for chunk in data.chunks_mut(MAX_FRAMES * self.channels) {
            let n = chunk.len() / self.channels;
            let (left, right) = (&mut self.left[..n], &mut self.right[..n]);
            self.transport
                .render(self.sample_rate, &mut self.synth, left, right);
            let (live_left, live_right) = (&mut self.live_left[..n], &mut self.live_right[..n]);
            self.live.render(live_left, live_right);
            for i in 0..n {
                left[i] += live_left[i];
                right[i] += live_right[i];
            }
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
