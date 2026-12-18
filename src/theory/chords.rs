//! Akkorderkennung per Schablonen und Akkord-Zeitleiste pro Schlag. Reines Rust.
//!
//! Verfahren und Begründung: [[0007-akkorderkennung]], Kurzfassung in `docs/architecture.md`
//! (*Notennamen & Akkorde*).

use std::fmt;
use std::sync::Arc;

use super::pitch_class_name;

/// Eine Tonklasse gilt als vorhanden, wenn sie mindestens diesen Anteil des Fensters klingt.
pub const PRESENT: f64 = 0.2;
/// Mindestbewertung des besten Akkords; darunter lieber keiner.
pub const MIN_SCORE: f64 = 0.4;
/// Abzug je fehlendem Akkordton (nur die Quinte eines Vierklangs darf fehlen).
const MISSING_PENALTY: f64 = 0.1;
/// Bonus, wenn der Grundton im Bass liegt.
const BASS_BONUS: f64 = 0.05;
/// Unterschiede darunter gelten als Gleichstand.
const EPS: f64 = 1e-9;

/// Die erkannten Akkordtypen, **in der Reihenfolge ihrer Einfachheit** (bei Gleichstand gewinnt
/// der frühere).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChordKind {
    Major,
    Minor,
    Sus4,
    Sus2,
    Dim,
    Aug,
    Dom7,
    Min7,
    Maj7,
    Six,
    HalfDim7,
    Dim7,
}

impl ChordKind {
    pub const ALL: [ChordKind; 12] = [
        ChordKind::Major,
        ChordKind::Minor,
        ChordKind::Sus4,
        ChordKind::Sus2,
        ChordKind::Dim,
        ChordKind::Aug,
        ChordKind::Dom7,
        ChordKind::Min7,
        ChordKind::Maj7,
        ChordKind::Six,
        ChordKind::HalfDim7,
        ChordKind::Dim7,
    ];

    /// Halbtöne über dem Grundton, Grundton zuerst.
    pub fn intervals(self) -> &'static [u8] {
        match self {
            ChordKind::Major => &[0, 4, 7],
            ChordKind::Minor => &[0, 3, 7],
            ChordKind::Sus4 => &[0, 5, 7],
            ChordKind::Sus2 => &[0, 2, 7],
            ChordKind::Dim => &[0, 3, 6],
            ChordKind::Aug => &[0, 4, 8],
            ChordKind::Dom7 => &[0, 4, 7, 10],
            ChordKind::Min7 => &[0, 3, 7, 10],
            ChordKind::Maj7 => &[0, 4, 7, 11],
            ChordKind::Six => &[0, 4, 7, 9],
            ChordKind::HalfDim7 => &[0, 3, 6, 10],
            ChordKind::Dim7 => &[0, 3, 6, 9],
        }
    }

    /// Suffix hinter dem Grundton (Dur hat keins).
    pub fn suffix(self) -> &'static str {
        match self {
            ChordKind::Major => "",
            ChordKind::Minor => "m",
            ChordKind::Sus4 => "sus4",
            ChordKind::Sus2 => "sus2",
            ChordKind::Dim => "dim",
            ChordKind::Aug => "aug",
            ChordKind::Dom7 => "7",
            ChordKind::Min7 => "m7",
            ChordKind::Maj7 => "maj7",
            ChordKind::Six => "6",
            ChordKind::HalfDim7 => "m7b5",
            ChordKind::Dim7 => "dim7",
        }
    }

    /// Darf diese Tonklasse (Intervall über dem Grundton) fehlen? Nur die reine Quinte eines
    /// Vierklangs.
    fn may_omit(self, interval: u8) -> bool {
        interval == 7 && self.intervals().len() == 4
    }
}

/// Ein Akkord: Grundton (Tonklasse 0–11), Typ und, bei einer Umkehrung, der Basston.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chord {
    pub root: u8,
    pub kind: ChordKind,
    /// Tonklasse im Bass, nur wenn sie ein Akkordton und nicht der Grundton ist.
    pub bass: Option<u8>,
}

impl Chord {
    pub fn new(root: u8, kind: ChordKind) -> Chord {
        Chord {
            root: root % 12,
            kind,
            bass: None,
        }
    }

    /// Dieselbe Harmonie mit `bass` im Bass (`C` → `C/E`). Grundton im Bass: keine Umkehrung.
    pub fn over(self, bass: u8) -> Chord {
        let bass = bass % 12;
        Chord {
            bass: (bass != self.root).then_some(bass),
            ..self
        }
    }

    /// Ist `pc` ein Ton dieses Akkords?
    pub fn contains(&self, pc: u8) -> bool {
        let interval = (pc + 12 - self.root) % 12;
        self.kind.intervals().contains(&interval)
    }

    /// Anzeigename, z. B. `Am7`, `C/E`, `Fsus4`.
    pub fn name(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", pitch_class_name(self.root), self.kind.suffix())?;
        if let Some(bass) = self.bass {
            write!(f, "/{}", pitch_class_name(bass))?;
        }
        Ok(())
    }
}

/// Eine klingende Note in Song-Sekunden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sounding {
    pub midi: u8,
    pub start: f64,
    pub end: f64,
}

/// Was in einem Zeitfenster klingt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    /// Pro Tonklasse: Klingdauer im Fenster als Anteil der Fensterlänge, auf 1 gekappt
    /// (Oktavverdopplungen zählen nicht mehrfach).
    pub weight: [f64; 12],
    /// Tonklasse der tiefsten Note, die mindestens [`PRESENT`] des Fensters klingt.
    pub bass: Option<u8>,
}

impl Profile {
    /// Profil des Fensters `from..to` (Noten außerhalb zählen nicht).
    pub fn of(notes: &[Sounding], from: f64, to: f64) -> Profile {
        let len = to - from;
        let mut weight = [0.0; 12];
        let mut bass: Option<u8> = None;
        if len > 0.0 {
            for n in notes {
                let overlap = n.end.min(to) - n.start.max(from);
                if overlap <= 0.0 {
                    continue;
                }
                let share = overlap / len;
                weight[usize::from(n.midi % 12)] += share;
                if share >= PRESENT && bass.is_none_or(|b| n.midi < b) {
                    bass = Some(n.midi);
                }
            }
        }
        for w in &mut weight {
            *w = w.min(1.0);
        }
        Profile {
            weight,
            bass: bass.map(|m| m % 12),
        }
    }

    fn present(&self, pc: u8) -> bool {
        self.weight[usize::from(pc % 12)] >= PRESENT
    }
}

/// Bester Akkord für ein Profil, oder `None`, wenn die Information nicht reicht (weniger als
/// drei vorhandene Tonklassen, keine Schablone passt ausreichend).
pub fn recognize(profile: &Profile) -> Option<Chord> {
    let present = (0..12).filter(|&pc| profile.present(pc)).count();
    let total: f64 = profile.weight.iter().sum();
    if present < 3 || total <= 0.0 {
        return None;
    }
    let mut best: Option<(f64, Chord)> = None;
    // Reihenfolge: einfache Typen zuerst, Grundtöne aufsteigend. Nur ein echt besserer Wert
    // verdrängt den bisherigen, also gewinnt bei Gleichstand der einfachere Akkord.
    for kind in ChordKind::ALL {
        'root: for root in 0..12u8 {
            let mut inside = 0.0;
            let mut missing = 0;
            for &interval in kind.intervals() {
                let pc = (root + interval) % 12;
                inside += profile.weight[usize::from(pc)];
                if !profile.present(pc) {
                    if !kind.may_omit(interval) {
                        continue 'root;
                    }
                    missing += 1;
                }
            }
            let outside = total - inside;
            let mut score = (inside - outside) / total - MISSING_PENALTY * f64::from(missing);
            if profile.bass == Some(root) {
                score += BASS_BONUS;
            }
            if best.is_none_or(|(b, _)| score > b + EPS) {
                best = Some((score, Chord::new(root, kind)));
            }
        }
    }
    let (score, chord) = best?;
    if score < MIN_SCORE {
        return None;
    }
    Some(match profile.bass {
        Some(bass) if chord.contains(bass) => chord.over(bass),
        _ => chord,
    })
}

/// Akkord im Fenster `from..to`.
pub fn chord_in(notes: &[Sounding], from: f64, to: f64) -> Option<Chord> {
    recognize(&Profile::of(notes, from, to))
}

/// Ein Abschnitt mit demselben Akkord.
#[derive(Debug, Clone, PartialEq)]
pub struct ChordSpan {
    pub start: f64,
    pub end: f64,
    pub chord: Chord,
    /// Fertiger Anzeigename (die Display-Clock setzt ihn ohne Allokation).
    pub name: Arc<str>,
}

/// Akkorde eines Songs, vorab pro Schlag berechnet. Sortiert, ohne Überlappung; Schläge ohne
/// Akkord sind Lücken.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChordTimeline {
    pub spans: Vec<ChordSpan>,
}

impl ChordTimeline {
    /// Ein Fenster pro Schlag: `beats` sind aufsteigende Schlaggrenzen, je zwei benachbarte
    /// bilden ein Fenster. `notes` in beliebiger Reihenfolge (ohne Schlagzeug). Gleiche
    /// Nachbarn werden zusammengelegt.
    pub fn build(notes: &[Sounding], beats: &[f64]) -> ChordTimeline {
        let mut sorted = notes.to_vec();
        sorted.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut pending = sorted.iter().peekable();
        let mut active: Vec<Sounding> = Vec::new();
        let mut spans: Vec<(f64, f64, Chord)> = Vec::new();
        for w in beats.windows(2) {
            let (from, to) = (w[0], w[1]);
            while let Some(n) = pending.next_if(|n| n.start < to) {
                active.push(*n);
            }
            active.retain(|n| n.end > from);
            let Some(chord) = chord_in(&active, from, to) else {
                continue;
            };
            match spans.last_mut() {
                Some((_, end, last)) if *last == chord && *end == from => *end = to,
                _ => spans.push((from, to, chord)),
            }
        }
        ChordTimeline {
            spans: spans
                .into_iter()
                .map(|(start, end, chord)| ChordSpan {
                    start,
                    end,
                    chord,
                    name: chord.name().into(),
                })
                .collect(),
        }
    }

    /// Akkord an `pos` (falls einer klingt) und der nächste danach.
    pub fn at(&self, pos: f64) -> (Option<&ChordSpan>, Option<&ChordSpan>) {
        // Erste Spanne, die nach `pos` beginnt; die davor enthält `pos`, wenn sie dort noch läuft.
        let i = self.spans.partition_point(|s| s.start <= pos);
        let current = i
            .checked_sub(1)
            .map(|j| &self.spans[j])
            .filter(|s| pos < s.end);
        (current, self.spans.get(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ChordKind::*;

    /// Noten, die das ganze Fenster 0..1 klingen.
    fn block(midis: &[u8]) -> Vec<Sounding> {
        midis
            .iter()
            .map(|&midi| Sounding {
                midi,
                start: 0.0,
                end: 1.0,
            })
            .collect()
    }

    fn name_of(notes: &[Sounding]) -> Option<String> {
        chord_in(notes, 0.0, 1.0).map(|c| c.name())
    }

    #[test]
    fn all_types_on_all_roots_in_root_position() {
        for kind in ChordKind::ALL {
            for root in 0..12u8 {
                let midis: Vec<u8> = kind.intervals().iter().map(|i| 48 + root + i).collect();
                assert_eq!(
                    chord_in(&block(&midis), 0.0, 1.0),
                    Some(Chord::new(root, kind)),
                    "{kind:?} auf {}",
                    pitch_class_name(root)
                );
            }
        }
    }

    /// Weite Lage mit verdoppeltem Grundton und Quinte: ändert nichts.
    #[test]
    fn spread_voicing_with_doublings() {
        for kind in ChordKind::ALL {
            for root in 0..12u8 {
                let mut midis: Vec<u8> = vec![36 + root, 48 + root];
                midis.extend(kind.intervals().iter().map(|i| 60 + root + i));
                assert_eq!(
                    chord_in(&block(&midis), 0.0, 1.0),
                    Some(Chord::new(root, kind)),
                    "{kind:?} auf {}",
                    pitch_class_name(root)
                );
            }
        }
    }

    #[test]
    fn names() {
        assert_eq!(Chord::new(0, Major).name(), "C");
        assert_eq!(Chord::new(9, Minor).name(), "Am");
        assert_eq!(Chord::new(3, Minor).name(), "Esm");
        assert_eq!(Chord::new(10, Major).name(), "B");
        assert_eq!(Chord::new(11, HalfDim7).name(), "Hm7b5");
        assert_eq!(Chord::new(6, Dim7).name(), "F#dim7");
        assert_eq!(Chord::new(8, Maj7).name(), "Asmaj7");
        assert_eq!(Chord::new(0, Major).over(4).name(), "C/E");
        assert_eq!(Chord::new(0, Major).over(0).name(), "C");
    }

    #[test]
    fn inversions_name_the_bass() {
        assert_eq!(name_of(&block(&[52, 55, 60])).as_deref(), Some("C/E"));
        assert_eq!(name_of(&block(&[43, 52, 60, 64])).as_deref(), Some("C/G"));
        assert_eq!(name_of(&block(&[51, 55, 60])).as_deref(), Some("Cm/Es"));
        assert_eq!(name_of(&block(&[43, 57, 60, 64])).as_deref(), Some("Am7/G"));
        assert_eq!(name_of(&block(&[41, 55, 59, 62])).as_deref(), Some("G7/F"));
        assert_eq!(name_of(&block(&[45, 53, 60])).as_deref(), Some("F/A"));
    }

    /// Dieselben Tonklassen, verschiedener Bass: der Bass entscheidet.
    #[test]
    fn the_bass_decides_between_equivalent_chords() {
        assert_eq!(name_of(&block(&[48, 52, 55, 57])).as_deref(), Some("C6"));
        assert_eq!(name_of(&block(&[45, 48, 52, 55])).as_deref(), Some("Am7"));
        assert_eq!(name_of(&block(&[48, 50, 55])).as_deref(), Some("Csus2"));
        assert_eq!(name_of(&block(&[43, 48, 50])).as_deref(), Some("Gsus4"));
        // Weder Csus4 noch Fsus2 im Bass: der einfachere (sus4) gewinnt.
        assert_eq!(name_of(&block(&[43, 48, 53])).as_deref(), Some("Csus4/G"));
    }

    #[test]
    fn seventh_chord_without_fifth() {
        assert_eq!(name_of(&block(&[48, 52, 58])).as_deref(), Some("C7"));
        assert_eq!(name_of(&block(&[43, 53, 59])).as_deref(), Some("G7"));
    }

    #[test]
    fn arpeggio_within_one_beat() {
        let third = 1.0 / 3.0;
        let arpeggio = [(48, 0.0), (52, third), (55, 2.0 * third)].map(|(midi, start)| Sounding {
            midi,
            start,
            end: start + third,
        });
        assert_eq!(chord_in(&arpeggio, 0.0, 1.0), Some(Chord::new(0, Major)));
        // Sechzehntel-Arpeggio A–C–E–C (Alberti-artig), Bass A.
        let alberti = [45u8, 48, 52, 48]
            .iter()
            .enumerate()
            .map(|(i, &midi)| Sounding {
                midi,
                start: i as f64 * 0.25,
                end: (i + 1) as f64 * 0.25,
            });
        assert_eq!(
            chord_in(&alberti.collect::<Vec<_>>(), 0.0, 1.0),
            Some(Chord::new(9, Minor))
        );
    }

    #[test]
    fn a_passing_tone_does_not_change_the_chord() {
        let mut notes = block(&[48, 52, 55]);
        // D5 als Achtel in der Melodie.
        notes.push(Sounding {
            midi: 74,
            start: 0.5,
            end: 1.0,
        });
        assert_eq!(name_of(&notes).as_deref(), Some("C"));
        // Zwei Achtel-Durchgänge (D, F) über C-Dur.
        notes.push(Sounding {
            midi: 77,
            start: 0.0,
            end: 0.5,
        });
        assert_eq!(name_of(&notes).as_deref(), Some("C"));
        // Durchgang im Bass (D2, Sechzehntel): kein Akkordton, also kein „C/D“.
        let mut notes = block(&[48, 52, 55]);
        notes.push(Sounding {
            midi: 38,
            start: 0.75,
            end: 1.0,
        });
        assert_eq!(name_of(&notes).as_deref(), Some("C"));
    }

    #[test]
    fn too_little_information_gives_no_chord() {
        assert_eq!(name_of(&[]), None);
        assert_eq!(name_of(&block(&[60])), None);
        assert_eq!(name_of(&block(&[48, 60, 72])), None, "nur Oktaven");
        assert_eq!(name_of(&block(&[48, 55])), None, "Quinte (Power-Chord)");
        assert_eq!(name_of(&block(&[48, 52])), None, "Terz: C oder Am?");
        // Die Quinte klingt nur kurz (unter 20 % des Fensters).
        let mut notes = block(&[48, 52]);
        notes.push(Sounding {
            midi: 55,
            start: 0.9,
            end: 1.0,
        });
        assert_eq!(name_of(&notes), None);
        // Dreiklang ohne Quinte zählt nicht (nur Vierklänge dürfen sie weglassen).
        assert_eq!(name_of(&block(&[48, 52, 62])), None, "C–E–D");
        // Cluster und Chromatik.
        assert_eq!(name_of(&block(&[60, 61, 62])), None);
        assert_eq!(name_of(&block(&[60, 61, 62, 63, 64, 65])), None);
    }

    /// Noten im Fenster zählen nur mit ihrem Anteil darin.
    #[test]
    fn profile_counts_only_the_window() {
        let notes = [Sounding {
            midi: 60,
            start: -1.0,
            end: 0.5,
        }];
        let p = Profile::of(&notes, 0.0, 1.0);
        assert_eq!(p.weight[0], 0.5);
        assert_eq!(p.bass, Some(0));
        // Oktaven gekappt.
        let p = Profile::of(&block(&[48, 60, 72]), 0.0, 1.0);
        assert_eq!(p.weight[0], 1.0);
    }

    fn timeline_of(chords: &[(&[u8], f64, f64)], beats: &[f64]) -> ChordTimeline {
        let notes: Vec<Sounding> = chords
            .iter()
            .flat_map(|&(midis, start, end)| {
                midis.iter().map(move |&midi| Sounding { midi, start, end })
            })
            .collect();
        ChordTimeline::build(&notes, beats)
    }

    fn spans(t: &ChordTimeline) -> Vec<(f64, f64, &str)> {
        t.spans.iter().map(|s| (s.start, s.end, &*s.name)).collect()
    }

    /// Schläge werden ungleich lang (Tempowechsel von 120 auf 60 BPM bei 1 s): Fenster folgen
    /// den Schlägen, gleiche Nachbarn werden eins, ein Schlag ohne Akkord ist eine Lücke.
    #[test]
    fn timeline_follows_the_beats_and_merges_neighbours() {
        let beats = [0.0, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0];
        let t = timeline_of(
            &[
                (&[48, 52, 55], 0.0, 1.0),     // C über zwei kurze Schläge
                (&[45, 48, 52], 1.0, 3.0),     // Am über zwei lange
                (&[60], 3.0, 4.0),             // nur ein Ton: kein Akkord
                (&[43, 47, 50, 53], 4.0, 5.0), // G7
            ],
            &beats,
        );
        assert_eq!(
            spans(&t),
            [(0.0, 1.0, "C"), (1.0, 3.0, "Am"), (4.0, 5.0, "G7")]
        );
    }

    /// Ein Akkordwechsel mitten im Schlag: Das Fenster sieht beide Hälften und zeigt lieber
    /// nichts als einen Mischakkord.
    #[test]
    fn a_change_inside_a_beat_does_not_invent_a_chord() {
        let t = timeline_of(
            &[(&[48, 52, 55], 0.0, 1.5), (&[49, 53, 56], 1.5, 3.0)],
            &[0.0, 1.0, 2.0, 3.0],
        );
        assert_eq!(spans(&t), [(0.0, 1.0, "C"), (2.0, 3.0, "C#")]);
    }

    #[test]
    fn lookup_current_and_next() {
        let t = timeline_of(
            &[(&[48, 52, 55], 0.0, 1.0), (&[45, 48, 52], 2.0, 3.0)],
            &[0.0, 1.0, 2.0, 3.0],
        );
        let at = |pos| {
            let (now, next) = t.at(pos);
            (now.map(|s| &*s.name), next.map(|s| &*s.name))
        };
        assert_eq!(at(-0.5), (None, Some("C")));
        assert_eq!(at(0.0), (Some("C"), Some("Am")));
        assert_eq!(at(0.99), (Some("C"), Some("Am")));
        assert_eq!(at(1.5), (None, Some("Am")));
        assert_eq!(at(2.0), (Some("Am"), None));
        assert_eq!(at(3.0), (None, None));
        assert_eq!(ChordTimeline::default().at(1.0), (None, None));
    }
}
