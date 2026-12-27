use super::*;
use crate::library::{VoiceId, restore_mix};
use midly::num::{u4, u7, u28};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

use Hand::{Left as L, Right as R};

/// (Taste, Beginn, Dauer)
fn notes(spec: &[(u8, f64, f64)]) -> Vec<HandNote> {
    spec.iter()
        .map(|&(midi, start, dur)| HandNote {
            midi,
            start,
            end: start + dur,
        })
        .collect()
}

/// Hände in der Reihenfolge von `spec`.
fn split(spec: &[(u8, f64, f64)]) -> Vec<Hand> {
    split_auto(&notes(spec))
}

/// Begleitung links: tiefe Grundtöne, je 1 s lang.
fn bass(from: f64, beats: usize) -> Vec<(u8, f64, f64)> {
    (0..beats)
        .map(|i| (36 + (i % 2) as u8 * 7, from + i as f64, 0.9))
        .collect()
}

#[test]
fn bass_and_melody_go_to_their_hands() {
    let mut spec = bass(0.0, 4);
    spec.extend([
        (72, 0.0, 0.5),
        (76, 1.0, 0.5),
        (79, 2.0, 0.5),
        (74, 3.0, 0.5),
    ]);
    let hands = split(&spec);
    assert_eq!(&hands[..4], [L, L, L, L]);
    assert_eq!(&hands[4..], [R, R, R, R]);
}

/// Ein Lauf der rechten Hand über die Mitte (C5 hinunter bis F3) bleibt in der rechten Hand,
/// solange die linke tief begleitet; ein fester Trennpunkt bei C4 risse ihn auseinander.
#[test]
fn a_run_across_the_middle_stays_in_one_hand() {
    let scale = [72, 71, 69, 67, 65, 64, 62, 60, 59, 57, 55, 53];
    let mut spec = vec![(36, 0.0, 4.0), (72, 0.0, 0.2)];
    spec.extend(
        scale
            .iter()
            .enumerate()
            .map(|(i, &m)| (m, 0.25 + 0.125 * i as f64, 0.12)),
    );
    let hands = split(&spec);
    assert_eq!(hands[0], L);
    assert!(hands[1..].iter().all(|&h| h == R), "{hands:?}");

    // Ebenso aufwärts in der linken Hand, während die rechte hoch eine Melodie hält.
    let mut spec = vec![(84, 0.0, 4.0), (79, 0.0, 4.0), (48, 0.0, 0.2)];
    spec.extend((0..12).map(|i| (50 + 2 * i as u8, 0.25 + 0.125 * f64::from(i), 0.12)));
    let hands = split(&spec);
    assert_eq!(&hands[..2], [R, R]);
    assert!(hands[2..].iter().all(|&h| h == L), "{hands:?}");
}

/// Ein Akkord, der in eine Hand passt, bleibt zusammen; ein weiter (zwei Oktaven) wird geteilt,
/// und zwar zwischen den Gruppen.
#[test]
fn chords_stay_together_unless_too_wide() {
    let mut spec = bass(0.0, 2);
    spec.extend([
        (60, 2.0, 1.0),
        (64, 2.0, 1.0),
        (67, 2.0, 1.0),
        (72, 2.0, 1.0),
    ]);
    let hands = split(&spec);
    assert_eq!(
        &hands[2..],
        [R, R, R, R],
        "Oktave mit Terz und Quinte: eine Hand"
    );

    let wide = [36, 43, 48, 64, 67, 72];
    let hands = split(&wide.map(|m| (m, 0.0, 1.0)));
    assert_eq!(hands, [L, L, L, R, R, R]);

    // Weiter Griff ohne Vorgeschichte, über zwei Oktaven: nie mehr als REACH in einer Hand.
    let hands = split(&[48, 55, 64, 72].map(|m| (m, 0.0, 1.0)));
    assert_eq!(hands, [L, L, R, R]);
}

/// Sprünge: Die Melodie springt eine Oktave hoch und zurück, der Bass springt eine Oktave
/// tiefer; jede Hand behält ihre Töne.
#[test]
fn jumps_keep_their_hand() {
    let spec = [
        (40, 0.0, 0.9),
        (76, 0.0, 0.4),
        (88, 0.5, 0.4), // Sprung der Melodie
        (28, 1.0, 0.9), // Sprung im Bass
        (76, 1.0, 0.4),
        (79, 1.5, 0.4),
        (40, 2.0, 0.9),
        (64, 2.0, 0.4), // Melodie springt tief, Bass liegt weit darunter
    ];
    assert_eq!(split(&spec), [L, R, R, L, R, R, L, R]);
}

/// Stride: Die linke Hand springt vom Bass zum Akkord in der Mitte, während die rechte die
/// Melodie hält; der Akkord gehört der linken Hand.
#[test]
fn a_held_melody_leaves_the_middle_chord_to_the_left_hand() {
    let spec = [
        (76, 0.0, 2.0),
        (36, 0.0, 0.4),
        (55, 0.5, 0.4),
        (59, 0.5, 0.4),
        (62, 0.5, 0.4),
    ];
    assert_eq!(split(&spec), [R, L, L, L, L]);
}

/// Pedal-Bass: Die linke Hand schlägt eine Oktave an, die lange klingt (lange Notendauer =
/// Pedal), und springt dann weiter, als die Spannweite mit der Oktave erlaubte. Sie lässt los,
/// der Ton bleibt links (ohne das wanderte er in die rechte Hand).
#[test]
fn a_long_bass_octave_does_not_push_the_left_hand_to_the_right() {
    let spec = [
        (70, 0.0, 0.4),
        (27, 0.0, 1.6), // Es1 und Es2, 1,6 s
        (39, 0.0, 1.6),
        (68, 0.4, 0.4),
        (46, 0.4, 0.4), // B2: mit Es1 wären es 19 Halbtöne
        (63, 0.4, 0.4),
    ];
    assert_eq!(split(&spec), [R, L, L, R, L, R]);
}

/// Eine lange Note der Datei bindet die Hand nur bis [`HELD_MAX_S`] nach dem Anschlag.
#[test]
fn held_notes_bind_only_shortly_after_the_attack() {
    assert!(binds(0.0, 3.0, 0.5));
    assert!(!binds(0.0, 3.0, HELD_MAX_S + 0.1));
    assert!(!binds(0.0, 0.51, 0.5), "endet gleich: Legato");
}

#[test]
fn empty_and_single_notes() {
    assert!(split_auto(&[]).is_empty());
    assert_eq!(split(&[(72, 0.0, 1.0)]), [R]);
    assert_eq!(
        split(&[(40, 0.0, 1.0)]),
        [L],
        "eine tiefe Note allein: links"
    );
}

#[test]
fn hand_names() {
    for name in [
        "Right Hand",
        "Piano RH",
        "R.H.",
        "Klavier rechts",
        "rechte Hand",
        "Treble",
    ] {
        assert_eq!(hand_of_name(name), Some(R), "{name}");
    }
    for name in [
        "Left Hand",
        "LH",
        "l.h.",
        "Links",
        "Piano (lower)",
        "main gauche",
    ] {
        assert_eq!(hand_of_name(name), Some(L), "{name}");
    }
    for name in ["Piano", "Rhodes", "Bass", "Left/Right", "Klavier 2"] {
        assert_eq!(hand_of_name(name), None, "{name}");
    }
}

// ─────────── Dateien ───────────

/// Format 1: Spur 0 Tempo, dann je eine Spur pro (Name, Kanal, Programm, Tasten), jede Taste
/// eine Viertel (480 Ticks) nacheinander.
fn midi_file(tracks: &[(&str, u8, Option<u8>, &[u8])]) -> Vec<u8> {
    let mut smf = Smf::new(Header::new(Format::Parallel, Timing::Metrical(480.into())));
    let end = TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
    };
    smf.tracks.push(vec![end]);
    for &(name, channel, program, keys) in tracks {
        let ch = u4::new(channel);
        let mut t = vec![TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::TrackName(name.as_bytes())),
        }];
        if let Some(p) = program {
            t.push(TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Midi {
                    channel: ch,
                    message: MidiMessage::ProgramChange {
                        program: u7::new(p),
                    },
                },
            });
        }
        for &k in keys {
            let midi = |delta, vel| TrackEvent {
                delta: u28::new(delta),
                kind: TrackEventKind::Midi {
                    channel: ch,
                    message: MidiMessage::NoteOn {
                        key: u7::new(k),
                        vel: u7::new(vel),
                    },
                },
            };
            t.push(midi(0, 90));
            t.push(midi(480, 0));
        }
        t.push(end);
        smf.tracks.push(t);
    }
    let mut out = Vec::new();
    smf.write_std(&mut out).expect("schreibbar");
    out
}

#[test]
fn a_file_with_two_hand_tracks_is_taken_as_is() {
    let bytes = midi_file(&[
        ("Strings", 2, Some(48), &[60, 62]),
        ("Piano Right Hand", 0, Some(0), &[72, 74, 76, 48]),
        ("Piano Left Hand", 1, Some(0), &[36, 43, 72]),
    ]);
    let song = Song::from_bytes(&bytes).unwrap();
    assert_eq!(song.voices.len(), 3, "keine zusätzliche Stimme");
    let h = song.hands.expect("Hände erkannt");
    assert_eq!((h.source, h.right, h.left), (HandSource::Tracks, 1, 2));
    assert_eq!(song.voices[1].hand, Some(R));
    assert_eq!(song.voices[2].hand, Some(L));
    assert_eq!(song.voices[0].hand, None);
    // Übernommen wie notiert, auch die tiefe Note rechts und die hohe links.
    assert_eq!(song.voices[1].note_count, 4);
    assert_eq!(song.voices[2].note_count, 3);
    // Nicht verstellbar.
    let mut fixed = song.clone();
    assert!(!fixed.set_hand_split(Some(60)));
    assert_eq!(fixed, song);
    assert_eq!(suggest_split(&song), None);
    assert_eq!(color_slots(&song.voices), [0, 1, 1]);
}

#[test]
fn piano_1_and_2_take_the_higher_as_right() {
    let bytes = midi_file(&[
        ("Piano 1", 0, Some(0), &[40, 43]),
        ("Piano 2", 1, Some(0), &[72, 76]),
    ]);
    let song = Song::from_bytes(&bytes).unwrap();
    let h = song.hands.unwrap();
    assert_eq!((h.right, h.left), (1, 0));
    assert_eq!(song.voices[1].hand, Some(R));
}

#[test]
fn one_piano_voice_is_split_into_two_hand_voices() {
    // Bass + Melodie auf einem Klavierkanal, davor und dahinter andere Stimmen.
    let bytes = midi_file(&[
        ("Flöte", 2, Some(73), &[84]),
        ("Klavier", 0, Some(0), &[36, 72, 43, 76, 36, 79]),
        ("Bass", 1, Some(33), &[28, 31]),
    ]);
    let song = Song::from_bytes(&bytes).unwrap();
    let names: Vec<&str> = song.voices.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(
        names,
        ["Flöte", "Klavier · rechts", "Klavier · links", "Bass"]
    );
    let h = song.hands.unwrap();
    assert_eq!((h.source, h.right, h.left), (HandSource::Auto, 1, 2));
    // Gleiche Spur und gleicher Kanal, nur die Hand unterscheidet.
    assert_eq!(
        (song.voices[1].track, song.voices[1].channel),
        (song.voices[2].track, song.voices[2].channel)
    );
    let keys = |v: usize| -> Vec<u8> {
        song.notes
            .iter()
            .filter(|n| n.voice == v)
            .map(|n| n.midi)
            .collect()
    };
    assert_eq!(keys(1), [72, 76, 79]);
    assert_eq!(keys(2), [36, 43, 36]);
    assert_eq!(keys(3), [28, 31], "die spätere Stimme ist um eins gerückt");
    assert_eq!(
        (song.voices[1].note_count, song.voices[2].note_count),
        (3, 3)
    );
    assert!(song.voices[1].mean_pitch > song.voices[2].mean_pitch);
    assert_eq!(color_slots(&song.voices), [0, 1, 1, 2]);
    // Beide Hände sind Klavier: der Vorschlag zeigt beide.
    assert!(song.voices[1].is_piano() && song.voices[2].is_piano());
}

#[test]
fn two_pianos_without_hand_names_are_not_split() {
    let bytes = midi_file(&[
        ("Klavier", 0, Some(0), &[60]),
        ("Flügel", 1, Some(1), &[40]),
    ]);
    let song = Song::from_bytes(&bytes).unwrap();
    assert_eq!(song.hands, None);
    assert_eq!(song.voices.len(), 2);
}

/// Korrektur: fester Trennpunkt, zurück zur Automatik, Startwert für −/+.
#[test]
fn split_point_corrects_the_automatic_split() {
    let bytes = midi_file(&[("Klavier", 0, Some(0), &[36, 72, 43, 76, 58, 79, 62])]);
    let mut song = Song::from_bytes(&bytes).unwrap();
    let auto = song.clone();
    let keys = |s: &Song, v: usize| -> Vec<u8> {
        s.notes
            .iter()
            .filter(|n| n.voice == v)
            .map(|n| n.midi)
            .collect()
    };
    assert_eq!(
        keys(&song, 1),
        [36, 43, 58, 62],
        "62 liegt näher an der linken Hand (58)"
    );
    assert_eq!(
        suggest_split(&song),
        Some(63),
        "passt zur Automatik, nächster an C4"
    );

    assert!(song.set_hand_split(Some(60)));
    assert_eq!(song.hands.unwrap().source, HandSource::Split(60));
    assert_eq!(keys(&song, 0), [72, 76, 79, 62]);
    assert_eq!(keys(&song, 1), [36, 43, 58]);
    assert_eq!(song.voices.len(), 2, "Stimmen bleiben");
    assert_eq!(song.voices[1].note_count, 3);
    assert_eq!(suggest_split(&song), Some(60), "manuell: der eigene Punkt");
    assert!(!song.set_hand_split(Some(60)), "unverändert");

    assert!(song.set_hand_split(None));
    assert_eq!(song, auto, "zurück zur Automatik = wie beim Import");
}

// ─────────── Übemodus ───────────

fn two_hands() -> Vec<Voice> {
    let mut v: Vec<Voice> = (0..3).map(|i| Voice::for_test(i, 0, 1)).collect();
    v[0].hand = Some(R);
    v[1].hand = Some(L);
    v
}

#[test]
fn hand_mode_waits_for_the_practiced_hand_and_fades_the_other() {
    let v = two_hands();
    assert!(HandMode::Both.waits_for(&v[0]) && HandMode::Both.waits_for(&v[2]));
    assert!(HandMode::Right.waits_for(&v[0]));
    assert!(!HandMode::Right.waits_for(&v[1]) && !HandMode::Right.waits_for(&v[2]));
    assert!(HandMode::Right.accompanies(&v[1]) && !HandMode::Right.accompanies(&v[2]));
    assert!(HandMode::Left.accompanies(&v[0]));
    assert!(!HandMode::Both.accompanies(&v[0]));

    let off = [VoiceMix::OFF, VoiceMix::OFF, VoiceMix::HEARD];
    let right = HandMode::Right.apply(&off, &v);
    assert_eq!(
        right,
        [
            VoiceMix {
                visible: true,
                audible: false,
                volume_pct: 100,
            },
            VoiceMix::ACCOMPANYING,
            VoiceMix::HEARD
        ],
        "geübte Hand sichtbar (Hören bleibt), die andere spielt die App im Hintergrund"
    );
    assert_eq!(right[1].gain(), 0.5);
    let both = HandMode::Both.apply(&right, &v);
    assert!(both[0].visible && both[1].visible && !both[2].visible);
    assert_eq!((both[0].volume_pct, both[1].volume_pct), (100, 100));
    // Bibliothek vor Schritt 16: Standard-Lautstärken, die APP-Hand im Hintergrund.
    let old = [
        VoiceMix::SHOWN,
        VoiceMix::SHOWN,
        VoiceMix {
            volume_pct: 100,
            ..VoiceMix::OFF
        },
    ];
    let std = HandMode::Right.standard_volumes(&old, &v);
    assert_eq!(
        std.iter().map(|m| m.volume_pct).collect::<Vec<_>>(),
        [100, 50, 50]
    );
    assert!(!std[2].audible, "stumm bleibt stumm");
}

/// Bibliothek von vor Schritt 13: Die Klavierstimme (Spur, Kanal) hatte einen Eintrag ohne
/// Hand; er gilt jetzt für beide Hände. Ein Eintrag mit Hand gewinnt.
#[test]
fn old_library_entries_apply_to_both_hands() {
    let bytes = midi_file(&[
        ("Klavier", 0, Some(0), &[36, 72, 43, 76]),
        ("Bass", 1, Some(33), &[28]),
    ]);
    let song = Song::from_bytes(&bytes).unwrap();
    let piano = VoiceId {
        track: 1,
        channel: 0,
        hand: None,
    };
    let bass = VoiceId {
        track: 2,
        channel: 1,
        hand: None,
    };
    let old = vec![(piano, VoiceMix::HEARD), (bass, VoiceMix::OFF)];
    let mix = restore_mix(&song.voices, &old);
    assert_eq!(mix, [VoiceMix::HEARD, VoiceMix::HEARD, VoiceMix::OFF]);

    let mut new = old.clone();
    new.push((
        VoiceId {
            hand: Some(L),
            ..piano
        },
        VoiceMix::SHOWN,
    ));
    let mix = restore_mix(&song.voices, &new);
    assert_eq!(mix, [VoiceMix::HEARD, VoiceMix::SHOWN, VoiceMix::OFF]);
}

#[test]
fn keys_round_trip() {
    for h in [R, L] {
        assert_eq!(Hand::from_key(h.key()), Some(h));
        assert_eq!(h.other().other(), h);
    }
    assert_eq!(Hand::from_key("both"), None);
    for m in HandMode::ALL {
        assert_eq!(HandMode::of(m.hand()), m);
    }
}

/// Lautstärke pro Stimme für jede Klangquelle (auch die SoundFont): Die Hände einer
/// Klavierstimme liegen auf eigenen Kanälen und bekommen ihr eigenes CC7; die Velocity bleibt
/// wie in der Datei, stumm sendet keine Noten.
#[test]
fn hands_get_their_own_channel_volume_and_keep_their_velocity() {
    use crate::midi_out::mixing_sequencer;
    use crate::playback::MidiEvent;
    use crate::song::ControlKind;
    let bytes = midi_file(&[("Klavier", 0, Some(0), &[36, 72, 43, 76])]);
    let song = Song::from_bytes(&bytes).unwrap();
    let hands = song.hands.expect("geteilt");
    let (mut seq, used) = mixing_sequencer(&song);
    assert_eq!(used.count_ones(), 2, "jede Hand ihr Kanal");
    let mut events = Vec::new();
    seq.set_voice_gain(hands.right, 0.5, &mut |e| events.push(e));
    seq.set_voice_gain(hands.left, 0.8, &mut |e| events.push(e));
    seq.advance(2.5, &mut |e| events.push(e));
    let mut channel_of = [None, None];
    let mut cc7 = Vec::new();
    for e in &events {
        match *e {
            MidiEvent::NoteOn {
                channel,
                key,
                velocity,
            } => {
                assert_eq!(velocity, 90, "Velocity unverändert");
                let hand = usize::from(key >= 60);
                assert!(channel_of[hand].is_none_or(|c| c == channel));
                channel_of[hand] = Some(channel);
            }
            MidiEvent::Control {
                channel,
                kind:
                    ControlKind::Controller {
                        controller: 7,
                        value,
                    },
            } => cc7.push((channel, value)),
            _ => {}
        }
    }
    let (left, right) = (channel_of[0].unwrap(), channel_of[1].unwrap());
    assert_ne!(left, right);
    assert_eq!(cc7, [(right, 50), (left, 80)], "CC7 pro Hand");
    // Rechts stumm: keine Noten mehr von rechts, links spielt weiter.
    let (mut seq, _) = mixing_sequencer(&song);
    seq.set_voice_gain(hands.right, 0.0, &mut |_| {});
    let mut keys = Vec::new();
    seq.advance(2.5, &mut |e| {
        if let MidiEvent::NoteOn { key, .. } = e {
            keys.push(key);
        }
    });
    assert_eq!(keys, [36, 43]);
}

// ─────────── Trennpunkt pro Abschnitt, Einzelnoten (Schritt 18) ───────────

/// Eine Klavierstimme aus (Taste, Beginn, Dauer), geteilt wie beim Import.
fn piano_song(spec: &[(u8, f64, f64)]) -> Song {
    let mut song = Song::empty();
    let mut voice = Voice::for_test(0, 0, spec.len());
    voice.program = Some(0);
    song.voices.push(voice);
    song.notes = spec
        .iter()
        .map(|&(midi, start_s, duration_s)| crate::song::Note {
            midi,
            start_s,
            duration_s,
            velocity: 90,
            voice: 0,
            channel: 0,
        })
        .collect();
    song.notes
        .sort_by(|a, b| a.start_s.total_cmp(&b.start_s).then(a.midi.cmp(&b.midi)));
    song.duration_s = song.notes.iter().map(|n| n.end_s()).fold(0.0, f64::max);
    split_voice(&mut song, 0);
    song
}

/// Bass links, Melodie rechts, dazwischen ein Riff in der Mitte (G3–C5), dazu eine lange Note
/// über die Grenze bei 4 s und eine, die genau auf 8 s beginnt.
fn riff_song() -> Song {
    let mut spec = bass(0.0, 12);
    spec.extend((0..12).map(|i| (76 + (i % 3) as u8, i as f64 + 0.5, 0.4)));
    spec.extend([
        (55, 4.0, 0.3),
        (60, 4.25, 0.3),
        (64, 5.25, 0.3),
        (67, 6.25, 0.3),
    ]);
    spec.extend([(62, 3.75, 2.5), (65, 7.75, 1.5), (59, 8.0, 0.3)]);
    piano_song(&spec)
}

fn hand_of(song: &Song, i: usize) -> Hand {
    let h = song.hands.unwrap();
    if song.notes[i].voice == h.right { R } else { L }
}

fn hands_of(song: &Song) -> Vec<Hand> {
    (0..song.notes.len()).map(|i| hand_of(song, i)).collect()
}

fn index_of(song: &Song, midi: u8, start: f64) -> usize {
    song.notes
        .iter()
        .position(|n| n.midi == midi && n.start_s == start)
        .unwrap()
}

#[test]
fn a_section_split_only_reassigns_notes_that_begin_inside() {
    let auto = riff_song();
    let mut song = auto.clone();
    assert!(song.set_section_split(4.0, 8.0, Some(70)));
    for (i, n) in song.notes.iter().enumerate() {
        let expected = if begins_in(n.start_s, 4.0, 8.0) {
            if n.midi >= 70 { R } else { L }
        } else {
            hand_of(&auto, i)
        };
        assert_eq!(hand_of(&song, i), expected, "{n:?}");
    }
    // Lange Note über die Grenze bei 4 s: beginnt davor, bleibt bei der Automatik.
    let long_in = index_of(&song, 62, 3.75);
    assert_eq!(hand_of(&song, long_in), hand_of(&auto, long_in));
    // Beginnt vor 8 s und klingt darüber: gehört zum Abschnitt.
    assert_eq!(hand_of(&song, index_of(&song, 65, 7.75)), L);
    // Genau auf der Grenze 8 s: gehört zum nächsten (hier: global).
    let on_edge = index_of(&song, 59, 8.0);
    assert_eq!(hand_of(&song, on_edge), hand_of(&auto, on_edge));
    // Zähler stimmen mit den Noten.
    let h = song.hands.unwrap();
    let count = |v| song.notes.iter().filter(|n| n.voice == v).count();
    assert_eq!(song.voices[h.right].note_count, count(h.right));
    assert_eq!(song.voices[h.left].note_count, count(h.left));
    assert!(!song.set_section_split(4.0, 8.0, Some(70)), "unverändert");
}

#[test]
fn section_bounds_tolerate_the_rounding_of_the_library() {
    let mut a = riff_song();
    let mut b = riff_song();
    a.set_section_split(4.0, 8.0, Some(70));
    // Auf Millisekunden gerundet und zurückgelesen: dieselben Noten im Abschnitt.
    b.set_section_split(4.0004, 7.9996, Some(70));
    assert_eq!(hands_of(&a), hands_of(&b));
    assert!(begins_in(4.0, 4.0004, 8.0) && !begins_in(8.0, 4.0, 7.9996));
}

/// Loop ändern nach einer Korrektur: Der neue Abschnitt überlagert den alten, der Rest des
/// alten bleibt.
#[test]
fn a_newer_section_overlays_the_older_one() {
    let mut song = riff_song();
    song.set_section_split(4.0, 8.0, Some(70));
    song.set_section_split(6.0, 10.0, Some(50));
    let spans: Vec<(f64, f64, Option<u8>)> = song
        .hand_edits
        .sections
        .iter()
        .map(|s| (s.start, s.end, s.split))
        .collect();
    assert_eq!(spans, [(4.0, 6.0, Some(70)), (6.0, 10.0, Some(50))]);
    assert_eq!(hand_of(&song, index_of(&song, 64, 5.25)), L, "noch 70");
    assert_eq!(hand_of(&song, index_of(&song, 67, 6.25)), R, "jetzt 50");
    // Mitten hinein: der alte wird geteilt.
    song.set_section_split(4.5, 5.5, None);
    let spans: Vec<(f64, f64)> = song
        .hand_edits
        .sections
        .iter()
        .map(|s| (s.start, s.end))
        .collect();
    assert_eq!(spans, [(4.0, 4.5), (4.5, 5.5), (5.5, 6.0), (6.0, 10.0)]);
}

#[test]
fn resetting_a_section_returns_its_notes_to_the_global_rule() {
    let auto = riff_song();
    let mut song = auto.clone();
    song.set_section_split(4.0, 8.0, Some(70));
    song.toggle_note_hand(index_of(&song, 77, 4.5));
    assert!(song.clear_section(4.0, 8.0));
    assert_eq!(song, auto, "wie ohne Korrektur");
    assert!(!song.clear_section(4.0, 8.0), "nichts mehr da");

    // Teilweise zurücksetzen: nur der Bereich, der Rest des Abschnitts bleibt.
    song.set_section_split(4.0, 8.0, Some(70));
    assert!(song.clear_section(6.0, 10.0));
    let spans: Vec<(f64, f64)> = song
        .hand_edits
        .sections
        .iter()
        .map(|s| (s.start, s.end))
        .collect();
    assert_eq!(spans, [(4.0, 6.0)]);
    let i = index_of(&song, 67, 6.25);
    assert_eq!(hand_of(&song, i), hand_of(&auto, i));
}

#[test]
fn a_clicked_note_changes_hand_and_back() {
    let auto = riff_song();
    let mut song = auto.clone();
    let i = index_of(&song, 60, 4.25);
    let before = hand_of(&song, i);
    assert!(song.toggle_note_hand(i));
    assert_eq!(hand_of(&song, i), before.other());
    assert!(song.note_hand_edited(i));
    // Nur diese Note.
    for j in (0..song.notes.len()).filter(|&j| j != i) {
        assert_eq!(hand_of(&song, j), hand_of(&auto, j));
    }
    // Eine Einzelnote gilt vor dem Abschnitt und dem globalen Punkt.
    song.set_section_split(4.0, 8.0, Some(if before == R { 30 } else { 100 }));
    song.set_hand_split(Some(if before == R { 30 } else { 100 }));
    assert_eq!(hand_of(&song, i), before.other());
    song.set_hand_split(None);
    song.clear_section(4.0, 8.0);
    assert_eq!(song, auto, "zurücksetzen nimmt auch die Einzelnote");

    // Zweiter Klick: die Korrektur fällt weg.
    song.toggle_note_hand(i);
    assert!(song.toggle_note_hand(i));
    assert!(!song.note_hand_edited(i));
    assert_eq!(song, auto);
}

#[test]
fn hands_are_a_pure_function_of_the_saved_edits() {
    let mut a = riff_song();
    a.set_hand_split(Some(58));
    a.set_section_split(4.0, 8.0, Some(70));
    a.toggle_note_hand(index_of(&a, 78, 2.5));
    a.set_section_split(6.0, 10.0, None);
    // Andere Reihenfolge, globaler Punkt zuletzt.
    let mut b = riff_song();
    b.toggle_note_hand(index_of(&b, 78, 2.5));
    b.set_section_split(4.0, 6.0, Some(70));
    b.set_section_split(6.0, 10.0, None);
    b.set_hand_split(Some(58));
    assert_eq!(a, b);
    // Wie aus der Bibliothek geladen.
    let mut c = riff_song();
    c.set_hand_split(Some(58));
    assert!(c.set_hand_edits(a.hand_edits.clone()));
    assert_eq!(a, c);
    assert!(!c.set_hand_edits(a.hand_edits.clone()), "unverändert");
}

#[test]
fn loading_drops_invalid_edits_and_resolves_overlaps() {
    let mut song = riff_song();
    let edits = HandEdits {
        sections: vec![
            SectionSplit {
                start: 4.0,
                end: 8.0,
                split: Some(70),
            },
            SectionSplit {
                start: 9.0,
                end: 9.0,
                split: None,
            },
            SectionSplit {
                start: 1.0,
                end: 2.0,
                split: Some(5),
            },
            SectionSplit {
                start: 6.0,
                end: 7.0,
                split: None,
            },
        ],
        notes: vec![
            NoteHand {
                midi: 60,
                start_s: 4.25,
                hand: L,
            },
            NoteHand {
                midi: 60,
                start_s: 4.2502,
                hand: R,
            },
        ],
    };
    song.set_hand_edits(edits);
    let spans: Vec<(f64, f64, Option<u8>)> = song
        .hand_edits
        .sections
        .iter()
        .map(|s| (s.start, s.end, s.split))
        .collect();
    assert_eq!(
        spans,
        [(4.0, 6.0, Some(70)), (6.0, 7.0, None), (7.0, 8.0, Some(70))]
    );
    assert_eq!(
        song.hand_edits.notes.len(),
        1,
        "dieselbe Note: die spätere gilt"
    );
    assert_eq!(hand_of(&song, index_of(&song, 60, 4.25)), R);
}

#[test]
fn suggest_in_a_section_follows_its_notes() {
    let mut song = riff_song();
    song.set_section_split(4.0, 8.0, Some(66));
    assert_eq!(suggest_split_in(&song, 4.0, 8.0), Some(66), "eigener Punkt");
    // Anderer Bereich (Loop geändert): aus den Noten dort.
    let k = suggest_split_in(&song, 4.0, 6.0).unwrap();
    assert_eq!(changed_by_split(&song, 4.0, 6.0, k), 0);
    // Global zählen Noten in Abschnitten mit eigener Regel nicht mit.
    let h = song.hands.unwrap();
    let outside = song
        .notes
        .iter()
        .filter(|n| !begins_in(n.start_s, 4.0, 8.0))
        .map(|n| (n.midi, n.voice == h.right));
    assert_eq!(suggest_split(&song), Some(edits::best_split(outside)));
}

#[test]
fn hand_tracks_take_no_edits() {
    let bytes = midi_file(&[
        ("Piano Right Hand", 0, Some(0), &[72]),
        ("Piano Left Hand", 1, Some(0), &[40]),
    ]);
    let mut song = Song::from_bytes(&bytes).unwrap();
    assert!(!song.set_section_split(0.0, 1.0, Some(60)));
    assert!(!song.toggle_note_hand(0));
    assert!(song.hand_edits.is_empty());
}

/// Bericht Schritt 18 ([[haende-trennen-bericht]]): Rock-Teil von „Queen – Bohemian
/// Rhapsody“ (3:29–4:31, T. 137–203 in den 2/4-Takten der Datei) mit eigenem Trennpunkt G3.
/// Die Oktav-Riffs in der Mitte wechseln in die rechte Hand, außerhalb ändert sich nichts.
/// Zahlen mit `--nocapture`.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn rock_part_of_bohemian_rhapsody_with_its_own_split() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/midi/Queen - Bohemian Rhapsody.mid"
    );
    let auto = Song::from_bytes(&std::fs::read(path).unwrap()).unwrap();
    let bars = crate::bars::Bars::of(&auto);
    let span = bars.span_around(210.0, 270.0).unwrap();
    let (start, end) = (span.start, span.end);
    assert_eq!(bars.bar_numbers(span), (137, 203));
    let in_section = |n: &crate::song::Note| begins_in(n.start_s, start, end);
    let h = auto.hands.unwrap();
    let piano = |n: &&crate::song::Note| n.voice == h.right || n.voice == h.left;
    let total = auto
        .notes
        .iter()
        .filter(piano)
        .filter(|n| in_section(n))
        .count();
    for key in [60, 59, 57, 55] {
        println!(
            "Trennpunkt {} für T. 137–203: {} von {total} Noten wechseln die Hand",
            crate::theory::NoteNaming::German.note_label(key),
            changed_by_split(&auto, start, end, key)
        );
    }
    // Zum Vergleich: derselbe Punkt global verschöbe auch den Rest des Songs.
    let mut global = auto.clone();
    global.set_hand_split(Some(55));
    let elsewhere = (0..auto.notes.len())
        .filter(|&i| global.notes[i].voice != auto.notes[i].voice && !in_section(&auto.notes[i]))
        .count();
    println!("G3 global: außerhalb des Abschnitts wechselten {elsewhere} weitere Noten");
    let mut song = auto.clone();
    assert!(song.set_section_split(start, end, Some(55)));
    let changed: Vec<usize> = (0..song.notes.len())
        .filter(|&i| song.notes[i].voice != auto.notes[i].voice)
        .collect();
    assert_eq!(changed.len(), changed_by_split(&auto, start, end, 55));
    assert!(changed.len() > 100, "{}", changed.len());
    assert!(
        changed.iter().all(|&i| in_section(&song.notes[i])),
        "nur im Abschnitt"
    );
    assert!(
        changed.iter().all(|&i| song.notes[i].voice == h.right),
        "nur von links nach rechts"
    );
}
