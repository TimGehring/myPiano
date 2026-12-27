//! Tonart: aus dem Key-Signature-Meta der MIDI-Datei (auch Wechsel im Song) oder, ohne Angabe,
//! aus den Tonklassen geschätzt (Krumhansl-Schmuckler). Die Tonart bestimmt die Schreibweise
//! der Notennamen und Akkorde (Kreuz oder b). Reines Rust. Begründung:
//! [[0020-tonart-und-schreibweise]].

use super::NoteNaming;

/// Schreibweise der fünf schwarzen Tasten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Spelling {
    /// C-Dur/a-Moll oder unbekannt: die bisherige Tabelle (C#, Es, F#, As, B).
    #[default]
    Neutral,
    /// Kreuz-Tonarten: C#, D#, F#, G#, A#.
    Sharp,
    /// b-Tonarten: Des, Es, Ges, As, B (H bleibt H).
    Flat,
}

/// Grundtöne von Kreuz-Tonarten in deutscher Tradition (nur für Tonartnamen).
const GERMAN_SHARP_KEY_NAMES: [&str; 12] = [
    "C", "Cis", "D", "Dis", "E", "F", "Fis", "G", "Gis", "A", "Ais", "H",
];

impl Spelling {
    /// Name einer Tonklasse (`pc` modulo 12) in dieser Schreibweise.
    pub fn pitch_class_name(self, naming: NoteNaming, pc: u8) -> &'static str {
        naming.table(self)[usize::from(pc % 12)]
    }

    /// Name einer MIDI-Note ohne Oktave.
    pub fn note_name(self, naming: NoteNaming, midi: u8) -> &'static str {
        self.pitch_class_name(naming, midi % 12)
    }
}

/// Eine Tonart als Vorzeichen (wie im MIDI-Meta: −7 = 7 b … +7 = 7 Kreuze) und Tongeschlecht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub fifths: i8,
    pub minor: bool,
}

impl Key {
    /// Aus dem Key-Signature-Meta (`sf`, `mi`); Werte außerhalb ±7 werden geklemmt.
    pub fn from_signature(sf: i8, minor: bool) -> Key {
        Key {
            fifths: sf.clamp(-7, 7),
            minor,
        }
    }

    /// Aus Grundton (Tonklasse) und Tongeschlecht, mit den wenigsten Vorzeichen (bei sechs:
    /// Kreuze, also Fis-Dur und dis-Moll).
    pub fn from_tonic(tonic: u8, minor: bool) -> Key {
        let major_tonic = if minor { (tonic + 3) % 12 } else { tonic % 12 };
        // Jede Quinte aufwärts ein Kreuz: Tonklasse × 7 (mod 12) = Quinten über C.
        let fifths = (i16::from(major_tonic) * 7).rem_euclid(12) as i8;
        Key {
            fifths: if fifths > 6 { fifths - 12 } else { fifths },
            minor,
        }
    }

    /// Grundton als Tonklasse 0–11.
    pub fn tonic(self) -> u8 {
        let major = (i16::from(self.fifths) * 7).rem_euclid(12) as u8;
        if self.minor { (major + 9) % 12 } else { major }
    }

    pub fn spelling(self) -> Spelling {
        match self.fifths {
            0 => Spelling::Neutral,
            f if f > 0 => Spelling::Sharp,
            _ => Spelling::Flat,
        }
    }

    /// Anzeigename. Deutsch in deutscher Tradition, z. B. `Es-Dur`, `c-Moll`, `Fis-Dur`,
    /// `cis-Moll`, `b-Moll`; englisch `Eb major`, `C minor`, `F# major`, `C# minor`,
    /// `Bb minor`. Nur für die Tonart selbst; Noten und Akkorde behalten ihre Schreibweise
    /// ([`Spelling`]: `F#`, nicht `Fis`).
    pub fn name(self, naming: NoteNaming) -> String {
        let tonic = match (self.fifths, self.minor, naming) {
            // Ces-Dur: der einzige Grundton, den die Tabellen nicht kennen (H bleibt H).
            (-7, false, NoteNaming::German) => "Ces",
            (-7, false, NoteNaming::English) => "Cb",
            (f, _, NoteNaming::German) if f > 0 => {
                GERMAN_SHARP_KEY_NAMES[usize::from(self.tonic())]
            }
            _ => self.spelling().pitch_class_name(naming, self.tonic()),
        };
        match (naming, self.minor) {
            (NoteNaming::German, true) => format!("{}-Moll", tonic.to_lowercase()),
            (NoteNaming::German, false) => format!("{tonic}-Dur"),
            (NoteNaming::English, true) => format!("{tonic} minor"),
            (NoteNaming::English, false) => format!("{tonic} major"),
        }
    }
}

/// Krumhansl-Kessler-Profile (Dur, Moll), ab dem Grundton.
const MAJOR_PROFILE: [f64; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];
const MINOR_PROFILE: [f64; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

/// Krumhansl-Schmuckler: Die Tonart, deren Profil am besten mit der Verteilung der Tonklassen
/// korreliert (`weights[pc]` = Klingdauer). `None` ohne Noten oder bei gleichverteilten Tönen.
/// Gleichstand: Dur vor Moll, dann tieferer Grundton.
pub fn estimate(weights: &[f64; 12]) -> Option<Key> {
    let mut best: Option<(f64, Key)> = None;
    for minor in [false, true] {
        let profile = if minor {
            &MINOR_PROFILE
        } else {
            &MAJOR_PROFILE
        };
        for tonic in 0..12u8 {
            let rotated: [f64; 12] =
                std::array::from_fn(|pc| profile[(pc + 12 - usize::from(tonic)) % 12]);
            let r = correlation(weights, &rotated)?;
            if best.is_none_or(|(b, _)| r > b + 1e-12) {
                best = Some((r, Key::from_tonic(tonic, minor)));
            }
        }
    }
    best.map(|(_, key)| key)
}

/// Pearson-Korrelation; `None`, wenn eine Seite konstant ist.
fn correlation(a: &[f64; 12], b: &[f64; 12]) -> Option<f64> {
    let mean = |x: &[f64; 12]| x.iter().sum::<f64>() / 12.0;
    let (ma, mb) = (mean(a), mean(b));
    let (mut num, mut da, mut db) = (0.0, 0.0, 0.0);
    for i in 0..12 {
        let (x, y) = (a[i] - ma, b[i] - mb);
        num += x * y;
        da += x * x;
        db += y * y;
    }
    (da > 1e-12 && db > 1e-12).then(|| num / (da * db).sqrt())
}

/// Woher die Tonart kommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeySource {
    /// Weder Angabe noch Noten: keine Tonart, neutrale Schreibweise.
    #[default]
    Unknown,
    /// Key-Signature-Meta der Datei.
    File,
    /// Aus den Tonklassen geschätzt (eine Tonart für den ganzen Song).
    Estimated,
}

/// Tonart über die Zeit: sortierte Wechsel in Song-Sekunden. Der erste gilt ab Songanfang,
/// auch wenn er später steht.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct KeyMap {
    pub changes: Vec<(f64, Key)>,
    pub source: KeySource,
}

impl KeyMap {
    /// Aus den Meta-Angaben `(Zeit, Tonart)`, beliebig sortiert. Gleiche Zeit: die letzte gilt
    /// (wie bei der Taktart); gleiche Nachbarn werden eins. Leer → [`KeySource::Unknown`].
    pub fn from_signatures(mut signatures: Vec<(f64, Key)>) -> KeyMap {
        signatures.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut changes: Vec<(f64, Key)> = Vec::new();
        for (time, key) in signatures {
            match changes.last_mut() {
                Some(last) if last.0 == time => last.1 = key,
                _ => changes.push((time, key)),
            }
        }
        changes.dedup_by(|b, a| a.1 == b.1);
        let source = if changes.is_empty() {
            KeySource::Unknown
        } else {
            KeySource::File
        };
        KeyMap { changes, source }
    }

    /// Geschätzt aus der Klingdauer pro Tonklasse.
    pub fn estimated(weights: &[f64; 12]) -> KeyMap {
        match estimate(weights) {
            Some(key) => KeyMap {
                changes: vec![(0.0, key)],
                source: KeySource::Estimated,
            },
            None => KeyMap::default(),
        }
    }

    pub fn is_estimated(&self) -> bool {
        self.source == KeySource::Estimated
    }

    /// Tonart an `t` (vor dem ersten Wechsel: der erste), `None` ohne Tonart.
    pub fn at(&self, t: f64) -> Option<Key> {
        let i = self.changes.partition_point(|c| c.0 <= t);
        self.changes.get(i.saturating_sub(1)).map(|c| c.1)
    }

    /// Tonart am Songanfang (für die Infozeile).
    pub fn first(&self) -> Option<Key> {
        self.changes.first().map(|c| c.1)
    }

    /// Schreibweise an `t`.
    pub fn spelling_at(&self, t: f64) -> Spelling {
        self.at(t).map_or(Spelling::Neutral, Key::spelling)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use NoteNaming::{English, German};

    #[test]
    fn spellings_follow_the_key() {
        let black = [1, 3, 6, 8, 10];
        let names = |s: Spelling| black.map(|pc| s.pitch_class_name(German, pc));
        assert_eq!(names(Spelling::Neutral), ["C#", "Es", "F#", "As", "B"]);
        assert_eq!(names(Spelling::Sharp), ["C#", "D#", "F#", "G#", "A#"]);
        assert_eq!(names(Spelling::Flat), ["Des", "Es", "Ges", "As", "B"]);
        for s in [Spelling::Neutral, Spelling::Sharp, Spelling::Flat] {
            assert_eq!(s.note_name(German, 71), "H", "H bleibt H");
            assert_eq!(s.note_name(German, 60), "C");
        }
    }

    #[test]
    fn keys_from_signatures() {
        let k = |sf, mi| Key::from_signature(sf, mi);
        assert_eq!(k(0, false).name(German), "C-Dur");
        assert_eq!(k(0, true).name(German), "a-Moll");
        assert_eq!(k(-3, false).name(German), "Es-Dur");
        assert_eq!(k(-3, true).name(German), "c-Moll");
        assert_eq!(k(-4, false).name(German), "As-Dur");
        assert_eq!(k(-6, false).name(German), "Ges-Dur");
        assert_eq!(k(-7, false).name(German), "Ces-Dur");
        assert_eq!(k(-1, false).name(German), "F-Dur");
        assert_eq!(k(-2, true).name(German), "g-Moll");
        assert_eq!(k(2, true).name(German), "h-Moll");
        assert_eq!(k(6, false).name(German), "Fis-Dur");
        assert_eq!(k(4, true).name(German), "cis-Moll");
        assert_eq!(k(7, false).name(German), "Cis-Dur");
        assert_eq!(k(-6, true).name(German), "es-Moll");
        assert_eq!(k(-7, true).name(German), "as-Moll");
        assert_eq!(k(7, true).name(German), "ais-Moll");
        assert_eq!(k(6, true).name(German), "dis-Moll");
        assert_eq!(k(9, false), k(7, false), "geklemmt");
        assert_eq!(k(0, true).spelling(), Spelling::Neutral);
        assert_eq!(k(1, false).spelling(), Spelling::Sharp);
        assert_eq!(k(-1, true).spelling(), Spelling::Flat);
    }

    #[test]
    fn tonic_and_fifths_round_trip() {
        for minor in [false, true] {
            for tonic in 0..12 {
                let key = Key::from_tonic(tonic, minor);
                assert_eq!(key.tonic(), tonic);
                assert!((-5..=6).contains(&key.fifths), "{key:?}");
            }
        }
        assert_eq!(Key::from_tonic(1, false).name(German), "Des-Dur");
        assert_eq!(Key::from_tonic(6, false).name(German), "Fis-Dur");
        assert_eq!(Key::from_tonic(3, true).name(German), "dis-Moll");
        assert_eq!(Key::from_tonic(10, true).name(German), "b-Moll");
    }

    /// Alle 24 Tonarten (Grundton mit den wenigsten Vorzeichen) in deutscher Tradition; Noten
    /// derselben Tonart behalten ihre Schreibweise mit # bzw. b.
    #[test]
    fn all_24_key_names_are_german() {
        let major = [
            "C-Dur", "Des-Dur", "D-Dur", "Es-Dur", "E-Dur", "F-Dur", "Fis-Dur", "G-Dur", "As-Dur",
            "A-Dur", "B-Dur", "H-Dur",
        ];
        let minor = [
            "c-Moll", "cis-Moll", "d-Moll", "es-Moll", "e-Moll", "f-Moll", "fis-Moll", "g-Moll",
            "gis-Moll", "a-Moll", "b-Moll", "h-Moll",
        ];
        for tonic in 0..12u8 {
            assert_eq!(
                Key::from_tonic(tonic, false).name(German),
                major[usize::from(tonic)]
            );
            // es-Moll hat 6 b, dis-Moll 6 Kreuze: bei Gleichstand gelten Kreuze.
            let m = Key::from_tonic(tonic, true).name(German);
            let want = if tonic == 3 {
                "dis-Moll"
            } else {
                minor[usize::from(tonic)]
            };
            assert_eq!(m, want);
        }
        // Die Noten bleiben bei # bzw. b.
        assert_eq!(
            Key::from_signature(6, false)
                .spelling()
                .note_name(German, 66),
            "F#"
        );
        assert_eq!(
            Key::from_signature(-3, false)
                .spelling()
                .note_name(German, 63),
            "Es"
        );
    }

    /// Alle 30 Vorzeichen-Tonarten (−7 … +7, Dur und Moll) in beiden Systemen. Englisch: Grundton
    /// groß, `#`/`b` wie bei den Noten, H heißt B.
    #[test]
    fn all_30_key_names_in_both_namings() {
        let german_major = [
            "Ces-Dur", "Ges-Dur", "Des-Dur", "As-Dur", "Es-Dur", "B-Dur", "F-Dur", "C-Dur",
            "G-Dur", "D-Dur", "A-Dur", "E-Dur", "H-Dur", "Fis-Dur", "Cis-Dur",
        ];
        let german_minor = [
            "as-Moll", "es-Moll", "b-Moll", "f-Moll", "c-Moll", "g-Moll", "d-Moll", "a-Moll",
            "e-Moll", "h-Moll", "fis-Moll", "cis-Moll", "gis-Moll", "dis-Moll", "ais-Moll",
        ];
        let english_major = [
            "Cb major", "Gb major", "Db major", "Ab major", "Eb major", "Bb major", "F major",
            "C major", "G major", "D major", "A major", "E major", "B major", "F# major",
            "C# major",
        ];
        let english_minor = [
            "Ab minor", "Eb minor", "Bb minor", "F minor", "C minor", "G minor", "D minor",
            "A minor", "E minor", "B minor", "F# minor", "C# minor", "G# minor", "D# minor",
            "A# minor",
        ];
        for (i, sf) in (-7..=7i8).enumerate() {
            let major = Key::from_signature(sf, false);
            let minor = Key::from_signature(sf, true);
            assert_eq!(major.name(German), german_major[i]);
            assert_eq!(minor.name(German), german_minor[i]);
            assert_eq!(major.name(English), english_major[i]);
            assert_eq!(minor.name(English), english_minor[i]);
        }
    }

    /// Tonleiter-Gewichte (Grundton und Quinte betont) ergeben die Tonart.
    #[test]
    fn estimation_finds_major_and_minor() {
        let scale = |tonic: u8, steps: [u8; 7]| {
            let mut w = [0.0; 12];
            for (i, s) in steps.iter().enumerate() {
                w[usize::from((tonic + s) % 12)] += match i {
                    0 => 3.0,
                    4 => 2.0,
                    2 => 1.5,
                    _ => 1.0,
                };
            }
            w
        };
        const MAJOR: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
        const MINOR: [u8; 7] = [0, 2, 3, 5, 7, 8, 11]; // harmonisch
        assert_eq!(
            estimate(&scale(3, MAJOR)),
            Some(Key::from_signature(-3, false))
        );
        assert_eq!(
            estimate(&scale(0, MAJOR)),
            Some(Key::from_signature(0, false))
        );
        assert_eq!(
            estimate(&scale(7, MAJOR)),
            Some(Key::from_signature(1, false))
        );
        assert_eq!(
            estimate(&scale(9, MINOR)),
            Some(Key::from_signature(0, true))
        );
        assert_eq!(
            estimate(&scale(0, MINOR)),
            Some(Key::from_signature(-3, true))
        );
        assert_eq!(estimate(&[0.0; 12]), None);
        assert_eq!(estimate(&[1.0; 12]), None);
    }

    #[test]
    fn key_map_with_changes() {
        let es = Key::from_signature(-3, false);
        let a = Key::from_signature(3, false);
        let map = KeyMap::from_signatures(vec![
            (10.0, a),
            (2.0, Key::from_signature(0, false)),
            (2.0, es), // gleiche Zeit: die letzte gilt
            (12.0, a), // gleiche Nachbarn werden eins
        ]);
        assert_eq!(map.changes, vec![(2.0, es), (10.0, a)]);
        assert_eq!(map.source, KeySource::File);
        assert_eq!(map.at(0.0), Some(es), "der erste gilt ab Songanfang");
        assert_eq!(map.at(9.99), Some(es));
        assert_eq!(map.at(10.0), Some(a));
        assert_eq!(map.spelling_at(5.0), Spelling::Flat);
        assert_eq!(map.spelling_at(11.0), Spelling::Sharp);
        let none = KeyMap::from_signatures(Vec::new());
        assert_eq!(none.source, KeySource::Unknown);
        assert_eq!(none.spelling_at(3.0), Spelling::Neutral);
        assert_eq!(none.first(), None);
    }
}
