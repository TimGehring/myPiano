//! Stimmen: eine pro MIDI-Kanal und Spur, und ihre Namen.

use super::*;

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
    /// Hand, wenn die Stimme eine Hand einer Klavierstimme ist (siehe [`crate::hands`]).
    pub hand: Option<Hand>,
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
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_test(index: usize, channel: u8, note_count: usize) -> Voice {
        Voice {
            track: index,
            channel,
            name: format!("Stimme {}", index + 1),
            program: None,
            note_count,
            mean_pitch: 60.0,
            hand: None,
        }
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
