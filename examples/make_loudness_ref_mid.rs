//! Erzeugt `assets/midi/loudness-ref.mid`: das Referenzstück für den Lautstärke-Ausgleich der
//! SoundFonts (`docs/design/loudness.md`, ADR 0028). Die App bettet es ein
//! (`adapters::font_level`); wer es ändert, muss `METHOD` hochzählen und `REFERENCE_LUFS` neu
//! messen.
//!
//! `cargo run --example make_loudness_ref_mid`
//!
//! 480 Ticks pro Viertel, 120 BPM, 4/4. Ein Durchgang sind 16 Takte (32 s) mit Klavier und
//! Band über C – Am – F – G7, das Ganze dreimal mit Velocity × 0,70 / 0,95 / 1,20 (96 s), weil
//! SoundFonts verschieden stark auf die Velocity reagieren.
//! - Kanal 0 Klavier (0): Akkorde auf 1 und 3 (Velocity 72), Melodie in Vierteln (88).
//! - Kanal 1 E-Bass (33): Achtel auf dem Grundton, jede vierte die Quinte (96).
//! - Kanal 2 Gitarre (27): Akkorde auf den Offbeats, eine Oktave tiefer (84).
//! - Kanal 3 Streicher (48): ganze Takte (70).
//! - Kanal 4 Pad (89): ab Takt 8, eine Oktave höher (64).
//! - Kanal 5 Alt-Sax (65): ab Takt 4 in geraden Takten, vier Viertel (92).
//! - Kanal 6 E-Piano (4): bis Takt 7, Akkord auf Schlag 2 (76).
//! - Kanal 9 Schlagzeug: Hi-Hat in Achteln (96/80), Bassdrum 1 und 3 (110), Snare 2 und 4
//!   (104), Becken alle vier Takte (100).

use midly::num::{u4, u7, u24, u28};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

const BEAT: u32 = 480;
const BAR: u32 = 4 * BEAT;
const BARS: u32 = 16;
/// Velocity-Faktoren der drei Durchgänge, in Prozent.
const SCALES_PCT: [u32; 3] = [70, 95, 120];

/// Grundton (Bass) und Akkordtöne.
const CHORDS: [(u8, &[u8]); 4] = [
    (48, &[60, 64, 67]),
    (45, &[57, 60, 64]),
    (41, &[57, 60, 65]),
    (43, &[55, 59, 62, 65]),
];

/// (Tick, Rang, Ereignis); Rang 0 vor 1 am selben Tick (Noten aus vor Noten an).
type Events = Vec<(u32, u8, TrackEventKind<'static>)>;

fn track(mut events: Events) -> Vec<TrackEvent<'static>> {
    events.sort_by_key(|&(tick, rank, _)| (tick, rank));
    let mut last = 0;
    let mut out: Vec<_> = events
        .into_iter()
        .map(|(tick, _, kind)| {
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

fn midi(channel: u8, message: MidiMessage) -> TrackEventKind<'static> {
    TrackEventKind::Midi {
        channel: u4::new(channel),
        message,
    }
}

/// Spur mit Name und Programm.
fn start(name: &'static str, channel: u8, program: u8) -> Events {
    vec![
        (
            0,
            0,
            TrackEventKind::Meta(MetaMessage::TrackName(name.as_bytes())),
        ),
        (
            0,
            0,
            midi(
                channel,
                MidiMessage::ProgramChange {
                    program: u7::new(program),
                },
            ),
        ),
    ]
}

/// Eine Note in allen drei Durchgängen, Velocity skaliert.
fn note(events: &mut Events, ch: u8, key: u8, at: u32, len: u32, vel: u8) {
    for (pass, pct) in SCALES_PCT.iter().enumerate() {
        let offset = pass as u32 * BARS * BAR;
        let vel = ((u32::from(vel) * pct + 50) / 100).clamp(1, 127) as u8;
        events.push((
            at + offset,
            1,
            midi(
                ch,
                MidiMessage::NoteOn {
                    key: u7::new(key),
                    vel: u7::new(vel),
                },
            ),
        ));
        events.push((
            at + offset + len,
            0,
            midi(
                ch,
                MidiMessage::NoteOff {
                    key: u7::new(key),
                    vel: u7::new(0),
                },
            ),
        ));
    }
}

fn piano() -> Events {
    let mut ev = start("Piano", 0, 0);
    let melody = [72u8, 74, 76, 79, 77, 76, 74, 72];
    for b in 0..BARS {
        let (_, chord) = CHORDS[b as usize % 4];
        for beat in [0, 2] {
            for &k in chord {
                note(&mut ev, 0, k, b * BAR + beat * BEAT, 2 * BEAT - 20, 72);
            }
        }
        for i in 0..4 {
            let key = melody[(b * 4 + i) as usize % melody.len()];
            note(&mut ev, 0, key, b * BAR + i * BEAT, BEAT - 20, 88);
        }
    }
    ev
}

fn band(name: &'static str, ch: u8, program: u8) -> Events {
    let mut ev = start(name, ch, program);
    for b in 0..BARS {
        let (root, chord) = CHORDS[b as usize % 4];
        let t0 = b * BAR;
        match ch {
            1 => {
                for i in 0..8 {
                    let key = root - 12 + if i % 4 == 3 { 7 } else { 0 };
                    note(&mut ev, ch, key, t0 + i * BEAT / 2, BEAT / 2 - 30, 96);
                }
            }
            2 => {
                for i in 0..4 {
                    for &k in chord {
                        note(
                            &mut ev,
                            ch,
                            k - 12,
                            t0 + i * BEAT + BEAT / 2,
                            BEAT / 2 - 40,
                            84,
                        );
                    }
                }
            }
            3 => {
                for &k in chord {
                    note(&mut ev, ch, k, t0, BAR - 10, 70);
                }
            }
            4 if b >= 8 => {
                for &k in chord {
                    note(&mut ev, ch, k + 12, t0, BAR - 10, 64);
                }
            }
            5 if b >= 4 && b % 2 == 0 => {
                for (i, k) in [79u8, 81, 83, 84].into_iter().enumerate() {
                    note(&mut ev, ch, k - 12, t0 + i as u32 * BEAT, BEAT - 30, 92);
                }
            }
            6 if b < 8 => {
                for &k in chord {
                    note(&mut ev, ch, k, t0 + BEAT, BEAT, 76);
                }
            }
            _ => {}
        }
    }
    ev
}

fn drums() -> Events {
    let mut ev = start("Drums", 9, 0);
    for b in 0..BARS {
        let t0 = b * BAR;
        for i in 0..8 {
            let vel = if i % 2 == 1 { 80 } else { 96 };
            note(&mut ev, 9, 42, t0 + i * BEAT / 2, 60, vel);
        }
        for i in [0, 2] {
            note(&mut ev, 9, 36, t0 + i * BEAT, 100, 110);
        }
        for i in [1, 3] {
            note(&mut ev, 9, 38, t0 + i * BEAT, 100, 104);
        }
        if b % 4 == 0 {
            note(&mut ev, 9, 49, t0, 400, 100);
        }
    }
    ev
}

fn main() -> std::io::Result<()> {
    let conductor = vec![
        (0, 0, TrackEventKind::Meta(MetaMessage::TrackName(b"Tempo"))),
        (
            0,
            0,
            TrackEventKind::Meta(MetaMessage::Tempo(u24::new(500_000))),
        ),
        (
            0,
            0,
            TrackEventKind::Meta(MetaMessage::TimeSignature(4, 2, 24, 8)),
        ),
    ];
    let mut smf = Smf::new(Header::new(Format::Parallel, Timing::Metrical(480.into())));
    smf.tracks = vec![
        track(conductor),
        track(piano()),
        track(band("Bass", 1, 33)),
        track(band("Guitar", 2, 27)),
        track(band("Strings", 3, 48)),
        track(band("Pad", 4, 89)),
        track(band("Sax", 5, 65)),
        track(band("E-Piano", 6, 4)),
        track(drums()),
    ];
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/loudness-ref.mid");
    smf.save(path)?;
    println!("geschrieben: {path}");
    Ok(())
}
