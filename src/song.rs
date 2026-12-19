//! Song-Modell und MIDI-Import.
//!
//! Reines Rust ohne Rune und Audio (siehe `docs/architecture.md`). Alle Zeiten sind
//! Song-Sekunden, also bereits über die Tempo-Map umgerechnet. Das Wiedergabetempo
//! (Übe-Geschwindigkeit) wirkt später nur auf die Clock, nie auf diese Daten.
//!
//! Eine Spur wird nach MIDI-Kanal in **Stimmen** geteilt (siehe [[0006-stimmen-spurwahl]]).

pub mod gm;
pub mod mix;

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};

use crate::theory::chords::{BeatMark, ChordTimeline, Sounding};

/// MIDI-Standard, wenn eine Datei kein Tempo setzt: 120 BPM.
const DEFAULT_US_PER_BEAT: u32 = 500_000;
/// Schlagraster für SMPTE-Dateien (ohne Viertel): 0,5 s, wie 120 BPM.
const TIMECODE_BEAT_S: f64 = 0.5;

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub midi: u8,
    pub start_s: f64,
    pub duration_s: f64,
    pub velocity: u8,
    /// Index in `Song::voices`.
    pub voice: usize,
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

/// MIDI-Kanal des Schlagzeugs (Kanal 10, 0-basiert 9).
pub const DRUM_CHANNEL: u8 = 9;

/// Eine Stimme: alle Noten eines MIDI-Kanals in einer Spur.
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    /// Index der Spur in der MIDI-Datei (mitgezählt: Spuren ohne Noten).
    pub track: usize,
    pub channel: u8,
    /// Anzeigename, immer gesetzt und innerhalb des Songs eindeutig (siehe [`name_voices`]).
    pub name: String,
    /// Erster Program Change des Kanals (in dieser Spur, sonst irgendwo in der Datei).
    pub program: Option<u8>,
    pub note_count: usize,
    /// Mittlere Tonhöhe (MIDI-Nummer).
    pub mean_pitch: f32,
}

impl Voice {
    pub fn is_drums(&self) -> bool {
        self.channel == DRUM_CHANNEL
    }

    /// Klavier laut General MIDI (Programm 0–7). Ohne Program Change: unbekannt, also nein.
    pub fn is_piano(&self) -> bool {
        !self.is_drums() && self.program.is_some_and(|p| p <= 7)
    }

    /// Eine Stimme ohne Instrument für Tests (Spur = Index, Name „Stimme N“).
    #[cfg(test)]
    pub fn for_test(index: usize, channel: u8, note_count: usize) -> Voice {
        Voice {
            track: index,
            channel,
            name: format!("Stimme {}", index + 1),
            program: None,
            note_count,
            mean_pitch: 60.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    /// Nur Stimmen mit Noten, nach Spur und Kanal sortiert.
    pub voices: Vec<Voice>,
    /// Sortiert nach `start_s`, dann `midi`.
    pub notes: Vec<Note>,
    /// Sortiert nach `time_s` (stabil: Reihenfolge innerhalb einer Spur bleibt).
    pub controls: Vec<ControlEvent>,
    /// Schlagraster: Beginn jedes Schlags, bis zur ersten Schlaggrenze ≥ `duration_s`
    /// (aufeinanderfolgende Einträge bilden die Fenster der Akkorderkennung). Leer ohne Noten.
    pub beats: Vec<Beat>,
    /// Ende der letzten Note.
    pub duration_s: f64,
    /// Taktart und Tempo am Songanfang, für die Infozeile unter dem Titel.
    pub info: SongInfo,
}

/// Taktart und Tempo am Songanfang (Tick 0), nur zur Anzeige. Spätere Wechsel zählen nicht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SongInfo {
    /// Zähler und Nenner, z. B. `(4, 4)`. Ohne Angabe 4/4.
    pub meter: (u8, u8),
    /// Viertel pro Minute. Ohne Tempo-Event 120; SMPTE-Zeitbasis: `None`.
    pub bpm: Option<f64>,
}

impl Default for SongInfo {
    fn default() -> SongInfo {
        SongInfo {
            meter: (4, 4),
            bpm: Some(120.0),
        }
    }
}

/// Ein Schlag im Takt (siehe [[0007-akkorderkennung]]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    /// Beginn in Song-Sekunden.
    pub time_s: f64,
    /// Takt ab 1 (Takt 1 beginnt bei Tick 0, Auftakte werden nicht erkannt).
    pub bar: u32,
    /// Schlag im Takt ab 1.
    pub beat: u32,
    /// Schläge pro Takt (aus der Taktart).
    pub per_bar: u32,
}

impl Beat {
    /// Gleichmäßiges Raster: alle `interval_s` ein Schlag, `per_bar` Schläge pro Takt, bis zur
    /// ersten Grenze ≥ `duration_s`.
    pub fn regular(interval_s: f64, per_bar: u32, duration_s: f64) -> Vec<Beat> {
        if duration_s <= 0.0 || interval_s <= 0.0 {
            return Vec::new();
        }
        let count = (duration_s / interval_s).ceil() as u32;
        (0..=count)
            .map(|i| Beat {
                time_s: f64::from(i) * interval_s,
                bar: i / per_bar + 1,
                beat: i % per_bar + 1,
                per_bar,
            })
            .collect()
    }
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
    /// Liest eine MIDI-Datei. Nur für Tests: Die App liest die Datei selbst (Hash für die
    /// Bibliothek) und ruft [`Song::from_bytes`].
    #[cfg(test)]
    pub fn load(path: impl AsRef<std::path::Path>) -> Result<Song, LoadError> {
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
        Song {
            voices,
            notes,
            controls,
            beats,
            duration_s,
            info: SongInfo { meter, bpm },
        }
    }

    /// Akkord-Zeitleiste aus allen Stimmen außer Schlagzeug, unabhängig von der Sichtbarkeit,
    /// ein Fenster pro Schlag, geglättet.
    pub fn chords(&self) -> ChordTimeline {
        ChordTimeline::build(&self.sounding(), &self.beat_marks())
    }

    /// Wie [`Self::chords`], aber ungeglättet (rohes Ergebnis pro Schlag).
    pub fn chords_per_beat(&self) -> ChordTimeline {
        ChordTimeline::per_beat(&self.sounding(), &self.beat_marks())
    }

    fn beat_marks(&self) -> Vec<BeatMark> {
        self.beats
            .iter()
            .map(|b| BeatMark {
                time: b.time_s,
                beat: b.beat,
                per_bar: b.per_bar,
            })
            .collect()
    }

    /// Alle Noten außer Schlagzeug, für die Akkorderkennung.
    fn sounding(&self) -> Vec<Sounding> {
        self.notes
            .iter()
            .filter(|n| n.channel != DRUM_CHANNEL)
            .map(|n| Sounding {
                midi: n.midi,
                start: n.start_s,
                end: n.end_s(),
            })
            .collect()
    }

    /// Ein leerer Song (z. B. wenn eine Datei nicht lesbar ist).
    pub fn empty() -> Song {
        Song {
            info: SongInfo::default(),
            voices: Vec::new(),
            notes: Vec::new(),
            controls: Vec::new(),
            beats: Vec::new(),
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
                voice: 0,
                channel: 0,
            })
            .collect();
        let duration_s = notes.iter().map(Note::end_s).fold(0.0, f64::max);
        Song {
            info: SongInfo::default(),
            voices: vec![Voice {
                track: 0,
                channel: 0,
                name: "Klick".into(),
                program: Some(WOODBLOCK),
                note_count: notes.len(),
                mean_pitch: 80.0,
            }],
            beats: Beat::regular(1.0, 4, duration_s),
            duration_s,
            notes,
            controls: vec![ControlEvent {
                time_s: 0.0,
                channel: 0,
                kind: ControlKind::Program(WOODBLOCK),
            }],
        }
    }

    /// Lesbare Übersicht der Stimmen, z. B. fürs Log.
    pub fn voice_summary(&self) -> String {
        let mut out = format!(
            "{} Stimme(n), {} Noten, {:.1} s\n",
            self.voices.len(),
            self.notes.len(),
            self.duration_s
        );
        for (i, v) in self.voices.iter().enumerate() {
            let program = v.program.map_or("–".to_string(), |p| p.to_string());
            out.push_str(&format!(
                "  [{i}] {}: {} Noten, Spur {}, Kanal {}, Programm {program}, Mittel {:.1}\n",
                v.name,
                v.note_count,
                v.track,
                v.channel + 1,
                v.mean_pitch,
            ));
        }
        out
    }
}

/// Was für den Namen einer Stimme zählt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceLabel<'a> {
    pub track_name: Option<&'a str>,
    /// Wie viele Stimmen die Spur dieser Stimme hat.
    pub voices_in_track: usize,
    pub channel: u8,
    pub program: Option<u8>,
}

/// Namen für alle Stimmen eines Songs, in derselben Reihenfolge:
/// 1. Spurname, aber nur, wenn die Spur genau eine Stimme hat (sonst passt er auf keine allein;
///    in Format 0 ist er meist der Songtitel).
/// 2. Schlagzeug (Kanal 10) heißt „Schlagzeug“, sonst der deutsche GM-Name des Programms.
/// 3. Sonst „Stimme N“ (N = Position ab 1).
///
/// Doppelte Namen werden durchnummeriert: „Klavier“, „Klavier 2“.
pub fn name_voices(labels: &[VoiceLabel]) -> Vec<String> {
    let base: Vec<String> = labels
        .iter()
        .enumerate()
        .map(|(i, l)| match (l.track_name, l.voices_in_track) {
            (Some(name), 1) => name.to_owned(),
            _ if l.channel == DRUM_CHANNEL => "Schlagzeug".to_owned(),
            _ => match l.program {
                Some(p) => gm::instrument_name(p).to_owned(),
                None => format!("Stimme {}", i + 1),
            },
        })
        .collect();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    base.iter()
        .map(|name| {
            let n = seen.entry(name.as_str()).or_insert(0);
            *n += 1;
            if *n == 1 {
                name.clone()
            } else {
                format!("{name} {n}")
            }
        })
        .collect()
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

    /// Mikrosekunden pro Viertel an Tick 0 (SMPTE: Standardwert).
    pub fn us_per_beat_at_start(&self) -> u32 {
        match &self.kind {
            TempoKind::Metrical { segments, .. } => segments[0].us_per_beat,
            TempoKind::Timecode { .. } => DEFAULT_US_PER_BEAT,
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

/// Taktart ab einem Tick: Zähler und Nenner als Zweierpotenz (wie in MIDI: 2 = Viertel).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Meter {
    pub tick: u64,
    pub numerator: u8,
    pub denominator_pow: u8,
}

impl Meter {
    /// Schlaglänge in Ticks und Schläge pro Takt. Schlag = Nenner; zusammengesetzte Takte
    /// (6/8, 9/8, 12/8, …) zählen in punktierten Schlägen (drei Nenner-Einheiten).
    fn beat(&self, ticks_per_quarter: u16) -> (u64, u32) {
        let unit = (u64::from(ticks_per_quarter) * 4) >> self.denominator_pow.min(6);
        let numerator = u32::from(self.numerator.max(1));
        if self.denominator_pow >= 3 && numerator > 3 && numerator.is_multiple_of(3) {
            (unit * 3, numerator / 3)
        } else {
            (unit, numerator)
        }
    }
}

/// Alle Time-Signature-Events der Datei, nach Tick sortiert (stabil).
fn meters_of(smf: &Smf) -> Vec<Meter> {
    let mut meters = Vec::new();
    for events in &smf.tracks {
        let mut tick = 0u64;
        for event in events {
            tick += u64::from(event.delta.as_int());
            if let TrackEventKind::Meta(MetaMessage::TimeSignature(numerator, pow, _, _)) =
                event.kind
            {
                meters.push(Meter {
                    tick,
                    numerator,
                    denominator_pow: pow,
                });
            }
        }
    }
    meters.sort_by_key(|m| m.tick);
    meters
}

/// Schlagraster über die Tempo-Map, bis zur ersten Schlaggrenze ≥ `duration_s`. Ohne Taktart
/// gilt 4/4. Eine neue Taktart beginnt an ihrem Tick einen neuen Takt; ein angebrochener
/// Schlag davor endet dort.
pub fn beat_grid(
    tempo: &TempoMap,
    ticks_per_quarter: u16,
    meters: &[Meter],
    duration_s: f64,
) -> Vec<Beat> {
    if duration_s <= 0.0 {
        return Vec::new();
    }
    let mut segments = vec![Meter {
        tick: 0,
        numerator: 4,
        denominator_pow: 2,
    }];
    for &m in meters {
        match segments.last_mut() {
            Some(last) if last.tick == m.tick => *last = m, // am selben Tick gewinnt das letzte
            _ => segments.push(m),
        }
    }
    let mut beats = Vec::new();
    let mut bar = 0;
    for (i, meter) in segments.iter().enumerate() {
        let (step, per_bar) = meter.beat(ticks_per_quarter.max(1));
        let until = segments.get(i + 1).map(|m| m.tick);
        let mut tick = meter.tick;
        let mut beat = 0;
        while until.is_none_or(|u| tick < u) {
            if beat % per_bar == 0 {
                bar += 1;
            }
            let time_s = tempo.seconds(tick);
            beats.push(Beat {
                time_s,
                bar,
                beat: beat % per_bar + 1,
                per_bar,
            });
            if time_s >= duration_s {
                return beats;
            }
            beat += 1;
            tick += step.max(1);
        }
    }
    beats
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
    const TEST_FORMAT0_MID: &str =
        concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test-format0.mid");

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

    fn label(
        track_name: Option<&str>,
        voices_in_track: usize,
        channel: u8,
        program: Option<u8>,
    ) -> VoiceLabel<'_> {
        VoiceLabel {
            track_name,
            voices_in_track,
            channel,
            program,
        }
    }

    #[test]
    fn voice_names() {
        let names = name_voices(&[
            label(Some("Melodie"), 1, 0, Some(40)), // Spurname gewinnt
            label(Some("Song"), 2, 0, Some(0)),     // Spur mit zwei Stimmen: Instrument
            label(Some("Song"), 2, 9, Some(0)),     // Schlagzeug, nicht „Flügel“
            label(None, 1, 1, Some(0)),             // zweiter Flügel: nummeriert
            label(None, 1, 2, None),                // nichts bekannt
            label(Some("Drums"), 1, 9, None),       // eigene Spur: Spurname
            label(None, 1, 9, None),                // zweites Schlagzeug
        ]);
        assert_eq!(
            names,
            vec![
                "Melodie",
                "Akustischer Flügel",
                "Schlagzeug",
                "Akustischer Flügel 2",
                "Stimme 5",
                "Drums",
                "Schlagzeug 2",
            ]
        );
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
        assert_eq!(song.beats.len(), 9, "ein Schlag pro Sekunde bis 8 s");
    }

    /// Schlagraster von test.mid (4/4 ohne Taktangabe): 120 BPM bis 4 s, dann 60 BPM.
    #[test]
    fn beats_follow_the_tempo_map() {
        let song = Song::load(TEST_MID).expect("test.mid lesbar");
        let times: Vec<f64> = song.beats.iter().map(|b| b.time_s).collect();
        // 8 Schläge à 0,5 s, danach 1 s pro Schlag bis 24 s.
        let mut expected: Vec<f64> = (0..8).map(|i| f64::from(i) * 0.5).collect();
        expected.extend((4..=24).map(f64::from));
        assert_eq!(times.len(), expected.len());
        assert!(
            times.iter().zip(&expected).all(|(a, b)| close(*a, *b)),
            "{times:?}"
        );
        let bb = |i: usize| (song.beats[i].bar, song.beats[i].beat);
        assert_eq!(bb(0), (1, 1));
        assert_eq!(bb(3), (1, 4));
        assert_eq!(bb(4), (2, 1));
        assert_eq!(bb(8), (3, 1)); // 4,0 s
        assert_eq!(bb(20), (6, 1)); // 16,0 s
    }

    /// Taktarten: Nenner zählt (3/4, 2/2), 6/8 in punktierten Vierteln, Wechsel beginnt einen Takt.
    #[test]
    fn beats_follow_the_meter() {
        let tempo = TempoMap::metrical(480, &[]); // 120 BPM: Viertel = 0,5 s
        let meter = |tick, numerator, denominator_pow| Meter {
            tick,
            numerator,
            denominator_pow,
        };
        let grid = |meters: &[Meter], dur| -> Vec<(f64, u32, u32)> {
            beat_grid(&tempo, 480, meters, dur)
                .iter()
                .map(|b| (b.time_s, b.bar, b.beat))
                .collect()
        };
        assert_eq!(
            grid(&[meter(0, 3, 2)], 2.0),
            [
                (0.0, 1, 1),
                (0.5, 1, 2),
                (1.0, 1, 3),
                (1.5, 2, 1),
                (2.0, 2, 2)
            ]
        );
        assert_eq!(
            grid(&[meter(0, 2, 1)], 2.0),
            [(0.0, 1, 1), (1.0, 1, 2), (2.0, 2, 1)]
        );
        assert_eq!(
            grid(&[meter(0, 6, 3)], 1.5),
            [(0.0, 1, 1), (0.75, 1, 2), (1.5, 2, 1)]
        );
        // 3/4 für einen Takt, dann 2/4 ab Tick 1440 (1,5 s).
        assert_eq!(
            grid(&[meter(0, 3, 2), meter(1440, 2, 2)], 2.5),
            [
                (0.0, 1, 1),
                (0.5, 1, 2),
                (1.0, 1, 3),
                (1.5, 2, 1),
                (2.0, 2, 2),
                (2.5, 3, 1)
            ]
        );
        assert!(grid(&[], 0.0).is_empty());
    }

    /// Die Akkordfolge am Ende von test.mid, exakt; davor klingen nie drei Tonklassen.
    #[test]
    fn chords_of_test_mid() {
        let song = Song::load(TEST_MID).expect("test.mid lesbar");
        let chords = song.chords();
        let spans: Vec<(f64, f64, &str)> = chords
            .spans
            .iter()
            .map(|s| (s.start, s.end, &*s.name))
            .collect();
        assert_eq!(
            spans,
            [
                (16.0, 18.0, "C"),
                (18.0, 20.0, "Am"),
                (20.0, 22.0, "F"),
                (22.0, 24.0, "G7")
            ]
        );
    }

    /// Schlagzeug zählt nicht mit: C und E plus ein „G“ auf Kanal 10 sind kein C-Dur.
    #[test]
    fn drums_do_not_count_for_chords() {
        let note = |midi, channel| Note {
            midi,
            start_s: 0.0,
            duration_s: 1.0,
            velocity: 100,
            voice: 0,
            channel,
        };
        let mut song = Song::empty();
        song.notes = vec![note(48, 0), note(52, 0), note(55, DRUM_CHANNEL)];
        song.duration_s = 1.0;
        song.beats = Beat::regular(0.5, 4, 1.0);
        assert!(song.chords().spans.is_empty());
        song.notes[2].channel = 1;
        assert_eq!(&*song.chords().spans[0].name, "C");
    }
}
