//! Dynamik und Pedal bei der Wiedergabe: Bestandsaufnahme für `docs/design/dynamics.md`.
//!
//! Was schon stimmt, ist hier festgehalten (Velocity unverändert, Pedal-Regler gehen mit,
//! Sprung stellt das Pedal her). Die Lücken stehen als **heutiges Verhalten** drin, jeweils mit
//! „Befund P…“ aus dem Plan: Wer sie behebt, dreht die Erwartung im Test um.

use rtrb::RingBuffer;

use crate::midi_out::{self, OutSink, RING_CAPACITY};

use super::*;

fn pedal(value: u8) -> ControlKind {
    ControlKind::Controller {
        controller: 64,
        value,
    }
}

/// Velocity pro Note setzen (`song()` nimmt sonst immer 100).
fn with_velocities(mut s: Song, velocities: &[u8]) -> Song {
    for (n, &v) in s.notes.iter_mut().zip(velocities) {
        n.velocity = v;
    }
    s
}

fn velocities(events: &[MidiEvent]) -> Vec<(u8, u8)> {
    events
        .iter()
        .filter_map(|e| match *e {
            MidiEvent::NoteOn { key, velocity, .. } => Some((key, velocity)),
            _ => None,
        })
        .collect()
}

fn pedal_values(events: &[MidiEvent]) -> Vec<(u8, u8)> {
    events
        .iter()
        .filter_map(|e| match *e {
            MidiEvent::Control {
                channel,
                kind:
                    ControlKind::Controller {
                        controller: 64,
                        value,
                    },
            } => Some((channel, value)),
            _ => None,
        })
        .collect()
}

/// Zwei Stimmen, Velocities von 1 bis 127. Für jede Klangquelle baut die App
/// `midi_out::mixing_sequencer` (CC7-Modus): Auch mit Gain 50 % und nach Sprung, Loop-Umbruch
/// und neuem Anschlag nach Pause kommt jede Velocity so an, wie sie in der Datei steht. Am
/// MIDI-Ausgang landet sie byte-genau im NoteOn.
#[test]
fn velocity_reaches_every_sound_source_unchanged() {
    let file = [1, 33, 64, 100, 127, 90];
    let s = with_velocities(
        song(
            &[
                (60, 0.0, 0.4, 0, 0),
                (62, 0.5, 0.4, 0, 0),
                (64, 1.0, 1.5, 0, 0), // klingt über Sprung und Loop-Anfang
                (48, 0.0, 0.4, 1, 0),
                (50, 0.5, 0.4, 1, 0),
                (52, 1.0, 1.5, 1, 0),
            ],
            &[],
        ),
        &file,
    );
    let (mut seq, used) = midi_out::mixing_sequencer(&s);
    let mut gain = Vec::new();
    seq.set_voice_gain(1, 0.5, &mut |e| gain.push(e));
    assert_eq!(gain, [cc7(1, 50)], "Gain über CC7, nicht über die Velocity");

    let mut played = Vec::new();
    seq.advance(1.2, &mut |e| played.push(e));
    let expected = [(60, 1), (62, 33), (64, 64), (48, 100), (50, 127), (52, 90)];
    let mut got = velocities(&played);
    got.sort();
    let mut want = expected.to_vec();
    want.sort();
    assert_eq!(got, want);

    // Sprung mitten in die langen Noten: neu angeschlagen mit der Velocity der Datei.
    assert_eq!(velocities(&seek(&mut seq, 1.5)), [(64, 64), (52, 90)]);
    // Loop-Umbruch: gehaltene Noten bei A wieder mit der Velocity der Datei.
    let _ = set_loop(&mut seq, span(1.2, 2.0));
    let mut wrap = Vec::new();
    seq.advance(0.6, &mut |e| wrap.push(e));
    assert_eq!(velocities(&wrap), [(64, 64), (52, 90)]);

    // Am MIDI-Ausgang byte-genau.
    let (p, mut c) = RingBuffer::new(RING_CAPACITY);
    let mut sink = OutSink::song(p, used);
    for e in played {
        sink.midi(e);
    }
    let mut ons = Vec::new();
    while let Ok(t) = c.pop() {
        if let [0x90..=0x9f, key, vel] = *t.bytes() {
            ons.push((key, vel));
        }
    }
    ons.sort();
    assert_eq!(ons, want);
}

/// Haltepedal (CC64), Sostenuto (CC66) und Leise-Pedal (CC67) aus der Datei gehen beim
/// Abspielen in Song-Reihenfolge an die Klangquelle, am MIDI-Ausgang als Control Change. (Der
/// interne Synth rustysynth wertet nur CC64 aus, 66 und 67 ignoriert er: Befund P5.)
#[test]
fn pedal_controllers_are_played() {
    let ctl = |controller, value| ControlKind::Controller { controller, value };
    let s = song(
        &[(60, 0.0, 3.0, 0, 0)],
        &[
            (0.5, 0, pedal(127)),
            (1.0, 0, ctl(66, 127)),
            (1.5, 0, ctl(67, 100)),
            (2.0, 0, pedal(0)),
            (2.5, 0, ctl(66, 0)),
        ],
    );
    let mut seq = Sequencer::new(&s);
    let events = advance(&mut seq, 3.0);
    assert_eq!(
        events[1..6],
        [
            cc(0, 64, 127),
            cc(0, 66, 127),
            cc(0, 67, 100),
            cc(0, 64, 0),
            cc(0, 66, 0)
        ]
    );

    let (p, mut c) = RingBuffer::new(RING_CAPACITY);
    let mut sink = OutSink::song(p, 1);
    for e in events {
        sink.midi(e);
    }
    let mut bytes = Vec::new();
    while let Ok(t) = c.pop() {
        bytes.push(t.bytes().to_vec());
    }
    assert!(bytes.contains(&vec![0xb0, 64, 127]), "{bytes:?}");
    assert!(bytes.contains(&vec![0xb0, 67, 100]), "{bytes:?}");
}

/// Sprung (auch Loop setzen bei Pause → Play): `Reset` löst das Pedal (rustysynth
/// `Channel::reset`, am Gerät CC121), danach spielt der Sequencer **alle** Regler bis zur Stelle
/// nach. Das Pedal steht an der Zielstelle also richtig. Er schickt dabei aber jedes Treten seit
/// dem Anfang, nicht nur den letzten Wert (Befund P4).
#[test]
fn seek_restores_the_pedal_at_the_target() {
    let s = song(
        &[(60, 0.0, 4.0, 0, 0)],
        &[
            (0.5, 0, pedal(127)),
            (1.0, 0, pedal(0)),
            (1.5, 0, pedal(127)),
            (2.5, 0, pedal(0)),
        ],
    );
    let mut seq = Sequencer::new(&s);
    let down = seek(&mut seq, 2.0);
    assert_eq!(down[0], MidiEvent::Reset);
    assert_eq!(pedal_values(&down), [(0, 127), (0, 0), (0, 127)]);
    let up = seek(&mut seq, 3.0);
    assert_eq!(pedal_values(&up).last(), Some(&(0, 0)));
    assert_eq!(pedal_values(&up).len(), 4, "jedes Treten seit 0 s");
}

/// Befund P1: Pause (und Haltepunkt im Warte-Modus) lassen die Noten los und schicken All
/// Notes Off, das Pedal bleibt aber unten. Mit getretenem Pedal klingen die Noten dann in der
/// Pause weiter (rustysynth: `Voice::release_if_necessary` wartet auf `hold_pedal`; am Gerät
/// gilt All Notes Off laut MIDI-Norm wie NoteOff, das Pedal hält also auch dort).
#[test]
fn pause_and_hold_leave_the_pedal_down_today() {
    let s = song(&[(60, 0.0, 3.0, 0, 0)], &[(0.2, 0, pedal(127))]);
    let mut t = Transport::new(Sequencer::new(&s));
    let mut synth = FakeSynth::default();
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.5);
    let from = synth.log.len();
    t.apply(Command::Pause(0.5), &mut synth);
    let after = events_since(&synth, from);
    assert_eq!(after, [off(0, 60)]);
    assert!(pedal_values(&after).is_empty(), "heute: kein CC64 = 0");
    assert_eq!(
        synth.external.last().map(|e| e.1),
        Some(MidiEvent::AllNotesOff)
    );

    // Haltepunkt im Warte-Modus: genauso.
    let s = song(
        &[(48, 0.0, 2.0, 0, 0), (60, 0.5, 0.5, 0, 0)],
        &[(0.1, 0, pedal(127))],
    );
    let mut t = Transport::new(Sequencer::new(&s));
    let mut synth = FakeSynth::default();
    t.set_wait_plan(plan(&[(0.5, 60)]));
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.8);
    assert!(t.is_holding());
    let pedal_log: Vec<_> = synth.log.iter().map(|e| e.1).collect();
    assert_eq!(
        pedal_values(&pedal_log),
        [(0, 127)],
        "beim Halten nicht gelöst"
    );
}

/// Befund P2: Ist das Pedal über den ganzen Loop unten (getreten vor A, in [A, B) nicht
/// geändert), bleibt es beim Umbruch unten. Die an B losgelassenen Noten klingen in den
/// Anfang des Loops hinein. Ändert es sich im Loop, stellt der Umbruch den Stand bei A her
/// (siehe `loop_wraps_cleanly_at_b`).
#[test]
fn wrap_keeps_a_held_pedal_down_today() {
    let s = song(
        &[(48, 1.0, 0.5, 0, 0), (60, 1.5, 0.5, 0, 0)],
        &[(0.5, 0, pedal(127))],
    );
    let mut seq = Sequencer::new(&s);
    let _ = set_loop(&mut seq, span(1.0, 2.0));
    let _ = advance(&mut seq, 1.9);
    let wrap = advance(&mut seq, 0.2);
    assert_eq!(wrap[0], off(0, 60), "an B losgelassen …");
    assert!(
        pedal_values(&wrap).is_empty(),
        "… aber das Pedal hält: {wrap:?}"
    );
}

/// Befund P3: Stummschalten (Gain 0) lässt die Noten der Stimme los. Hält das Pedal ihres
/// Kanals sie, klingen sie weiter: CC7 bleibt ohne hörbare Stimme beim Wert des Songs (damit
/// der Klick auf Kanal 10 nicht verstummt), CC64 wird nicht gelöst.
#[test]
fn muting_a_voice_under_the_pedal_lets_it_ring_today() {
    let s = song(&[(60, 0.0, 3.0, 0, 0)], &[(0.1, 0, pedal(127))]);
    let (mut seq, _) = midi_out::mixing_sequencer(&s);
    let _ = advance(&mut seq, 0.5);
    let mut mute = Vec::new();
    seq.set_voice_gain(0, 0.0, &mut |e| mute.push(e));
    assert_eq!(mute, [off(0, 60), cc7(0, 100)]);
}
