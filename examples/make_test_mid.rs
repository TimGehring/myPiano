//! Erzeugt die Testdateien für `song::tests`:
//! `assets/midi/test.mid` (Format 1) und `assets/midi/test-format0.mid` (Format 0).
//!
//! `cargo run --example make_test_mid`
//!
//! Inhalt von `test.mid` (480 Ticks pro Viertel):
//! - Spur 0 „Tempo“: 120 BPM, ab Tick 3840 (Takt 3, 4,0 s) 60 BPM. Keine Noten.
//! - Spur 1 „Melody“: 15 Viertel ab Tick 480 (C-Dur aufwärts bis H5, dann C6 außerhalb der
//!   Klaviatur), danach zwei überlappende C4. NoteOffs als NoteOn mit Velocity 0.
//! - Spur 2 „Accompaniment“: 6 Basstöne unterhalb von C4, echte NoteOffs.
//! - Spur 3 ohne Namen: ein G4.
//! - Spur 4 „Chords“ (Kanal 4): ab Tick 9600 (16,0 s, 60 BPM) je eine Halbe C – Am – F – G7
//!   in enger Lage um C3, endet bei 24,0 s. Für die Akkorderkennung (`theory::chords`).
//!
//! Inhalt von `test-format0.mid`: eine Spur „Testsong“ mit vier Kanälen (120 BPM):
//! - Kanal 1, Programm 0 (Flügel): 4 Viertel C4 E4 G4 C5
//! - Kanal 2, Programm 33 (E-Bass): 2 Halbe C2 G2
//! - Kanal 4, Programm 0 (noch ein Flügel): 1 Ganze E5
//! - Kanal 10 (Schlagzeug): 4 Bassdrums

use midly::num::{u4, u7, u24, u28};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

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

fn midi(channel: u8, message: MidiMessage) -> TrackEventKind<'static> {
    TrackEventKind::Midi {
        channel: u4::new(channel),
        message,
    }
}

fn note_on(tick: u32, channel: u8, key: u8, vel: u8) -> (u32, TrackEventKind<'static>) {
    (
        tick,
        midi(
            channel,
            MidiMessage::NoteOn {
                key: u7::new(key),
                vel: u7::new(vel),
            },
        ),
    )
}

fn note_off(tick: u32, channel: u8, key: u8) -> (u32, TrackEventKind<'static>) {
    (
        tick,
        midi(
            channel,
            MidiMessage::NoteOff {
                key: u7::new(key),
                vel: u7::new(64),
            },
        ),
    )
}

fn program(channel: u8, program: u8) -> (u32, TrackEventKind<'static>) {
    (
        0,
        midi(
            channel,
            MidiMessage::ProgramChange {
                program: u7::new(program),
            },
        ),
    )
}

/// Format 0: alles in einer Spur, nach Kanal getrennt.
fn format0() -> Smf<'static> {
    let mut events = vec![
        name("Testsong"),
        program(0, 0),
        program(1, 33),
        program(3, 0),
    ];
    for (i, key) in [60u8, 64, 67, 72].into_iter().enumerate() {
        let start = 480 * i as u32;
        events.push(note_on(start, 0, key, 90));
        events.push(note_off(start + 480, 0, key));
        events.push(note_on(start, 9, 36, 100));
        events.push(note_off(start + 120, 9, 36));
    }
    for (start, key) in [(0, 36u8), (960, 43)] {
        events.push(note_on(start, 1, key, 80));
        events.push(note_off(start + 960, 1, key));
    }
    events.push(note_on(0, 3, 76, 70));
    events.push(note_off(1920, 3, 76));
    let mut smf = Smf::new(Header::new(
        Format::SingleTrack,
        Timing::Metrical(480.into()),
    ));
    smf.tracks = vec![track(events)];
    smf
}

fn main() -> std::io::Result<()> {
    let tempo = |tick, us| (tick, TrackEventKind::Meta(MetaMessage::Tempo(u24::new(us))));
    let conductor = vec![name("Tempo"), tempo(0, 500_000), tempo(3840, 1_000_000)];

    let mut melody = vec![name("Melody")];
    let pitches = [60u8, 62, 64, 65, 67, 69, 71, 72, 74, 76, 77, 79, 81, 83, 84];
    for (i, &key) in pitches.iter().enumerate() {
        let start = 480 * (i as u32 + 1);
        melody.push(note_on(start, 0, key, 90));
        melody.push(note_on(start + 420, 0, key, 0));
    }
    // Überlappend: an 7680, an 7920, aus 8160, aus 8400.
    melody.extend([
        note_on(7680, 0, 60, 90),
        note_on(7920, 0, 60, 90),
        note_on(8160, 0, 60, 0),
        note_on(8400, 0, 60, 0),
    ]);

    let mut bass = vec![name("Accompaniment")];
    for (start, len, key) in [
        (0, 960, 48),
        (960, 960, 43),
        (1920, 960, 45),
        (2880, 960, 41),
        (3840, 1920, 48),
        (5760, 1920, 53),
    ] {
        bass.push(note_on(start, 1, key, 70));
        bass.push(note_off(start + len, 1, key));
    }

    let unnamed = vec![note_on(5760, 2, 67, 60), note_off(6720, 2, 67)];

    let mut chords = vec![name("Chords")];
    let progression: [&[u8]; 4] = [
        &[48, 52, 55],     // C:  C3 E3 G3
        &[45, 48, 52],     // Am: A2 C3 E3
        &[41, 45, 48],     // F:  F2 A2 C3
        &[43, 47, 50, 53], // G7: G2 H2 D3 F3
    ];
    for (i, keys) in progression.into_iter().enumerate() {
        let start = 9600 + 960 * i as u32;
        for &key in keys {
            chords.push(note_on(start, 3, key, 75));
            chords.push(note_off(start + 960, 3, key));
        }
    }

    let mut smf = Smf::new(Header::new(Format::Parallel, Timing::Metrical(480.into())));
    smf.tracks = vec![
        track(conductor),
        track(melody),
        track(bass),
        track(unnamed),
        track(chords),
    ];
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test.mid");
    smf.save(path)?;
    println!("geschrieben: {path}");

    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test-format0.mid");
    format0().save(path)?;
    println!("geschrieben: {path}");
    Ok(())
}
