//! Erzeugt `assets/midi/test-dynamics.mid`: eigene Noten mit Dynamik und Pedal, für die Tests
//! zu Dynamik und Pedal (`docs/design/dynamics.md`).
//!
//! `cargo run --example make_dynamics_mid`
//!
//! 480 Ticks pro Viertel, 120 BPM, 4/4, 16 Takte (32 s). Takt n beginnt bei `n × 1920`
//! (Takte hier ab 0 gezählt).
//! - Spur 0 „Tempo“: Tempo und Taktart.
//! - Spur 1 „Piano“ (Kanal 1, Flügel), beide Hände in einer Spur (die App trennt sie
//!   automatisch): rechts Viertel ab C4 aufwärts, links Halbe unter C3.
//!   - Takt 0–3 **Crescendo**: rechts Velocity 30 → 110 (16 Noten, gleichmäßig), links 15 tiefer.
//!   - Takt 4–7 **Decrescendo**: rechts 110 → 30, links 15 tiefer.
//!   - Takt 8–11 **betonte Noten**: rechts Schlag 1 mit 115, sonst 60; links 55.
//!   - Takt 12–15 **pp**: rechts abwechselnd 34/36, links 30.
//!   - **Pedal (CC64):** Takt 0–7 Nachtreten an jedem Taktstrich (hoch auf der Eins, 60 Ticks
//!     = 62,5 ms später wieder runter, im Takt 0 nur runter), Takt 8–11 ohne Pedal (hoch auf der
//!     Eins von Takt 8), ab Takt 12 lang über zwei Takte, auf der Eins von Takt 14 schnelles
//!     Nachtreten (30 Ticks = 31 ms), auf Schlag 3 von Takt 15 Halbpedal (70), am Ende hoch.
//! - Spur 2 „Strings“ (Kanal 2, Streicher): eine Ganze pro Takt, immer Velocity 80 (flach).

use midly::num::{u4, u7, u24, u28};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

const BEAT: u32 = 480;
const BAR: u32 = 4 * BEAT;
const BARS: u32 = 16;

/// (absoluter Tick, Ereignis) → Track mit Delta-Zeiten und End-of-Track.
fn track(mut events: Vec<(u32, TrackEventKind<'static>)>) -> Vec<TrackEvent<'static>> {
    events.sort_by_key(|&(tick, _)| tick); // stabil: Reihenfolge am selben Tick bleibt
    let mut last = 0;
    let mut out: Vec<_> = events
        .into_iter()
        .map(|(tick, kind)| {
            let delta = tick - last;
            last = tick;
            TrackEvent {
                delta: u28::new(delta),
                kind,
            }
        })
        .collect();
    out.push(TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
    });
    out
}

fn name(n: &'static str) -> (u32, TrackEventKind<'static>) {
    (
        0,
        TrackEventKind::Meta(MetaMessage::TrackName(n.as_bytes())),
    )
}

fn midi(tick: u32, channel: u8, message: MidiMessage) -> (u32, TrackEventKind<'static>) {
    (
        tick,
        TrackEventKind::Midi {
            channel: u4::new(channel),
            message,
        },
    )
}

/// Note mit NoteOn und NoteOff.
fn note(
    events: &mut Vec<(u32, TrackEventKind<'static>)>,
    at: u32,
    len: u32,
    ch: u8,
    key: u8,
    vel: u8,
) {
    events.push(midi(
        at,
        ch,
        MidiMessage::NoteOn {
            key: u7::new(key),
            vel: u7::new(vel),
        },
    ));
    events.push(midi(
        at + len,
        ch,
        MidiMessage::NoteOff {
            key: u7::new(key),
            vel: u7::new(64),
        },
    ));
}

fn pedal(tick: u32, value: u8) -> (u32, TrackEventKind<'static>) {
    midi(
        tick,
        0,
        MidiMessage::Controller {
            controller: u7::new(64),
            value: u7::new(value),
        },
    )
}

/// Velocity rechts für Note `i` (0–63, vier pro Takt).
fn right_velocity(i: u32) -> u8 {
    let bar = i / 4;
    let ramp = |n: u32| 30 + (80 * n / 15) as u8; // 30 … 110
    match bar {
        0..=3 => ramp(i),
        4..=7 => ramp(15 - (i - 16)),
        8..=11 if i.is_multiple_of(4) => 115,
        8..=11 => 60,
        _ if i.is_multiple_of(2) => 34,
        _ => 36,
    }
}

/// Velocity links für die Halbe `j` (0–31, zwei pro Takt) unter der rechten Note `2j`.
fn left_velocity(j: u32) -> u8 {
    match j / 2 {
        0..=7 => right_velocity(2 * j) - 15,
        8..=11 => 55,
        _ => 30,
    }
}

fn piano() -> Vec<(u32, TrackEventKind<'static>)> {
    let mut events = vec![
        name("Piano"),
        midi(
            0,
            0,
            MidiMessage::ProgramChange {
                program: u7::new(0),
            },
        ),
    ];
    // Rechts: C-Dur ab C4 auf und ab (C4 … C5 … D4), Viertel.
    let scale = [60u8, 62, 64, 65, 67, 69, 71, 72, 71, 69, 67, 65, 64, 62];
    for i in 0..BARS * 4 {
        let key = scale[(i as usize) % scale.len()];
        note(&mut events, i * BEAT, BEAT - 60, 0, key, right_velocity(i));
    }
    // Links: Halbe, Grundtöne C2 G1 A1 F1 im Wechsel.
    let bass = [36u8, 31, 33, 29];
    for j in 0..BARS * 2 {
        let key = bass[(j as usize / 2) % bass.len()];
        note(
            &mut events,
            j * 2 * BEAT,
            2 * BEAT - 60,
            0,
            key,
            left_velocity(j),
        );
    }
    // Pedal.
    events.push(pedal(60, 127));
    for bar in 1..8 {
        events.push(pedal(bar * BAR, 0));
        events.push(pedal(bar * BAR + 60, 127));
    }
    events.push(pedal(8 * BAR, 0));
    events.push(pedal(12 * BAR + 60, 127));
    events.push(pedal(14 * BAR, 0));
    events.push(pedal(14 * BAR + 30, 127));
    events.push(pedal(15 * BAR + 2 * BEAT, 70));
    events.push(pedal(BARS * BAR, 0));
    events
}

fn strings() -> Vec<(u32, TrackEventKind<'static>)> {
    let mut events = vec![
        name("Strings"),
        midi(
            0,
            1,
            MidiMessage::ProgramChange {
                program: u7::new(48),
            },
        ),
    ];
    let keys = [67u8, 67, 69, 65];
    for bar in 0..BARS {
        note(
            &mut events,
            bar * BAR,
            BAR - 60,
            1,
            keys[bar as usize % keys.len()],
            80,
        );
    }
    events
}

fn main() -> std::io::Result<()> {
    let conductor = vec![
        name("Tempo"),
        (
            0,
            TrackEventKind::Meta(MetaMessage::Tempo(u24::new(500_000))),
        ),
        (
            0,
            TrackEventKind::Meta(MetaMessage::TimeSignature(4, 2, 24, 8)),
        ),
    ];
    let mut smf = Smf::new(Header::new(Format::Parallel, Timing::Metrical(480.into())));
    smf.tracks = vec![track(conductor), track(piano()), track(strings())];
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test-dynamics.mid");
    smf.save(path)?;
    println!("geschrieben: {path}");
    Ok(())
}
