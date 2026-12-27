//! Musiktheorie: Notennamen und Akkorderkennung. Reines Rust, ohne Rune und Audio.
//!
//! Eine Namenstabelle für Tasten, Notenbalken und Akkorde (siehe [[0007-akkorderkennung]]):
//! deutsch (H statt B, B = Bb) oder englisch ([`NoteNaming`]), Kreuz bei C# und F#, sonst b.
//! Mit bekannter Tonart gilt deren Schreibweise ([`key::Spelling`], [[0020-tonart-und-schreibweise]]).

pub mod chords;
pub mod key;

use key::Spelling;

/// Name pro Tonklasse (0 = C): die übliche deutsche Schreibweise ohne Tonart.
pub const PITCH_CLASS_NAMES: [&str; 12] = [
    "C", "C#", "D", "Es", "E", "F", "F#", "G", "As", "A", "B", "H",
];
const GERMAN_SHARP: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "H",
];
const GERMAN_FLAT: [&str; 12] = [
    "C", "Des", "D", "Es", "E", "F", "Ges", "G", "As", "A", "B", "H",
];
const ENGLISH_NEUTRAL: [&str; 12] = [
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];
const ENGLISH_SHARP: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
const ENGLISH_FLAT: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B",
];

/// Notennamen-System: deutsch (H, B = Bb, Es, As) oder englisch (B, Bb, Eb, Ab). Vorzeichen in
/// beiden als ASCII (`#`, `b`), siehe [[0026-zwei-sprachen-texttabelle]].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NoteNaming {
    #[default]
    German,
    English,
}

impl NoteNaming {
    /// Namenstabelle für eine Schreibweise (0 = C).
    pub fn table(self, spelling: Spelling) -> &'static [&'static str; 12] {
        match (self, spelling) {
            (NoteNaming::German, Spelling::Neutral) => &PITCH_CLASS_NAMES,
            (NoteNaming::German, Spelling::Sharp) => &GERMAN_SHARP,
            (NoteNaming::German, Spelling::Flat) => &GERMAN_FLAT,
            (NoteNaming::English, Spelling::Neutral) => &ENGLISH_NEUTRAL,
            (NoteNaming::English, Spelling::Sharp) => &ENGLISH_SHARP,
            (NoteNaming::English, Spelling::Flat) => &ENGLISH_FLAT,
        }
    }

    /// Name einer Tonklasse (`pc` modulo 12) ohne Tonart.
    pub fn pitch_class_name(self, pc: u8) -> &'static str {
        Spelling::Neutral.pitch_class_name(self, pc)
    }

    /// Name einer MIDI-Note ohne Oktave und ohne Tonart, z. B. `Es` bzw. `Eb` für MIDI 63.
    pub fn note_name(self, midi: u8) -> &'static str {
        self.pitch_class_name(pitch_class(midi))
    }

    /// Name mit Oktave (wissenschaftliche Zählung), z. B. `C4` für MIDI 60.
    pub fn note_label(self, midi: u8) -> String {
        format!("{}{}", self.note_name(midi), i32::from(midi) / 12 - 1)
    }
}

/// Tonklasse 0–11 einer MIDI-Note.
pub fn pitch_class(midi: u8) -> u8 {
    midi % 12
}

#[cfg(test)]
mod tests {
    use super::*;
    use NoteNaming::{English, German};

    #[test]
    fn one_table_with_german_names() {
        let names: Vec<_> = (60..72).map(|m| German.note_name(m)).collect();
        assert_eq!(
            names,
            [
                "C", "C#", "D", "Es", "E", "F", "F#", "G", "As", "A", "B", "H"
            ]
        );
    }

    #[test]
    fn english_names_use_b_for_h_and_bb_for_b() {
        let names: Vec<_> = (60..72).map(|m| English.note_name(m)).collect();
        assert_eq!(
            names,
            [
                "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"
            ]
        );
    }

    #[test]
    fn labels_with_octave() {
        assert_eq!(German.note_label(60), "C4");
        assert_eq!(German.note_label(71), "H4");
        assert_eq!(German.note_label(70), "B4");
        assert_eq!(German.note_label(21), "A0");
        assert_eq!(German.note_label(108), "C8");
        assert_eq!(English.note_label(71), "B4");
        assert_eq!(English.note_label(70), "Bb4");
        assert_eq!(English.note_label(60), "C4");
    }

    /// Alle 12 Tonklassen × 3 Schreibweisen × 2 Systeme. Die Falle: deutsches B ist englisches
    /// Bb, deutsches H ist englisches B. Sonst unterscheiden sich nur die b-Namen (Es/Eb).
    #[test]
    fn all_tables_side_by_side() {
        let all = |n: NoteNaming, s: Spelling| (0..12).map(move |pc| s.pitch_class_name(n, pc));
        let joined = |n, s| all(n, s).collect::<Vec<_>>().join(" ");
        assert_eq!(
            joined(German, Spelling::Neutral),
            "C C# D Es E F F# G As A B H"
        );
        assert_eq!(
            joined(German, Spelling::Sharp),
            "C C# D D# E F F# G G# A A# H"
        );
        assert_eq!(
            joined(German, Spelling::Flat),
            "C Des D Es E F Ges G As A B H"
        );
        assert_eq!(
            joined(English, Spelling::Neutral),
            "C C# D Eb E F F# G Ab A Bb B"
        );
        assert_eq!(
            joined(English, Spelling::Sharp),
            "C C# D D# E F F# G G# A A# B"
        );
        assert_eq!(
            joined(English, Spelling::Flat),
            "C Db D Eb E F Gb G Ab A Bb B"
        );
        for s in [Spelling::Neutral, Spelling::Sharp, Spelling::Flat] {
            assert_eq!(s.pitch_class_name(German, 11), "H");
            assert_eq!(s.pitch_class_name(English, 11), "B");
            assert_ne!(
                s.pitch_class_name(English, 10),
                "B",
                "englisch ist B die Taste H"
            );
            // Nur ASCII-Vorzeichen (keine ♯/♭, die den Schriften fehlen).
            for n in [German, English] {
                assert!(all(n, s).all(|name| name.is_ascii()));
            }
        }
    }
}
