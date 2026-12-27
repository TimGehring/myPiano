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
    /// Woraus `name` entsteht; beim Sprachwechsel bildet [`Song::name_voices`] ihn neu.
    pub source: NameSource,
}

/// Was außer Kanal und Programm in den Namen einer Stimme eingeht.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NameSource {
    /// Spurname, nur wenn die Spur genau diese eine Stimme hat (sonst passt er auf keine allein;
    /// in Format 0 ist er meist der Songtitel).
    pub track_name: Option<String>,
    /// Hälfte einer automatisch geteilten Klavierstimme: „Klavier · rechts“. Die linke Hälfte
    /// steht direkt hinter der rechten (siehe [`crate::hands`]).
    pub split: Option<Hand>,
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
            source: NameSource::default(),
        }
    }
}

/// Namen für alle Stimmen eines Songs, in derselben Reihenfolge:
/// 1. Spurname ([`NameSource::track_name`]).
/// 2. Schlagzeug (Kanal 10) heißt „Schlagzeug“, sonst der GM-Name des Programms.
/// 3. Sonst „Stimme N“ (N = Position ab 1, die zweite Hälfte einer geteilten Stimme zählt
///    nicht mit).
///
/// Doppelte Namen werden durchnummeriert: „Klavier“, „Klavier 2“. Die Hälften einer geteilten
/// Stimme teilen sich den Namen und bekommen die Hand dazu: „Klavier · rechts“, „Klavier · links“.
pub fn name_voices(voices: &[Voice], lang: Lang) -> Vec<String> {
    let (drums, voice) = match lang {
        Lang::German => ("Schlagzeug", "Stimme"),
        Lang::English => ("Drums", "Voice"),
    };
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut bases: Vec<String> = Vec::with_capacity(voices.len());
    let mut position = 0;
    for (i, v) in voices.iter().enumerate() {
        let second_half = v.source.split == Some(Hand::Left)
            && i > 0
            && voices[i - 1].source.split == Some(Hand::Right);
        if second_half {
            bases.push(bases[i - 1].clone());
            continue;
        }
        position += 1;
        let base = match (&v.source.track_name, v.program) {
            (Some(name), _) => name.clone(),
            _ if v.is_drums() => drums.to_owned(),
            (None, Some(p)) => gm::instrument_name(p, lang).to_owned(),
            (None, None) => format!("{voice} {position}"),
        };
        let n = seen.entry(base.clone()).or_insert(0);
        *n += 1;
        bases.push(if *n == 1 { base } else { format!("{base} {n}") });
    }
    voices
        .iter()
        .zip(bases)
        .map(|(v, base)| match v.source.split {
            Some(hand) => format!("{base} · {}", hand.label(lang)),
            None => base,
        })
        .collect()
}

impl Song {
    /// Stimmennamen in `lang` neu bilden (beim Import und beim Sprachwechsel).
    pub fn name_voices(&mut self, lang: Lang) {
        let names = name_voices(&self.voices, lang);
        for (v, name) in self.voices.iter_mut().zip(names) {
            v.name = name;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(track_name: Option<&str>, channel: u8, program: Option<u8>) -> Voice {
        Voice {
            channel,
            program,
            source: NameSource {
                track_name: track_name.map(str::to_owned),
                split: None,
            },
            ..Voice::for_test(0, channel, 1)
        }
    }

    fn voices() -> Vec<Voice> {
        vec![
            voice(Some("Melodie"), 0, Some(40)), // Spurname gewinnt
            voice(None, 0, Some(0)),             // Spur mit zwei Stimmen: Instrument
            voice(None, 9, Some(0)),             // Schlagzeug, nicht „Flügel“
            voice(None, 1, Some(0)),             // zweiter Flügel: nummeriert
            voice(None, 2, None),                // nichts bekannt
            voice(Some("Drums"), 9, None),       // eigene Spur: Spurname
            voice(None, 9, None),                // zweites Schlagzeug
        ]
    }

    #[test]
    fn voice_names() {
        assert_eq!(
            name_voices(&voices(), Lang::German),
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
        // Englisch: „Drums“ gibt es schon als Spurname, das Schlagzeug wird mitgezählt.
        assert_eq!(
            name_voices(&voices(), Lang::English),
            vec![
                "Melodie",
                "Acoustic Grand Piano",
                "Drums",
                "Acoustic Grand Piano 2",
                "Voice 5",
                "Drums 2",
                "Drums 3",
            ]
        );
    }

    #[test]
    fn halves_of_a_split_voice_share_the_name_and_get_the_hand() {
        let half = |hand| Voice {
            hand: Some(hand),
            source: NameSource {
                track_name: None,
                split: Some(hand),
            },
            ..voice(None, 0, Some(0))
        };
        let voices = [half(Hand::Right), half(Hand::Left), voice(None, 1, None)];
        assert_eq!(
            name_voices(&voices, Lang::German),
            [
                "Akustischer Flügel · rechts",
                "Akustischer Flügel · links",
                "Stimme 2"
            ]
        );
        assert_eq!(
            name_voices(&voices, Lang::English),
            [
                "Acoustic Grand Piano · right",
                "Acoustic Grand Piano · left",
                "Voice 2"
            ]
        );
    }
}
