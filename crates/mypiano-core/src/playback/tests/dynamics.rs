//! Dynamik und Pedal bei der Wiedergabe (`docs/design/dynamics.md`).
//!
//! Velocity unverändert, Pedal-Regler gehen mit, und die Befunde P1–P4 aus dem Plan sind
//! behoben: Pedal lösen bei Pause, Haltepunkt, Loop-Umbruch und Stummschalten, danach
//! wiederherstellen; beim Sprung pro Regler nur der letzte Wert.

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

/// Sprung (auch Play nach Pause): `Reset` löst das Pedal (rustysynth `Channel::reset`, am
/// Gerät CC121), danach stellt der Sequencer die Regler der Zielstelle her, pro Regler nur den
/// letzten Wert (P4). Ein Pedal, das an der Stelle oben ist, braucht nach `Reset` gar nichts.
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
    assert_eq!(pedal_values(&down), [(0, 127)], "nur der letzte Wert");
    let pedal_at = down.iter().position(|e| *e == cc(0, 64, 127));
    let strike = down.iter().position(|e| *e == on(0, 60, 100));
    assert!(pedal_at < strike, "Pedal vor dem Anschlag: {down:?}");
    assert_eq!(pedal_values(&seek(&mut seq, 3.0)), [], "oben = Grundwert");
}

/// RPN/NRPN-Folgen gehen beim Sprung vollständig und in Reihenfolge (ihre Reihenfolge zählt),
/// alle anderen Regler nur mit dem letzten Wert.
#[test]
fn seek_keeps_parameter_sequences_whole() {
    let ctl = |controller, value| ControlKind::Controller { controller, value };
    let s = song(
        &[(60, 0.0, 4.0, 0, 0)],
        &[
            (0.1, 0, ctl(101, 0)),
            (0.1, 0, ctl(100, 0)),
            (0.1, 0, ctl(6, 12)),
            (0.2, 0, ctl(11, 40)),
            (0.3, 0, ctl(11, 90)),
            (0.4, 0, ctl(101, 127)),
            (0.4, 0, ctl(100, 127)),
        ],
    );
    let mut seq = Sequencer::new(&s);
    let events = seek(&mut seq, 1.0);
    assert_eq!(
        events[1..],
        [
            cc(0, 101, 0),
            cc(0, 100, 0),
            cc(0, 6, 12),
            cc(0, 101, 127),
            cc(0, 100, 127),
            cc(0, 11, 90),
            on(0, 60, 100),
        ]
    );
}

/// P1: Pause löst nach den NoteOffs das Pedal (sonst klängen die Töne weiter: rustysynth
/// `Voice::release_if_necessary` wartet auf `hold_pedal`, am Gerät gilt All Notes Off wie
/// NoteOff). Play stellt es vor dem neuen Anschlag wieder her.
#[test]
fn pause_lifts_the_pedal_and_play_restores_it() {
    let s = song(&[(60, 0.0, 3.0, 0, 0)], &[(0.2, 0, pedal(127))]);
    let mut t = Transport::new(Sequencer::new(&s));
    let mut synth = FakeSynth::default();
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 0.5);
    let from = synth.log.len();
    t.apply(Command::Pause(0.5), &mut synth);
    assert_eq!(events_since(&synth, from), [off(0, 60), cc(0, 64, 0)]);
    assert_eq!(
        synth.external.last().map(|e| e.1),
        Some(MidiEvent::AllNotesOff)
    );
    let from = synth.log.len();
    t.apply(Command::Play, &mut synth);
    assert_eq!(
        events_since(&synth, from),
        [MidiEvent::Reset, cc(0, 64, 127), on(0, 60, 100)]
    );
}

/// P1 im Warte-Modus: Am Haltepunkt löst er das Pedal, beim Weiterspielen tritt er es vor dem
/// neuen Anschlag wieder (sonst klängen die alten Töne unter den neuen weiter).
#[test]
fn hold_lifts_the_pedal_and_release_restores_it() {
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
    let log: Vec<_> = synth.log.iter().map(|e| e.1).collect();
    assert_eq!(pedal_values(&log), [(0, 127), (0, 0)], "beim Halten gelöst");
    let held_off = log.iter().position(|e| *e == off(0, 48));
    let lift = log.iter().position(|e| *e == cc(0, 64, 0));
    assert!(held_off < lift, "erst loslassen, dann lösen: {log:?}");

    let from = synth.log.len();
    press(&mut t, &mut synth, 60);
    render_seconds(&mut t, &mut synth, 0.05);
    let after = events_since(&synth, from);
    assert_eq!(after[..2], [cc(0, 64, 127), on(0, 48, 100)], "{after:?}");
}

/// P2: Beim Umbruch wird das Pedal gelöst (die an B losgelassenen Noten klingen nicht in den
/// Loop-Anfang hinein) und dann auf den Stand bei A gesetzt, auch wenn es sich im Loop nicht
/// ändert. Ändert es sich, siehe `loop_wraps_cleanly_at_b`.
#[test]
fn wrap_lifts_a_held_pedal_and_restores_it_at_a() {
    let s = song(
        &[(48, 1.0, 0.5, 0, 0), (60, 1.5, 0.5, 0, 0)],
        &[(0.5, 0, pedal(127))],
    );
    let mut seq = Sequencer::new(&s);
    let _ = set_loop(&mut seq, span(1.0, 2.0));
    let _ = advance(&mut seq, 1.9);
    let wrap = advance(&mut seq, 0.2);
    assert_eq!(
        wrap,
        [off(0, 60), cc(0, 64, 0), cc(0, 64, 127), on(0, 48, 100),]
    );
}

/// P3: Stummschalten löst das Pedal des ganz stummen Kanals (die gehaltenen Töne verstummen),
/// Pedal-Treten auf dem stummen Kanal geht nicht raus, Wiedereinschalten stellt den Stand her.
#[test]
fn muting_a_voice_lifts_its_pedal_and_unmuting_restores_it() {
    let s = song(
        &[(60, 0.0, 3.0, 0, 0)],
        &[
            (0.1, 0, pedal(127)),
            (1.0, 0, pedal(0)),
            (1.5, 0, pedal(127)),
        ],
    );
    let (mut seq, _) = midi_out::mixing_sequencer(&s);
    let _ = advance(&mut seq, 0.5);
    let mut mute = Vec::new();
    seq.set_voice_gain(0, 0.0, &mut |e| mute.push(e));
    assert_eq!(mute, [off(0, 60), cc(0, 64, 0), cc7(0, 100)]);
    assert_eq!(pedal_values(&advance(&mut seq, 1.5)), [], "stumm: nichts");
    let mut unmute = Vec::new();
    seq.set_voice_gain(0, 0.5, &mut |e| unmute.push(e));
    assert_eq!(unmute, [cc(0, 64, 127), cc7(0, 50)]);
}

// ───────────── Eigene Testdatei `test-dynamics.mid` (`examples/make_dynamics_mid.rs`) ─────────────

const TEST_DYNAMICS_MID: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/midi/test-dynamics.mid"
);

/// Takt (0-basiert) bei 120 BPM, 4/4.
const BAR_S: f64 = 2.0;

fn dynamics_song() -> Song {
    Song::load(TEST_DYNAMICS_MID).expect("test-dynamics.mid lesbar")
}

/// Velocities einer Stimme in Zeitfolge.
fn voice_velocities(song: &Song, voice: usize) -> Vec<(f64, u8)> {
    song.notes
        .iter()
        .filter(|n| n.voice == voice)
        .map(|n| (n.start_s, n.velocity))
        .collect()
}

/// Kanal jeder Stimme, wie ihn die Klangquelle bekommt (`device_song`).
fn device_channels(song: &Song) -> Vec<u8> {
    let (device, _) = midi_out::device_song(song);
    (0..song.voices.len())
        .map(|v| device.notes.iter().find(|n| n.voice == v).unwrap().channel)
        .collect()
}

/// Die Datei kommt so an, wie der Generator sie beschreibt: Klavier in zwei Hände getrennt,
/// Crescendo, Decrescendo, betonte Einsen, pp; Streicher flach; Pedal mit Nachtreten und
/// Halbpedal.
#[test]
fn test_dynamics_mid_has_dynamics_and_pedal() {
    let song = dynamics_song();
    let hands = song.hands.expect("Klavier in zwei Hände getrennt");
    assert_eq!(song.voices.len(), 3);
    let right = voice_velocities(&song, hands.right);
    let left = voice_velocities(&song, hands.left);
    assert_eq!((right.len(), left.len()), (64, 32));
    let in_bars = |v: &[(f64, u8)], from: u32, to: u32| -> Vec<u8> {
        v.iter()
            .filter(|(t, _)| *t >= f64::from(from) * BAR_S && *t < f64::from(to) * BAR_S)
            .map(|&(_, vel)| vel)
            .collect()
    };
    let cresc = in_bars(&right, 0, 4);
    assert!(cresc.windows(2).all(|w| w[0] < w[1]), "Crescendo {cresc:?}");
    assert_eq!((cresc[0], cresc[15]), (30, 110));
    let decresc = in_bars(&right, 4, 8);
    assert!(
        decresc.windows(2).all(|w| w[0] > w[1]),
        "Decrescendo {decresc:?}"
    );
    let accents = in_bars(&right, 8, 12);
    assert!(
        accents.chunks(4).all(|bar| bar == [115, 60, 60, 60]),
        "{accents:?}"
    );
    assert!(
        in_bars(&right, 12, 16)
            .iter()
            .all(|v| (34..=36).contains(v))
    );
    assert!(
        in_bars(&left, 0, 4).windows(2).all(|w| w[0] < w[1]),
        "links mit"
    );
    let strings = 3 - hands.right - hands.left;
    assert!(
        voice_velocities(&song, strings)
            .iter()
            .all(|&(_, v)| v == 80)
    );

    let pedals: Vec<(f64, u8)> = song
        .controls
        .iter()
        .filter_map(|c| match c.kind {
            ControlKind::Controller {
                controller: 64,
                value,
            } => Some((c.time_s, value)),
            _ => None,
        })
        .collect();
    assert_eq!(pedals.len(), 21);
    assert!(pedals.contains(&(2.0 * BAR_S, 0)) && pedals.contains(&(2.0 * BAR_S + 0.0625, 127)));
    assert!(
        pedals.contains(&(14.0 * BAR_S + 0.03125, 127)),
        "schnelles Nachtreten"
    );
    assert!(pedals.contains(&(15.0 * BAR_S + 1.0, 70)), "Halbpedal");
    assert_eq!(pedals.last(), Some(&(16.0 * BAR_S, 0)));
}

/// Ganzer Song über die Klangquelle der App: jede Velocity wie in der Datei, das Pedal des
/// Klavierkanals auf **beiden** Händen (eigene Kanäle), nicht auf den Streichern.
#[test]
fn test_dynamics_mid_plays_velocities_and_pedal_on_both_hands() {
    let song = dynamics_song();
    let hands = song.hands.unwrap();
    let channels = device_channels(&song);
    let (mut seq, _) = midi_out::mixing_sequencer(&song);
    let mut events = Vec::new();
    seq.advance(40.0, &mut |e| events.push(e));
    let mut played = velocities(&events);
    played.sort();
    let mut file: Vec<(u8, u8)> = song.notes.iter().map(|n| (n.midi, n.velocity)).collect();
    file.sort();
    assert_eq!(played, file);
    let pedal_on = |ch: u8| pedal_values(&events).iter().filter(|p| p.0 == ch).count();
    assert_eq!(pedal_on(channels[hands.right]), 21);
    assert_eq!(pedal_on(channels[hands.left]), 21);
    assert_eq!(pedal_on(channels[3 - hands.right - hands.left]), 0);
}

/// Pause in einem Takt mit Pedal löst es auf beiden Händen; ein Sprung in den langen
/// Pedal-Abschnitt (Takt 13) tritt es auf beiden genau einmal.
#[test]
fn test_dynamics_mid_pause_and_seek_handle_the_pedal_on_both_hands() {
    let song = dynamics_song();
    let hands = song.hands.unwrap();
    let channels = device_channels(&song);
    let (r, l) = (channels[hands.right], channels[hands.left]);
    let (seq, _) = midi_out::mixing_sequencer(&song);
    let mut t = Transport::new(seq);
    let mut synth = FakeSynth::default();
    t.apply(Command::Play, &mut synth);
    render_seconds(&mut t, &mut synth, 1.0);
    let from = synth.log.len();
    t.apply(Command::Pause(1.0), &mut synth);
    let mut lifted = pedal_values(&events_since(&synth, from));
    lifted.sort();
    let mut want = vec![(r, 0), (l, 0)];
    want.sort();
    assert_eq!(lifted, want);

    let from = synth.log.len();
    t.apply(Command::Seek(13.0 * BAR_S), &mut synth);
    t.apply(Command::Play, &mut synth);
    let mut pressed = pedal_values(&events_since(&synth, from));
    pressed.sort();
    let mut want = vec![(r, 127), (l, 127), (r, 127), (l, 127)];
    want.sort();
    // Sprung im Stand (Zustand gesetzt) und Play (Reset + Stand) je einmal pro Hand.
    assert_eq!(pressed, want);
}
