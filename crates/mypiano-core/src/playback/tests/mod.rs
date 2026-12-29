use std::sync::Arc;

use crate::practice::WaitPlan;
use crate::song::{ControlKind, Song};

use super::transport::EVENT_BLOCK;
use super::*;

mod clocks;
mod count_in;
mod device;
mod dynamics;
mod sequencer;
mod transport;
mod wait;

use crate::song::{ControlEvent, Note, SongInfo, Voice};

/// (midi, start, dauer, stimme, kanal)
fn song(notes: &[(u8, f64, f64, usize, u8)], controls: &[(f64, u8, ControlKind)]) -> Song {
    let notes: Vec<Note> = notes
        .iter()
        .map(|&(midi, start_s, duration_s, voice, channel)| Note {
            midi,
            start_s,
            duration_s,
            velocity: 100,
            voice,
            channel,
        })
        .collect();
    let voices = notes.iter().map(|n| n.voice).max().map_or(0, |v| v + 1);
    Song {
        info: SongInfo::default(),
        keys: Default::default(),
        hands: None,
        hand_edits: Default::default(),
        hand_auto: Default::default(),
        voices: (0..voices).map(|i| Voice::for_test(i, 0, 0)).collect(),
        duration_s: notes.iter().map(Note::end_s).fold(0.0, f64::max),
        notes,
        controls: controls
            .iter()
            .map(|&(time_s, channel, kind)| ControlEvent {
                time_s,
                channel,
                kind,
            })
            .collect(),
        beats: Vec::new(),
    }
}

fn on(channel: u8, key: u8, velocity: u8) -> MidiEvent {
    MidiEvent::NoteOn {
        channel,
        key,
        velocity,
    }
}

fn off(channel: u8, key: u8) -> MidiEvent {
    MidiEvent::NoteOff { channel, key }
}

fn program(channel: u8, p: u8) -> MidiEvent {
    MidiEvent::Control {
        channel,
        kind: ControlKind::Program(p),
    }
}

/// Was ein interner Synth sieht: `Chase` und `AllNotesOff` sind nur fürs externe Gerät
/// (eigene Tests unten).
fn internal(e: &MidiEvent) -> bool {
    !matches!(e, MidiEvent::Chase | MidiEvent::AllNotesOff)
}

fn advance(seq: &mut Sequencer, dt: f64) -> Vec<MidiEvent> {
    let mut v = Vec::new();
    seq.advance(dt, &mut |e| v.push(e));
    v.retain(internal);
    v
}

fn seek(seq: &mut Sequencer, pos: f64) -> Vec<MidiEvent> {
    let mut v = Vec::new();
    seq.seek(pos, &mut |e| v.push(e));
    v
}

/// C4 0–2 s (Spur 0, Programm 0→ Klavier), E4 1–1,5 s (Spur 1, Kanal 1, Streicher),
/// Snare bei 1 s auf Kanal 10 (Index 9).
fn demo() -> Sequencer {
    Sequencer::new(&song(
        &[
            (60, 0.0, 2.0, 0, 0),
            (64, 1.0, 0.5, 1, 1),
            (38, 1.0, 0.1, 1, 9),
        ],
        &[
            (0.0, 0, ControlKind::Program(0)),
            (0.0, 1, ControlKind::Program(48)),
            (1.2, 1, ControlKind::Program(40)),
        ],
    ))
}

/// Zählt Samples und merkt sich, nach wie vielen Samples welches Event kam.
#[derive(Default)]
struct FakeSynth {
    rendered: usize,
    log: Vec<(usize, MidiEvent)>,
    /// `Chase` und `AllNotesOff` (nur fürs externe Gerät).
    external: Vec<(usize, MidiEvent)>,
}

impl Synth for FakeSynth {
    fn midi(&mut self, event: MidiEvent) {
        if internal(&event) {
            self.log.push((self.rendered, event));
        } else {
            self.external.push((self.rendered, event));
        }
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        assert_eq!(left.len(), right.len());
        self.rendered += left.len();
    }
}

const SR: f64 = 48_000.0;

fn render_seconds(t: &mut Transport, synth: &mut FakeSynth, seconds: f64) {
    let frames = (seconds * SR) as usize;
    let mut buf = vec![0.0; 512];
    let mut right = vec![0.0; 512];
    let mut done = 0;
    while done < frames {
        let n = 512.min(frames - done);
        t.render(SR, synth, &mut buf[..n], &mut right[..n]);
        done += n;
    }
}

fn note_on_times(synth: &FakeSynth) -> Vec<(f64, u8)> {
    synth
        .log
        .iter()
        .filter_map(|&(at, e)| match e {
            MidiEvent::NoteOn { key, .. } => Some((at as f64 / SR, key)),
            _ => None,
        })
        .collect()
}

fn span(start: f64, end: f64) -> Option<LoopSpan> {
    LoopSpan::new(start, end)
}

fn cc(channel: u8, controller: u8, value: u8) -> MidiEvent {
    MidiEvent::Control {
        channel,
        kind: ControlKind::Controller { controller, value },
    }
}

fn set_loop(seq: &mut Sequencer, l: Option<LoopSpan>) -> Vec<MidiEvent> {
    let mut v = Vec::new();
    let shown = seq.position();
    seq.set_loop(l, shown, &mut |e| v.push(e));
    v
}

/// Loop 1–2 s: C3 hält über den ganzen Loop, E4 (1,5–2,5) klingt an B noch, das Pedal geht
/// im Loop runter, das Instrument wechselt im Loop.
fn loop_song() -> Sequencer {
    Sequencer::new(&song(
        &[
            (48, 0.0, 3.0, 0, 0),
            (60, 1.0, 0.5, 0, 0),
            (64, 1.5, 1.0, 0, 0),
            (67, 2.5, 0.5, 0, 0),
        ],
        &[
            (0.0, 0, ControlKind::Program(0)),
            (
                1.2,
                0,
                ControlKind::Controller {
                    controller: 64,
                    value: 127,
                },
            ),
            (1.6, 0, ControlKind::Program(5)),
        ],
    ))
}

fn cc7(channel: u8, value: u8) -> MidiEvent {
    cc(channel, 7, value)
}

fn loop_transport(speed: f64, l: Option<LoopSpan>) -> (Transport, FakeSynth) {
    let mut t = Transport::new(Sequencer::new(&song(
        &[(48, 0.0, 3.0, 0, 0), (60, 0.5, 0.25, 0, 0)],
        &[],
    )));
    let mut synth = FakeSynth::default();
    t.apply(Command::SetSpeed(speed), &mut synth);
    t.apply(
        Command::SetLoop {
            span: l,
            shown: 0.0,
        },
        &mut synth,
    );
    t.apply(Command::Play, &mut synth);
    (t, synth)
}

fn plan(gates: &[(f64, u8)]) -> Option<Arc<WaitPlan>> {
    Some(Arc::new(WaitPlan::build(gates.iter().copied())))
}

/// Melodie (Stimme 0): C4 bei 0,5 s, E4 bei 1,0 s. Begleitung (Stimme 1, Kanal 1): G3
/// lang 0–2 s, C3 kurz bei 0,75 s. Gewartet wird auf die Melodie.
fn melody_and_accompaniment() -> Transport {
    Transport::new(Sequencer::new(&song(
        &[
            (60, 0.5, 0.5, 0, 0),
            (64, 1.0, 0.5, 0, 0),
            (55, 0.0, 2.0, 1, 1),
            (48, 0.75, 0.1, 1, 1),
        ],
        &[],
    )))
}

fn press(t: &mut Transport, synth: &mut FakeSynth, key: u8) {
    t.apply(
        Command::NoteInput {
            key,
            velocity: 90,
            sound: false,
        },
        synth,
    );
}

fn events_since(synth: &FakeSynth, from: usize) -> Vec<MidiEvent> {
    synth.log[from..].iter().map(|&(_, e)| e).collect()
}

fn key_down(c: &dyn Clock, key: u8) {
    c.note_input(key, 90, false);
}
