//! Song-Modell und MIDI-Import.
//!
//! Reines Rust ohne Rune und Audio (siehe `docs/architecture.md`). Alle Zeiten sind
//! Song-Sekunden, also bereits über die Tempo-Map umgerechnet. Das Wiedergabetempo
//! (Übe-Geschwindigkeit) wirkt später nur auf die Clock, nie auf diese Daten.
//!
//! Eine Spur wird nach MIDI-Kanal in **Stimmen** geteilt (siehe [[0006-stimmen-spurwahl]]).

pub mod dynamics;
pub mod gm;
pub mod mix;
pub mod pedal;

mod beats;
mod import;
mod pairing;
mod tempo;
mod voices;

pub use beats::*;
use pairing::*;
pub use tempo::*;
pub use voices::*;

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};

use crate::hands::{Hand, HandEdits, Hands};
use crate::lang::Lang;
use crate::theory::NoteNaming;
use crate::theory::chords::{BeatMark, ChordTimeline, Sounding};
use crate::theory::key::KeyMap;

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
    /// Tonart über die Zeit: aus dem Key-Signature-Meta, sonst aus den Noten geschätzt
    /// (siehe [`crate::theory::key`]). Bestimmt die Schreibweise der Noten- und Akkordnamen.
    pub keys: KeyMap,
    /// Die beiden Hand-Stimmen, falls erkannt bzw. gebildet (siehe [`crate::hands`]).
    pub hands: Option<Hands>,
    /// Korrekturen der Händetrennung pro Abschnitt und Note (Schritt 18, siehe
    /// [`crate::hands::HandEdits`]); leer ohne verstellbare Hände.
    pub hand_edits: HandEdits,
    /// Ergebnis der Automatik pro Note der Klavierstimme: (Index in `notes`, Hand), einmal beim
    /// Teilen berechnet. Leer ohne verstellbare Hände.
    pub hand_auto: std::sync::Arc<Vec<(usize, Hand)>>,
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

/// Dauer der Schritte von [`Song::from_bytes_timed`], in Sekunden: MIDI parsen (`midly`),
/// Song bauen (Paarung, Tempo, Stimmen, Schlagraster, Tonart), Hände trennen.
#[derive(Clone, Copy, Debug, Default)]
pub struct ImportTimes {
    pub parse_s: f64,
    pub build_s: f64,
    pub hands_s: f64,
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
    #[cfg(any(test, feature = "test-support"))]
    pub fn load(path: impl AsRef<std::path::Path>) -> Result<Song, LoadError> {
        let bytes = std::fs::read(path).map_err(LoadError::Io)?;
        Song::from_bytes(&bytes)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Song, LoadError> {
        let smf = Smf::parse(bytes).map_err(LoadError::Midi)?;
        Ok(Song::from_smf(&smf))
    }

    /// Wie [`Song::from_bytes`], dazu die Dauer der Schritte (für die Messung beim Öffnen,
    /// `scripts/perf.sh`). Gleiches Ergebnis.
    pub fn from_bytes_timed(bytes: &[u8]) -> Result<(Song, ImportTimes), LoadError> {
        let t0 = std::time::Instant::now();
        let smf = Smf::parse(bytes).map_err(LoadError::Midi)?;
        let t1 = std::time::Instant::now();
        let (mut song, track_names) = Song::from_smf_unsplit(&smf);
        let t2 = std::time::Instant::now();
        song.separate_hands(&track_names);
        let t3 = std::time::Instant::now();
        Ok((
            song,
            ImportTimes {
                parse_s: (t1 - t0).as_secs_f64(),
                build_s: (t2 - t1).as_secs_f64(),
                hands_s: (t3 - t2).as_secs_f64(),
            },
        ))
    }

    /// Akkord-Zeitleiste aus allen Stimmen außer Schlagzeug, unabhängig von der Sichtbarkeit,
    /// ein Fenster pro Schlag, geglättet.
    /// Namen in der Schreibweise der Tonart und im gewählten Notennamen-System.
    pub fn chords(&self, naming: NoteNaming) -> ChordTimeline {
        ChordTimeline::build(&self.sounding(), &self.beat_marks()).spelled(&self.keys, naming)
    }

    /// Wie [`Self::chords`], aber ungeglättet (rohes Ergebnis pro Schlag, deutsche Namen; nur
    /// für Diagnose).
    pub fn chords_per_beat(&self) -> ChordTimeline {
        ChordTimeline::per_beat(&self.sounding(), &self.beat_marks())
            .spelled(&self.keys, NoteNaming::German)
    }

    /// Klingdauer pro Tonklasse (ohne Schlagzeug), für die Schätzung der Tonart.
    pub fn pitch_class_weights(&self) -> [f64; 12] {
        let mut w = [0.0; 12];
        for n in self.notes.iter().filter(|n| n.channel != DRUM_CHANNEL) {
            w[usize::from(n.midi % 12)] += n.duration_s.max(0.0);
        }
        w
    }

    /// Name einer Note in der Schreibweise der Tonart an ihrem Beginn.
    pub fn note_name(&self, note: &Note, naming: NoteNaming) -> &'static str {
        self.keys
            .spelling_at(note.start_s)
            .note_name(naming, note.midi)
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
            keys: KeyMap::default(),
            voices: Vec::new(),
            notes: Vec::new(),
            controls: Vec::new(),
            beats: Vec::new(),
            duration_s: 0.0,
            hands: None,
            hand_edits: HandEdits::default(),
            hand_auto: Default::default(),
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
            keys: KeyMap::default(),
            voices: vec![Voice {
                track: 0,
                channel: 0,
                name: "Click".into(),
                program: Some(WOODBLOCK),
                note_count: notes.len(),
                mean_pitch: 80.0,
                hand: None,
                source: NameSource::default(),
            }],
            hands: None,
            hand_edits: HandEdits::default(),
            hand_auto: Default::default(),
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
            let hand = v
                .hand
                .map_or(String::new(), |h| format!(", Hand {}", h.letter()));
            out.push_str(&format!(
                "  [{i}] {}: {} Noten, Spur {}, Kanal {}, Programm {program}, Mittel {:.1}{hand}\n",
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

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) const TEST_MID: &str =
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/midi/test.mid");
    pub(super) const TEST_FORMAT0_MID: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/midi/test-format0.mid"
    );

    pub(super) fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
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

    /// Die Akkordfolge am Ende von test.mid, exakt; davor klingen nie drei Tonklassen.
    #[test]
    fn chords_of_test_mid() {
        let song = Song::load(TEST_MID).expect("test.mid lesbar");
        let chords = song.chords(NoteNaming::German);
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
        assert!(song.chords(NoteNaming::German).spans.is_empty());
        song.notes[2].channel = 1;
        assert_eq!(&*song.chords(NoteNaming::German).spans[0].name, "C");
    }
}
