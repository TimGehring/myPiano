//! Welche Stimmen sichtbar und hörbar sind: Vorschlag beim Laden und Presets.
//!
//! Reine Funktionen, siehe `docs/architecture.md` (*Stimmen & Spurwahl*) und
//! [[0006-stimmen-spurwahl]].

use super::{Song, Voice};
use crate::keys::KeyRange;

/// Auswahl für eine Stimme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceMix {
    /// In der Notenrolle und als Tasten-Glow.
    pub visible: bool,
    /// Gain 1 (sonst 0).
    pub audible: bool,
}

impl VoiceMix {
    pub const SHOWN: VoiceMix = VoiceMix {
        visible: true,
        audible: true,
    };
    pub const HEARD: VoiceMix = VoiceMix {
        visible: false,
        audible: true,
    };
    pub const OFF: VoiceMix = VoiceMix {
        visible: false,
        audible: false,
    };

    pub fn gain(self) -> f32 {
        if self.audible { 1.0 } else { 0.0 }
    }
}

/// Die Melodiestimme: höchste mittlere Tonhöhe ohne Schlagzeug, bei Gleichstand die mit mehr
/// Noten, dann die frühere.
pub fn melody_voice(voices: &[Voice]) -> Option<usize> {
    voices
        .iter()
        .enumerate()
        .filter(|(_, v)| !v.is_drums())
        .max_by(|(ia, a), (ib, b)| {
            a.mean_pitch
                .total_cmp(&b.mean_pitch)
                .then(a.note_count.cmp(&b.note_count))
                .then(ib.cmp(ia))
        })
        .map(|(i, _)| i)
}

/// Vorschlag beim Laden: Klavier sichtbar und hörbar, Rest hörbar, Schlagzeug aus. Ohne
/// Klavier wird die Melodiestimme sichtbar.
pub fn suggest_mix(voices: &[Voice]) -> Vec<VoiceMix> {
    let mut mix: Vec<VoiceMix> = voices
        .iter()
        .map(|v| {
            if v.is_drums() {
                VoiceMix::OFF
            } else if v.is_piano() {
                VoiceMix::SHOWN
            } else {
                VoiceMix::HEARD
            }
        })
        .collect();
    if !voices.iter().any(Voice::is_piano)
        && let Some(m) = melody_voice(voices)
    {
        mix[m] = VoiceMix::SHOWN;
    }
    mix
}

/// Schnellauswahl in der Seitenleiste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// Klavierstimmen sichtbar und hörbar, alles andere aus. Ohne Klavier: die Melodiestimme.
    PianoOnly,
    /// Melodiestimme sichtbar und hörbar, übrige Stimmen nur hörbar, Schlagzeug aus.
    Melody,
    /// Alles hörbar, alles außer Schlagzeug sichtbar.
    All,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::PianoOnly, Preset::Melody, Preset::All];

    pub fn label(self) -> &'static str {
        match self {
            Preset::PianoOnly => "Nur Klavier",
            Preset::Melody => "Melodie",
            Preset::All => "Alles",
        }
    }

    /// Stabiler Schlüssel fürs UI.
    pub fn key(self) -> &'static str {
        match self {
            Preset::PianoOnly => "preset-piano",
            Preset::Melody => "preset-melody",
            Preset::All => "preset-all",
        }
    }

    pub fn mix(self, voices: &[Voice]) -> Vec<VoiceMix> {
        let melody = melody_voice(voices);
        match self {
            Preset::PianoOnly => {
                let any_piano = voices.iter().any(Voice::is_piano);
                voices
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let shown = if any_piano {
                            v.is_piano()
                        } else {
                            Some(i) == melody
                        };
                        if shown {
                            VoiceMix::SHOWN
                        } else {
                            VoiceMix::OFF
                        }
                    })
                    .collect()
            }
            Preset::Melody => voices
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    if Some(i) == melody {
                        VoiceMix::SHOWN
                    } else if v.is_drums() {
                        VoiceMix::OFF
                    } else {
                        VoiceMix::HEARD
                    }
                })
                .collect(),
            Preset::All => voices
                .iter()
                .map(|v| {
                    if v.is_drums() {
                        VoiceMix::HEARD
                    } else {
                        VoiceMix::SHOWN
                    }
                })
                .collect(),
        }
    }
}

/// Tastenbereich aus den Noten der sichtbaren Stimmen (auf Oktaven gerundet, A0–C8). Ist
/// nichts sichtbar: C4–H5.
pub fn visible_range(song: &Song, mix: &[VoiceMix]) -> KeyRange {
    KeyRange::for_notes(
        song.notes
            .iter()
            .filter(|n| mix.get(n.voice).is_some_and(|m| m.visible))
            .map(|n| n.midi),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::{Note, SongInfo};

    /// (Kanal, Programm, mittlere Tonhöhe, Noten)
    fn voices(specs: &[(u8, Option<u8>, f32, usize)]) -> Vec<Voice> {
        specs
            .iter()
            .enumerate()
            .map(|(i, &(channel, program, mean_pitch, note_count))| Voice {
                track: i,
                channel,
                name: format!("v{i}"),
                program,
                note_count,
                mean_pitch,
                hand: None,
            })
            .collect()
    }

    const S: VoiceMix = VoiceMix::SHOWN;
    const H: VoiceMix = VoiceMix::HEARD;
    const O: VoiceMix = VoiceMix::OFF;

    #[test]
    fn piano_is_shown_others_heard_drums_off() {
        let v = voices(&[
            (0, Some(0), 60.0, 100), // Flügel
            (1, Some(33), 40.0, 80), // Bass
            (9, Some(0), 50.0, 200), // Schlagzeug (Programm 0 = Standard-Kit, kein Klavier)
            (2, Some(4), 70.0, 50),  // E-Piano 1
            (3, Some(73), 85.0, 30), // Flöte, höher als alle
        ]);
        assert_eq!(suggest_mix(&v), vec![S, H, O, S, H]);
    }

    #[test]
    fn without_piano_the_highest_voice_is_shown() {
        let v = voices(&[
            (0, Some(33), 40.0, 80),
            (1, Some(40), 76.5, 90), // Violine
            (9, None, 90.0, 500),    // Schlagzeug zählt nicht
            (2, Some(48), 66.0, 300),
        ]);
        assert_eq!(melody_voice(&v), Some(1));
        assert_eq!(suggest_mix(&v), vec![H, S, O, H]);
    }

    #[test]
    fn unknown_instrument_is_not_piano() {
        let v = voices(&[(0, None, 72.0, 17), (1, None, 45.0, 6)]);
        assert!(!v[0].is_piano());
        assert_eq!(suggest_mix(&v), vec![S, H]);
    }

    #[test]
    fn melody_ties_go_to_more_notes_then_earlier() {
        let v = voices(&[
            (0, None, 70.0, 10),
            (1, None, 70.0, 20),
            (2, None, 70.0, 20),
        ]);
        assert_eq!(melody_voice(&v), Some(1));
        assert_eq!(melody_voice(&voices(&[(9, None, 60.0, 5)])), None);
        assert_eq!(suggest_mix(&voices(&[(9, None, 60.0, 5)])), vec![O]);
        assert_eq!(suggest_mix(&[]), Vec::<VoiceMix>::new());
    }

    #[test]
    fn presets() {
        let v = voices(&[
            (0, Some(0), 60.0, 100),
            (1, Some(33), 40.0, 80),
            (9, None, 50.0, 200),
            (3, Some(73), 85.0, 30),
        ]);
        assert_eq!(Preset::PianoOnly.mix(&v), vec![S, O, O, O]);
        assert_eq!(Preset::Melody.mix(&v), vec![H, H, O, S]);
        assert_eq!(Preset::All.mix(&v), vec![S, S, H, S]);

        // Ohne Klavier zeigt „Nur Klavier“ die Melodie.
        let no_piano = voices(&[(0, Some(33), 40.0, 80), (1, Some(40), 76.0, 90)]);
        assert_eq!(Preset::PianoOnly.mix(&no_piano), vec![O, S]);
        let labels: Vec<_> = Preset::ALL.iter().map(|p| p.label()).collect();
        assert_eq!(labels, ["Nur Klavier", "Melodie", "Alles"]);
    }

    #[test]
    fn key_range_follows_the_visible_voices() {
        let note = |midi, voice| Note {
            midi,
            start_s: 0.0,
            duration_s: 1.0,
            velocity: 100,
            voice,
            channel: 0,
        };
        let song = Song {
            info: SongInfo::default(),
            hands: None,
            voices: voices(&[(0, None, 70.0, 2), (1, None, 36.0, 1)]),
            notes: vec![note(62, 0), note(79, 0), note(30, 1)],
            controls: Vec::new(),
            beats: Vec::new(),
            duration_s: 1.0,
        };
        let r = visible_range(&song, &[S, H]);
        assert_eq!((r.first, r.last), (60, 83)); // C4–H5
        let r = visible_range(&song, &[S, S]);
        assert_eq!((r.first, r.last), (24, 83)); // C1–H5
        let r = visible_range(&song, &[O, H]);
        assert_eq!((r.first, r.last), (60, 83), "nichts sichtbar: C4–H5");
    }
}
