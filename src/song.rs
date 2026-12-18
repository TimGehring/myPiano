//! Song-Modell und MIDI-Import.
//!
//! Reines Rust ohne Rune und Audio (siehe `docs/architecture.md`). Alle Zeiten sind
//! Song-Sekunden, also bereits über die Tempo-Map umgerechnet. Das Wiedergabetempo
//! (Übe-Geschwindigkeit) wirkt später nur auf die Clock, nie auf diese Daten.

use std::collections::HashMap;
use std::fmt;
use std::path::Path;

use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};

/// MIDI-Standard, wenn eine Datei kein Tempo setzt: 120 BPM.
const DEFAULT_US_PER_BEAT: u32 = 500_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub midi: u8,
    pub start_s: f64,
    pub duration_s: f64,
    pub velocity: u8,
    /// Index in `Song::tracks`.
    pub track: usize,
    /// MIDI-Kanal 0–15 (9 = Schlagzeug, „Kanal 10“).
    pub channel: u8,
}

impl Note {
    pub fn end_s(&self) -> f64 {
        self.start_s + self.duration_s
    }
}

/// Kanal-Ereignis ohne Note (Instrument, Regler, Pitch Bend), für die Wiedergabe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ControlEvent {
    pub time_s: f64,
    pub channel: u8,
    pub kind: ControlKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlKind {
    /// Program Change: Instrument 0–127 (General MIDI).
    Program(u8),
    /// Control Change 0–119 (Lautstärke, Pan, Sustain, Bank …). Channel-Mode-Messages
    /// (120–127, z. B. All Notes Off) bleiben draußen: die steuert der Sequencer selbst.
    Controller { controller: u8, value: u8 },
    /// Pitch Bend, 14 Bit, Mitte = 8192.
    PitchBend(u16),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// Aus dem Meta-Event „Track Name“, falls vorhanden.
    pub name: Option<String>,
    pub note_count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    /// Nur Spuren, die Noten enthalten (die Tempo-Spur eines Format-1-Files fällt weg).
    pub tracks: Vec<Track>,
    /// Sortiert nach `start_s`, dann `midi`.
    pub notes: Vec<Note>,
    /// Sortiert nach `time_s` (stabil: Reihenfolge innerhalb einer Spur bleibt).
    pub controls: Vec<ControlEvent>,
    /// Ende der letzten Note.
    pub duration_s: f64,
}

#[derive(Debug)]
pub enum LoadError {
    Io(std::io::Error),
    Midi(midly::Error),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io(e) => write!(f, "Datei nicht lesbar: {e}"),
            LoadError::Midi(e) => write!(f, "keine gültige MIDI-Datei: {e}"),
        }
    }
}

impl std::error::Error for LoadError {}

impl Song {
    pub fn load(path: impl AsRef<Path>) -> Result<Song, LoadError> {
        let bytes = std::fs::read(path).map_err(LoadError::Io)?;
        Song::from_bytes(&bytes)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Song, LoadError> {
        let smf = Smf::parse(bytes).map_err(LoadError::Midi)?;
        Ok(Song::from_smf(&smf))
    }

    /// Format 0 und 1 werden gleich behandelt (alle Spuren laufen parallel).
    /// Format 2 (sequenzielle Spuren) ist selten und wird ebenfalls parallel gelesen.
    pub fn from_smf(smf: &Smf) -> Song {
        let tempo = TempoMap::from_smf(smf);
        let mut tracks = Vec::new();
        let mut notes = Vec::new();
        let mut controls = Vec::new();

        for events in &smf.tracks {
            let mut name = None;
            let mut raw = Vec::new();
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
            let paired = pair_notes(&raw, tick);
            if paired.is_empty() {
                continue;
            }
            let track = tracks.len();
            tracks.push(Track {
                name,
                note_count: paired.len(),
            });
            notes.extend(paired.into_iter().map(|n| {
                let start_s = tempo.seconds(n.start_tick);
                Note {
                    midi: n.key,
                    start_s,
                    duration_s: tempo.seconds(n.end_tick) - start_s,
                    velocity: n.velocity,
                    track,
                    channel: n.channel,
                }
            }));
        }

        notes.sort_by(|a, b| {
            a.start_s
                .total_cmp(&b.start_s)
                .then(a.midi.cmp(&b.midi))
                .then(a.track.cmp(&b.track))
        });
        let duration_s = notes.iter().map(Note::end_s).fold(0.0, f64::max);
        // Stabil nach Tick: Reihenfolge innerhalb einer Spur (z. B. RPN-Folgen) bleibt erhalten.
        controls.sort_by_key(|&(tick, _, _)| tick);
        let controls = controls
            .into_iter()
            .map(|(tick, channel, kind)| ControlEvent {
                time_s: tempo.seconds(tick),
                channel,
                kind,
            })
            .collect();
        Song {
            tracks,
            notes,
            controls,
            duration_s,
        }
    }

    /// Ein leerer Song (z. B. wenn eine Datei nicht lesbar ist).
    pub fn empty() -> Song {
        Song {
            tracks: Vec::new(),
            notes: Vec::new(),
            controls: Vec::new(),
            duration_s: 0.0,
        }
    }

    /// Klick-Spur für `--sync-test`: eine kurze Note pro Sekunde, jede vierte höher (Betonung),
    /// als Woodblock (GM-Programm 116). Scharfer Anschlag, damit Ton und Aufleuchten gut
    /// vergleichbar sind.
    pub fn click_track(seconds: u32) -> Song {
        const WOODBLOCK: u8 = 115; // GM 116, 0-basiert
        let notes: Vec<Note> = (0..seconds)
            .map(|i| Note {
                midi: if i % 4 == 0 { 84 } else { 79 }, // C6 / G5
                start_s: f64::from(i),
                duration_s: 0.2,
                velocity: if i % 4 == 0 { 127 } else { 100 },
                track: 0,
                channel: 0,
            })
            .collect();
        Song {
            tracks: vec![Track {
                name: Some("Klick".into()),
                note_count: notes.len(),
            }],
            duration_s: notes.iter().map(Note::end_s).fold(0.0, f64::max),
            notes,
            controls: vec![ControlEvent {
                time_s: 0.0,
                channel: 0,
                kind: ControlKind::Program(WOODBLOCK),
            }],
        }
    }

    /// Lesbare Übersicht der Spuren, z. B. fürs Log.
    pub fn track_summary(&self) -> String {
        let mut out = format!(
            "{} Spur(en), {} Noten, {:.1} s\n",
            self.tracks.len(),
            self.notes.len(),
            self.duration_s
        );
        for (i, t) in self.tracks.iter().enumerate() {
            let name = t.name.as_deref().unwrap_or("(ohne Namen)");
            out.push_str(&format!("  [{i}] {name}: {} Noten\n", t.note_count));
        }
        out
    }
}

/// MIDI-Texte sind meist ASCII, manchmal Latin-1. Leere Namen zählen als „kein Name“.
fn decode_text(bytes: &[u8]) -> Option<String> {
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
    };
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!text.is_empty()).then(|| text.to_owned())
}

/// Umrechnung Ticks → Sekunden über alle Tempowechsel hinweg.
#[derive(Debug, Clone)]
pub struct TempoMap {
    kind: TempoKind,
}

#[derive(Debug, Clone)]
enum TempoKind {
    /// Ticks pro Viertel und stückweise konstante Tempo-Abschnitte, sortiert nach Tick.
    Metrical {
        ticks_per_beat: f64,
        segments: Vec<TempoSegment>,
    },
    /// SMPTE: feste Ticks pro Sekunde, Tempo-Events spielen keine Rolle.
    Timecode { ticks_per_second: f64 },
}

#[derive(Debug, Clone, Copy)]
struct TempoSegment {
    tick: u64,
    /// Sekunden bis zum Beginn dieses Abschnitts.
    seconds: f64,
    us_per_beat: u32,
}

impl TempoMap {
    /// `changes`: (Tick, Mikrosekunden pro Viertel), in beliebiger Reihenfolge.
    pub fn metrical(ticks_per_beat: u16, changes: &[(u64, u32)]) -> TempoMap {
        let mut changes = changes.to_vec();
        // Stabil sortieren: bei mehreren Tempi am selben Tick gewinnt das letzte.
        changes.sort_by_key(|&(tick, _)| tick);
        let ticks_per_beat = f64::from(ticks_per_beat.max(1));
        let mut segments = vec![TempoSegment {
            tick: 0,
            seconds: 0.0,
            us_per_beat: DEFAULT_US_PER_BEAT,
        }];
        for (tick, us_per_beat) in changes {
            let last = *segments.last().expect("never empty");
            if tick == last.tick {
                segments.last_mut().expect("never empty").us_per_beat = us_per_beat;
            } else {
                let seconds =
                    last.seconds + seconds_in(tick - last.tick, last.us_per_beat, ticks_per_beat);
                segments.push(TempoSegment {
                    tick,
                    seconds,
                    us_per_beat,
                });
            }
        }
        TempoMap {
            kind: TempoKind::Metrical {
                ticks_per_beat,
                segments,
            },
        }
    }

    pub fn timecode(frames_per_second: f32, ticks_per_frame: u8) -> TempoMap {
        let ticks_per_second = f64::from(frames_per_second) * f64::from(ticks_per_frame.max(1));
        TempoMap {
            kind: TempoKind::Timecode { ticks_per_second },
        }
    }

    /// Tempo-Events aus allen Spuren (in Format 1 stehen sie meist in Spur 0).
    pub fn from_smf(smf: &Smf) -> TempoMap {
        match smf.header.timing {
            Timing::Metrical(tpb) => {
                let mut changes = Vec::new();
                for events in &smf.tracks {
                    let mut tick = 0u64;
                    for event in events {
                        tick += u64::from(event.delta.as_int());
                        if let TrackEventKind::Meta(MetaMessage::Tempo(us)) = event.kind {
                            changes.push((tick, us.as_int()));
                        }
                    }
                }
                TempoMap::metrical(tpb.as_int(), &changes)
            }
            Timing::Timecode(fps, sub) => TempoMap::timecode(fps.as_f32(), sub),
        }
    }

    pub fn seconds(&self, tick: u64) -> f64 {
        match &self.kind {
            TempoKind::Metrical {
                ticks_per_beat,
                segments,
            } => {
                let i = segments.partition_point(|s| s.tick <= tick) - 1; // segments[0].tick == 0
                let seg = segments[i];
                seg.seconds + seconds_in(tick - seg.tick, seg.us_per_beat, *ticks_per_beat)
            }
            TempoKind::Timecode { ticks_per_second } => tick as f64 / ticks_per_second,
        }
    }
}

fn seconds_in(ticks: u64, us_per_beat: u32, ticks_per_beat: f64) -> f64 {
    ticks as f64 / ticks_per_beat * f64::from(us_per_beat) / 1_000_000.0
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum RawEvent {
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
struct TickNote {
    key: u8,
    channel: u8,
    start_tick: u64,
    end_tick: u64,
    velocity: u8,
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
fn pair_notes(events: &[RawEvent], track_end_tick: u64) -> Vec<TickNote> {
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

    const TEST_MID: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test.mid");

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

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
    fn default_tempo_is_120_bpm() {
        let map = TempoMap::metrical(480, &[]);
        assert!(close(map.seconds(480), 0.5));
        assert!(close(map.seconds(1920), 2.0));
    }

    #[test]
    fn tempo_changes_accumulate() {
        // 120 BPM, ab Tick 960 60 BPM, ab Tick 1920 240 BPM.
        let map = TempoMap::metrical(480, &[(1920, 250_000), (0, 500_000), (960, 1_000_000)]);
        assert!(close(map.seconds(960), 1.0)); // 2 Viertel à 0,5 s
        assert!(close(map.seconds(1440), 2.0)); // + 1 Viertel à 1 s
        assert!(close(map.seconds(1920), 3.0));
        assert!(close(map.seconds(2400), 3.25)); // + 1 Viertel à 0,25 s
    }

    #[test]
    fn last_tempo_at_the_same_tick_wins() {
        let map = TempoMap::metrical(480, &[(0, 1_000_000), (0, 250_000)]);
        assert!(close(map.seconds(480), 0.25));
    }

    #[test]
    fn timecode_ignores_tempo() {
        let map = TempoMap::timecode(25.0, 40); // 1000 Ticks pro Sekunde
        assert!(close(map.seconds(2500), 2.5));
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

    /// `assets/midi/test.mid` wird von `examples/make_test_mid.rs` erzeugt.
    #[test]
    fn imports_test_mid() {
        let song = Song::load(TEST_MID).expect("test.mid lesbar");

        let names: Vec<_> = song.tracks.iter().map(|t| t.name.as_deref()).collect();
        assert_eq!(names, vec![Some("Melodie"), Some("Begleitung"), None]);
        let counts: Vec<_> = song.tracks.iter().map(|t| t.note_count).collect();
        assert_eq!(counts, vec![17, 6, 1]);
        assert_eq!(song.notes.len(), 24);

        let melody: Vec<_> = song.notes.iter().filter(|n| n.track == 0).collect();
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
        assert!(song.track_summary().contains("[1] Begleitung: 6 Noten"));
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

    #[test]
    fn click_track_has_one_note_per_second() {
        let song = Song::click_track(8);
        assert_eq!(song.notes.len(), 8);
        assert!(
            song.notes
                .iter()
                .enumerate()
                .all(|(i, n)| n.start_s == i as f64)
        );
        assert_eq!(song.notes[0].midi, 84);
        assert_eq!(song.notes[1].midi, 79);
        assert_eq!(song.controls[0].kind, ControlKind::Program(115));
    }
}
