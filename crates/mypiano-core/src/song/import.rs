//! MIDI-Import: `Song::from_smf` (Spuren, Kanäle → Stimmen, Controller, Namen).

use super::*;

impl Song {
    /// Format 0 und 1 werden gleich behandelt (alle Spuren laufen parallel).
    /// Format 2 (sequenzielle Spuren) ist selten und wird ebenfalls parallel gelesen.
    pub fn from_smf(smf: &Smf) -> Song {
        let tempo = TempoMap::from_smf(smf);
        let meters = meters_of(smf);
        let mut voices = Vec::new();
        let mut voice_tracks = Vec::new(); // pro Stimme: (Spurname, Stimmen in dieser Spur)
        let mut notes = Vec::new();
        let mut controls = Vec::new();

        for (track_index, events) in smf.tracks.iter().enumerate() {
            let mut name = None;
            let mut raw = Vec::new();
            let mut programs: HashMap<u8, u8> = HashMap::new();
            let mut tick = 0u64;
            for event in events {
                tick += u64::from(event.delta.as_int());
                match event.kind {
                    TrackEventKind::Meta(MetaMessage::TrackName(bytes)) if name.is_none() => {
                        name = decode_text(bytes);
                    }
                    TrackEventKind::Midi { channel, message } => {
                        let channel = channel.as_int();
                        match message {
                            MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                                raw.push(RawEvent::On {
                                    tick,
                                    channel,
                                    key: key.as_int(),
                                    velocity: vel.as_int(),
                                });
                            }
                            // NoteOn mit Velocity 0 ist laut Standard ein NoteOff.
                            MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                                raw.push(RawEvent::Off {
                                    tick,
                                    channel,
                                    key: key.as_int(),
                                });
                            }
                            MidiMessage::ProgramChange { program } => {
                                programs.entry(channel).or_insert(program.as_int());
                                controls.push((
                                    tick,
                                    channel,
                                    ControlKind::Program(program.as_int()),
                                ));
                            }
                            MidiMessage::Controller { controller, value }
                                if controller.as_int() < 120 =>
                            {
                                controls.push((
                                    tick,
                                    channel,
                                    ControlKind::Controller {
                                        controller: controller.as_int(),
                                        value: value.as_int(),
                                    },
                                ));
                            }
                            MidiMessage::PitchBend { bend } => {
                                controls.push((
                                    tick,
                                    channel,
                                    ControlKind::PitchBend(bend.0.as_int()),
                                ));
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            // Eine Stimme pro Kanal mit Noten, nach Kanal sortiert.
            let mut by_channel: BTreeMap<u8, Vec<TickNote>> = BTreeMap::new();
            for n in pair_notes(&raw, tick) {
                by_channel.entry(n.channel).or_default().push(n);
            }
            let in_track = by_channel.len();
            for (channel, paired) in by_channel {
                let voice = voices.len();
                let mean_pitch =
                    paired.iter().map(|n| f64::from(n.key)).sum::<f64>() / paired.len() as f64;
                voices.push(Voice {
                    track: track_index,
                    channel,
                    name: String::new(),
                    program: programs.get(&channel).copied(),
                    note_count: paired.len(),
                    mean_pitch: mean_pitch as f32,
                    hand: None,
                });
                voice_tracks.push((name.clone(), in_track));
                notes.extend(paired.into_iter().map(|n| {
                    let start_s = tempo.seconds(n.start_tick);
                    Note {
                        midi: n.key,
                        start_s,
                        duration_s: tempo.seconds(n.end_tick) - start_s,
                        velocity: n.velocity,
                        voice,
                        channel: n.channel,
                    }
                }));
            }
        }

        // Stabil nach Tick: Reihenfolge innerhalb einer Spur (z. B. RPN-Folgen) bleibt erhalten.
        controls.sort_by_key(|&(tick, _, _)| tick);
        // Kein Program Change in der eigenen Spur: der erste des Kanals in der ganzen Datei.
        for v in voices.iter_mut().filter(|v| v.program.is_none()) {
            v.program = controls.iter().find_map(|&(_, channel, kind)| match kind {
                ControlKind::Program(p) if channel == v.channel => Some(p),
                _ => None,
            });
        }
        let labels: Vec<VoiceLabel> = voices
            .iter()
            .zip(&voice_tracks)
            .map(|(v, (track_name, in_track))| VoiceLabel {
                track_name: track_name.as_deref(),
                voices_in_track: *in_track,
                channel: v.channel,
                program: v.program,
            })
            .collect();
        for (v, name) in voices.iter_mut().zip(name_voices(&labels)) {
            v.name = name;
        }

        notes.sort_by(|a, b| {
            a.start_s
                .total_cmp(&b.start_s)
                .then(a.midi.cmp(&b.midi))
                .then(a.voice.cmp(&b.voice))
        });
        let duration_s = notes.iter().map(Note::end_s).fold(0.0, f64::max);
        let controls = controls
            .into_iter()
            .map(|(tick, channel, kind)| ControlEvent {
                time_s: tempo.seconds(tick),
                channel,
                kind,
            })
            .collect();
        let beats = match smf.header.timing {
            Timing::Metrical(tpb) => beat_grid(&tempo, tpb.as_int(), &meters, duration_s),
            Timing::Timecode(..) => Beat::regular(TIMECODE_BEAT_S, 4, duration_s),
        };
        let meter = meters
            .first()
            .filter(|m| m.tick == 0)
            .map_or((4, 4), |m| (m.numerator, 1u8 << m.denominator_pow.min(6)));
        let bpm = match smf.header.timing {
            Timing::Metrical(_) => Some(60_000_000.0 / f64::from(tempo.us_per_beat_at_start())),
            Timing::Timecode(..) => None,
        };
        // Spurnamen nur für Spuren mit genau einer Stimme (wie beim Namen der Stimme).
        let track_names: Vec<Option<&str>> = voice_tracks
            .iter()
            .map(|(name, in_track)| name.as_deref().filter(|_| *in_track == 1))
            .collect();
        let mut song = Song {
            voices,
            notes,
            controls,
            beats,
            duration_s,
            info: SongInfo { meter, bpm },
            hands: None,
        };
        crate::hands::separate(&mut song, &track_names);
        song
    }
}

/// MIDI-Texte sind meist ASCII, manchmal Latin-1. Leere Namen zählen als „kein Name“.
pub(super) fn decode_text(bytes: &[u8]) -> Option<String> {
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
    };
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::tests::{TEST_FORMAT0_MID, TEST_MID, close};

    /// `assets/midi/test.mid` wird von `examples/make_test_mid.rs` erzeugt.
    #[test]
    fn imports_test_mid() {
        let song = Song::load(TEST_MID).expect("test.mid lesbar");

        // Spur 0 (Tempo) hat keine Noten und keine Stimme.
        let names: Vec<_> = song.voices.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, vec!["Melodie", "Begleitung", "Stimme 3", "Akkorde"]);
        let origin: Vec<_> = song.voices.iter().map(|v| (v.track, v.channel)).collect();
        assert_eq!(origin, vec![(1, 0), (2, 1), (3, 2), (4, 3)]);
        let counts: Vec<_> = song.voices.iter().map(|v| v.note_count).collect();
        assert_eq!(counts, vec![17, 6, 1, 13]);
        assert!(song.voices.iter().all(|v| v.program.is_none()));
        assert_eq!(song.voices[2].mean_pitch, 67.0);
        assert_eq!(song.notes.len(), 37);
        assert!(close(song.duration_s, 24.0));

        let melody: Vec<_> = song.notes.iter().filter(|n| n.voice == 0).collect();
        // Erste Note: C4 auf Schlag 2 (120 BPM).
        assert_eq!(melody[0].midi, 60);
        assert!(close(melody[0].start_s, 0.5));
        assert!(close(melody[0].duration_s, 0.4375));
        // Tempowechsel auf 60 BPM ab Takt 3 (Tick 3840 = 4,0 s): Viertel dauern dort 1 s.
        assert!(close(melody[7].start_s, 4.0));
        assert!(close(melody[8].start_s, 5.0));
        assert!(close(melody[9].start_s, 6.0));
        // Die Melodie endet mit NoteOn/Velocity 0; 420 Ticks bei 60 BPM = 0,875 s.
        assert!(close(melody[8].duration_s, 0.875));
        // Überlappendes C4 am Schluss: erste Note endet, wo die zweite beginnt.
        let last_two = &melody[15..];
        assert!(last_two.iter().all(|n| n.midi == 60));
        assert!(close(last_two[0].end_s(), last_two[1].start_s));

        assert!(song.notes.windows(2).all(|w| w[0].start_s <= w[1].start_s));
        assert!(close(
            song.duration_s,
            song.notes.iter().map(Note::end_s).fold(0.0, f64::max)
        ));
        assert!(song.voice_summary().contains("[1] Begleitung: 6 Noten"));
    }

    /// Format 0: eine Spur, vier Kanäle → vier Stimmen. Der Spurname (Songtitel) passt auf
    /// keine allein, also gelten die Instrumentnamen.
    #[test]
    fn format_0_is_split_by_channel() {
        let song = Song::load(TEST_FORMAT0_MID).expect("test-format0.mid lesbar");
        let voices: Vec<_> = song
            .voices
            .iter()
            .map(|v| (v.name.as_str(), v.channel, v.program, v.note_count))
            .collect();
        assert_eq!(
            voices,
            vec![
                ("Akustischer Flügel", 0, Some(0), 4),
                ("E-Bass (Finger)", 1, Some(33), 2),
                ("Akustischer Flügel 2", 3, Some(0), 1),
                ("Schlagzeug", 9, None, 4),
            ]
        );
        assert!(song.voices.iter().all(|v| v.track == 0));
        assert!(song.voices[3].is_drums() && !song.voices[3].is_piano());
        assert!(song.voices[0].is_piano() && song.voices[2].is_piano());
        assert_eq!(song.voices[0].mean_pitch, 65.75);
        // Jede Note zeigt auf die Stimme ihres Kanals.
        assert!(
            song.notes
                .iter()
                .all(|n| song.voices[n.voice].channel == n.channel)
        );
        let suggested = mix::suggest_mix(&song.voices);
        use mix::VoiceMix as M;
        assert_eq!(suggested, vec![M::SHOWN, M::HEARD, M::SHOWN, M::OFF]);
    }

    /// Program Change in einer anderen Spur (z. B. Format 1 mit Setup-Spur) zählt auch.
    #[test]
    fn program_from_another_track() {
        use midly::num::{u4, u7, u28};
        use midly::{Format, Header, TrackEvent};
        let ev = |delta: u32, channel: u8, message| TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Midi {
                channel: u4::new(channel),
                message,
            },
        };
        let mut smf = Smf::new(Header::new(Format::Parallel, Timing::Metrical(480.into())));
        smf.tracks.push(vec![ev(
            0,
            2,
            MidiMessage::ProgramChange {
                program: u7::new(40),
            },
        )]);
        smf.tracks.push(vec![
            ev(
                0,
                2,
                MidiMessage::NoteOn {
                    key: u7::new(76),
                    vel: u7::new(90),
                },
            ),
            ev(
                480,
                2,
                MidiMessage::NoteOff {
                    key: u7::new(76),
                    vel: u7::new(0),
                },
            ),
        ]);
        let song = Song::from_smf(&smf);
        assert_eq!(song.voices.len(), 1);
        assert_eq!(song.voices[0].track, 1);
        assert_eq!(song.voices[0].program, Some(40));
        assert_eq!(song.voices[0].name, "Violine");
    }

    #[test]
    fn controls_are_imported_in_time_order() {
        use midly::num::{u4, u7, u14, u28};
        use midly::{Format, Header, PitchBend, TrackEvent};
        let ev = |delta: u32, channel: u8, message| TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Midi {
                channel: u4::new(channel),
                message,
            },
        };
        let mut smf = Smf::new(Header::new(
            Format::SingleTrack,
            Timing::Metrical(480.into()),
        ));
        smf.tracks.push(vec![
            ev(
                0,
                9,
                MidiMessage::ProgramChange {
                    program: u7::new(5),
                },
            ),
            ev(
                0,
                9,
                MidiMessage::NoteOn {
                    key: u7::new(36),
                    vel: u7::new(90),
                },
            ),
            ev(
                480,
                9,
                MidiMessage::Controller {
                    controller: u7::new(7),
                    value: u7::new(64),
                },
            ),
            // All Notes Off (123) gehört dem Sequencer, wird nicht importiert.
            ev(
                0,
                9,
                MidiMessage::Controller {
                    controller: u7::new(123),
                    value: u7::new(0),
                },
            ),
            ev(
                480,
                9,
                MidiMessage::PitchBend {
                    bend: PitchBend(u14::new(9000)),
                },
            ),
            ev(
                0,
                9,
                MidiMessage::NoteOff {
                    key: u7::new(36),
                    vel: u7::new(0),
                },
            ),
        ]);
        let song = Song::from_smf(&smf);
        assert_eq!(song.notes[0].channel, 9);
        let kinds: Vec<_> = song.controls.iter().map(|c| (c.time_s, c.kind)).collect();
        assert_eq!(
            kinds,
            vec![
                (0.0, ControlKind::Program(5)),
                (
                    0.5,
                    ControlKind::Controller {
                        controller: 7,
                        value: 64
                    }
                ),
                (1.0, ControlKind::PitchBend(9000)),
            ]
        );
    }
}
