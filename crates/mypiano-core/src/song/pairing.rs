//! Paarung von Note On/Off zu Noten (siehe [[0004-noten-paarung]]).

use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum RawEvent {
    On {
        tick: u64,
        channel: u8,
        key: u8,
        velocity: u8,
    },
    Off {
        tick: u64,
        channel: u8,
        key: u8,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct TickNote {
    pub(super) key: u8,
    pub(super) channel: u8,
    pub(super) start_tick: u64,
    pub(super) end_tick: u64,
    pub(super) velocity: u8,
}

/// Paart NoteOn/NoteOff einer Spur zu Noten.
///
/// - Gepaart wird pro (Kanal, Taste) nach FIFO: das erste offene NoteOn endet mit dem ersten NoteOff.
/// - Überlappen sich danach zwei Noten derselben Taste **auf demselben Kanal** (= in derselben
///   Stimme), wird die frühere am Beginn der späteren gekürzt. Eine Taste kann nur einmal
///   gedrückt sein; so entsteht in der Roll kein Doppelbalken. Verschiedene Kanäle sind
///   verschiedene Stimmen und kürzen sich nicht gegenseitig (Bassdrum und Bass auf Taste 36).
/// - NoteOffs ohne offenes NoteOn werden ignoriert, offene Noten enden bei `track_end_tick`.
/// - Noten ohne Länge (z. B. doppeltes NoteOn am selben Tick) fallen weg.
pub(super) fn pair_notes(events: &[RawEvent], track_end_tick: u64) -> Vec<TickNote> {
    let mut open: HashMap<(u8, u8), std::collections::VecDeque<usize>> = HashMap::new();
    let mut notes: Vec<(TickNote, bool)> = Vec::new(); // (Note, geschlossen)
    for &event in events {
        match event {
            RawEvent::On {
                tick,
                channel,
                key,
                velocity,
            } => {
                open.entry((channel, key))
                    .or_default()
                    .push_back(notes.len());
                notes.push((
                    TickNote {
                        key,
                        channel,
                        start_tick: tick,
                        end_tick: tick,
                        velocity,
                    },
                    false,
                ));
            }
            RawEvent::Off { tick, channel, key } => {
                if let Some(i) = open.get_mut(&(channel, key)).and_then(|q| q.pop_front()) {
                    notes[i] = (
                        TickNote {
                            end_tick: tick,
                            ..notes[i].0
                        },
                        true,
                    );
                }
            }
        }
    }
    let mut notes: Vec<TickNote> = notes
        .into_iter()
        .map(|(n, closed)| {
            if closed {
                n
            } else {
                TickNote {
                    end_tick: track_end_tick.max(n.start_tick),
                    ..n
                }
            }
        })
        .collect();

    // Überlappungen derselben Taste innerhalb eines Kanals (einer Stimme) auflösen.
    notes.sort_by_key(|n| (n.channel, n.key, n.start_tick));
    for i in 1..notes.len() {
        let same = (notes[i - 1].channel, notes[i - 1].key) == (notes[i].channel, notes[i].key);
        if same && notes[i - 1].end_tick > notes[i].start_tick {
            notes[i - 1].end_tick = notes[i].start_tick;
        }
    }
    notes.retain(|n| n.end_tick > n.start_tick);
    notes.sort_by_key(|n| (n.start_tick, n.key));
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::tests::close;

    fn on(tick: u64, key: u8) -> RawEvent {
        RawEvent::On {
            tick,
            channel: 0,
            key,
            velocity: 100,
        }
    }

    fn off(tick: u64, key: u8) -> RawEvent {
        RawEvent::Off {
            tick,
            channel: 0,
            key,
        }
    }

    #[test]
    fn notes_pair_in_order() {
        let notes = pair_notes(&[on(0, 60), on(0, 64), off(100, 64), off(200, 60)], 300);
        assert_eq!(notes.len(), 2);
        assert_eq!(
            (notes[0].key, notes[0].start_tick, notes[0].end_tick),
            (60, 0, 200)
        );
        assert_eq!(
            (notes[1].key, notes[1].start_tick, notes[1].end_tick),
            (64, 0, 100)
        );
    }

    #[test]
    fn overlapping_same_key_is_split_not_stacked() {
        // C4 an bei 0, nochmal an bei 240, aus bei 480, aus bei 720.
        let notes = pair_notes(&[on(0, 60), on(240, 60), off(480, 60), off(720, 60)], 1000);
        let spans: Vec<_> = notes.iter().map(|n| (n.start_tick, n.end_tick)).collect();
        assert_eq!(spans, vec![(0, 240), (240, 720)]);
    }

    /// Verschiedene Kanäle sind verschiedene Stimmen: Sie kürzen sich nicht gegenseitig.
    #[test]
    fn same_key_on_different_channels_is_not_shortened() {
        let events = [
            RawEvent::On {
                tick: 0,
                channel: 0,
                key: 60,
                velocity: 90,
            },
            RawEvent::On {
                tick: 100,
                channel: 1,
                key: 60,
                velocity: 90,
            },
            RawEvent::Off {
                tick: 200,
                channel: 0,
                key: 60,
            },
            RawEvent::Off {
                tick: 300,
                channel: 1,
                key: 60,
            },
        ];
        let spans: Vec<_> = pair_notes(&events, 400)
            .iter()
            .map(|n| (n.start_tick, n.end_tick))
            .collect();
        assert_eq!(spans, vec![(0, 200), (100, 300)]);
    }

    #[test]
    fn stray_off_is_ignored_and_open_note_ends_with_track() {
        let notes = pair_notes(&[off(10, 62), on(20, 60), on(20, 60)], 500);
        // Doppeltes NoteOn am selben Tick: nur eine Note bleibt, sie endet mit der Spur.
        assert_eq!(
            notes,
            vec![TickNote {
                key: 60,
                channel: 0,
                start_tick: 20,
                end_tick: 500,
                velocity: 100
            }]
        );
    }

    #[test]
    fn velocity_zero_note_on_ends_a_note() {
        use midly::num::{u4, u7, u28};
        use midly::{Format, Header, TrackEvent};
        let ev = |delta: u32, key: u8, vel: u8| TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Midi {
                channel: u4::new(0),
                message: MidiMessage::NoteOn {
                    key: u7::new(key),
                    vel: u7::new(vel),
                },
            },
        };
        let mut smf = Smf::new(Header::new(
            Format::SingleTrack,
            Timing::Metrical(480.into()),
        ));
        smf.tracks.push(vec![ev(0, 60, 80), ev(480, 60, 0)]);
        let song = Song::from_smf(&smf);
        assert_eq!(song.notes.len(), 1);
        assert_eq!(song.notes[0].channel, 0);
        assert!(close(song.notes[0].duration_s, 0.5));
        assert_eq!(song.notes[0].velocity, 80);
    }
}
