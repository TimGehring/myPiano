//! Musiktheorie: Notennamen und Akkorderkennung. Reines Rust, ohne Rune und Audio.
//!
//! Eine einzige Namenstabelle für Tasten, Notenbalken und Akkorde (siehe
//! [[0007-akkorderkennung]]): deutsch (H statt B, B = Bb), Kreuz bei C# und F#, sonst b.
//! Mit bekannter Tonart gilt deren Schreibweise ([`key::Spelling`], [[0020-tonart-und-schreibweise]]).

pub mod chords;
pub mod key;

/// Name pro Tonklasse (0 = C): die übliche Schreibweise ohne Tonart.
pub const PITCH_CLASS_NAMES: [&str; 12] = [
    "C", "C#", "D", "Es", "E", "F", "F#", "G", "As", "A", "B", "H",
];

/// Tonklasse 0–11 einer MIDI-Note.
pub fn pitch_class(midi: u8) -> u8 {
    midi % 12
}

/// Name einer Tonklasse (`pc` wird modulo 12 genommen).
pub fn pitch_class_name(pc: u8) -> &'static str {
    PITCH_CLASS_NAMES[usize::from(pc % 12)]
}

/// Name einer MIDI-Note ohne Oktave, z. B. `Es` für MIDI 63.
pub fn note_name(midi: u8) -> &'static str {
    pitch_class_name(pitch_class(midi))
}

/// Name mit Oktave (wissenschaftliche Zählung), z. B. `C4` für MIDI 60.
pub fn note_label(midi: u8) -> String {
    format!("{}{}", note_name(midi), i32::from(midi) / 12 - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_table_with_german_names() {
        let names: Vec<_> = (60..72).map(note_name).collect();
        assert_eq!(
            names,
            [
                "C", "C#", "D", "Es", "E", "F", "F#", "G", "As", "A", "B", "H"
            ]
        );
    }

    #[test]
    fn labels_with_octave() {
        assert_eq!(note_label(60), "C4");
        assert_eq!(note_label(71), "H4");
        assert_eq!(note_label(70), "B4");
        assert_eq!(note_label(21), "A0");
        assert_eq!(note_label(108), "C8");
    }
}
