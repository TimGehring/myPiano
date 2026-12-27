//! Akkorderkennung per Schablonen und Akkord-Zeitleiste pro Schlag. Reines Rust.
//!
//! Verfahren und Begründung: [[0007-akkorderkennung]], Kurzfassung in `docs/architecture.md`
//! (*Notennamen & Akkorde*).

use std::fmt;
use std::sync::Arc;

use super::NoteNaming;
use super::key::{KeyMap, Spelling};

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

    /// Anzeigename, z. B. `Am7`, `C/E`, `Fsus4` (deutsch, Schreibweise ohne Tonart).
    pub fn name(&self) -> String {
        self.to_string()
    }

    /// Anzeigename in der Schreibweise einer Tonart, z. B. `Desmaj7` in As-Dur, `D#m` in E-Dur.
    /// Englisch ändern sich nur Grund- und Basston (`Hm` → `Bm`, `Esm` → `Ebm`), die Endung
    /// bleibt.
    pub fn name_in(&self, spelling: Spelling, naming: NoteNaming) -> String {
        let mut name = format!(
            "{}{}",
            spelling.pitch_class_name(naming, self.root),
            self.kind.suffix()
        );
        if let Some(bass) = self.bass {
            name.push('/');
            name.push_str(spelling.pitch_class_name(naming, bass));
        }
        name
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name_in(Spelling::Neutral, NoteNaming::German))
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

/// Akkordwechsel in der Roll: Linie bei `time`, Etikett mit `name`, falls `labeled`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChordMark {
    pub time: f64,
    pub name: Arc<str>,
    pub labeled: bool,
}

/// Ein Schlag mit seiner Stelle im Takt (für die Stabilisierung).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeatMark {
    /// Beginn in Song-Sekunden.
    pub time: f64,
    /// Schlag im Takt ab 1.
    pub beat: u32,
    /// Schläge pro Takt.
    pub per_bar: u32,
}

impl BeatMark {
    /// Gleichmäßige Schläge zu den Zeiten `times`, `per_bar` pro Takt, beginnend mit Schlag 1.
    pub fn bars(times: &[f64], per_bar: u32) -> Vec<BeatMark> {
        let per_bar = per_bar.max(1);
        times
            .iter()
            .enumerate()
            .map(|(i, &time)| BeatMark {
                time,
                beat: i as u32 % per_bar + 1,
                per_bar,
            })
            .collect()
    }
}

/// Ergebnis der Erkennung für einen Schlag.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BeatChord {
    from: f64,
    to: f64,
    chord: Option<Chord>,
    beat: u32,
    per_bar: u32,
}

/// Erkennung pro Schlag: `beats` sind aufsteigende Schlaggrenzen, je zwei benachbarte bilden ein
/// Fenster (der letzte Eintrag ist nur noch Ende). `notes` in beliebiger Reihenfolge.
fn per_beat_chords(notes: &[Sounding], beats: &[BeatMark]) -> Vec<BeatChord> {
    let mut sorted = notes.to_vec();
    sorted.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut pending = sorted.iter().peekable();
    let mut active: Vec<Sounding> = Vec::new();
    let mut out = Vec::with_capacity(beats.len().saturating_sub(1));
    for w in beats.windows(2) {
        let (from, to) = (w[0].time, w[1].time);
        while let Some(n) = pending.next_if(|n| n.start < to) {
            active.push(*n);
        }
        active.retain(|n| n.end > from);
        out.push(BeatChord {
            from,
            to,
            chord: chord_in(&active, from, to),
            beat: w[0].beat,
            per_bar: w[0].per_bar,
        });
    }
    out
}

/// Mindestlänge eines neuen Akkords in Schlägen (Ausnahme: Schlag 1 in Takten ab
/// [`DOWNBEAT_MIN_PER_BAR`] Schlägen).
const MIN_RUN_BEATS: usize = 2;
/// Ab so vielen Schlägen pro Takt darf ein neuer Akkord schon auf Schlag 1 allein gelten. In
/// 2er-Takten (2/4, 6/8 in punktierten Vierteln) wäre sonst jeder zweite Schlag eine Ausnahme.
const DOWNBEAT_MIN_PER_BAR: u32 = 3;

/// Grundform einer Variante: der Dreiklang, auf dem sie aufbaut (As7 → As, Am7 → Am,
/// Hm7b5 → Hdim). sus-Akkorde und aug sind ihre eigene Grundform.
fn base_triad(kind: ChordKind) -> ChordKind {
    match kind {
        ChordKind::Dom7 | ChordKind::Maj7 | ChordKind::Six => ChordKind::Major,
        ChordKind::Min7 => ChordKind::Minor,
        ChordKind::HalfDim7 | ChordKind::Dim7 => ChordKind::Dim,
        other => other,
    }
}

/// Einfachste gemeinsame Form der Akkorde eines Grundton-Laufs (alle mit demselben Grundton):
/// die gemeinsame Grundform, der Bass nur, wenn alle denselben haben. Haben die Varianten keine
/// gemeinsame Grundform (C und Cm, C und Csus4), gibt es keine: `None`.
fn common_form(beats: &[BeatChord]) -> Option<Chord> {
    let chords: Vec<Chord> = beats.iter().map(|b| b.chord).collect::<Option<_>>()?;
    let first = *chords.first()?;
    let kind = base_triad(first.kind);
    if chords
        .iter()
        .any(|c| c.root != first.root || base_triad(c.kind) != kind)
    {
        return None;
    }
    let bass = first
        .bass
        .filter(|_| chords.iter().all(|c| c.bass == first.bass));
    Some(Chord {
        root: first.root,
        kind,
        bass,
    })
}

/// Gleicher Grundton (beide ein Akkord)?
fn same_root(a: Option<Chord>, b: Option<Chord>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a.root == b.root)
}

/// Glättung (siehe [[0007-akkorderkennung]], Nachträge). Läufe gleicher Schläge, verglichen mit
/// dem gezeigten Akkord:
/// - gleiches Ergebnis: bleibt;
/// - gleicher Grundton, andere Variante: gilt ab max(2 Schläge, halber Takt), sonst bleibt der
///   gezeigte (das ist dieselbe Harmonie, kein abgelehnter Schlag);
/// - sonst: gilt ab 2 Schlägen oder auf Schlag 1 eines Takts mit ≥ 3 Schlägen;
/// - sonst **Grundton zuerst**: Hält derselbe Grundton ≥ 2 Schläge in Folge mit wechselnden
///   Varianten (As, As7, As), gilt ab hier ihre einfachste gemeinsame Form ([`common_form`]);
/// - sonst abgelehnt: Der gezeigte Akkord überbrückt **einen** abgelehnten Schlag, ab dem
///   zweiten in Folge ist die Anzeige leer, bis wieder ein Akkord gilt.
///
/// „Kein Akkord“ zählt wie ein Akkord. Alles in Schlägen, nie in Sekunden.
fn stabilize(beats: &[BeatChord]) -> Vec<BeatChord> {
    let mut out = Vec::with_capacity(beats.len());
    let mut shown: Option<Chord> = None;
    let mut rejected = 0; // abgelehnte Schläge in Folge
    let mut i = 0;
    while i < beats.len() {
        let first = beats[i];
        let len = beats[i..]
            .iter()
            .take_while(|b| b.chord == first.chord)
            .count();
        let half_bar = first.per_bar.div_ceil(2) as usize;
        let downbeat = first.beat == 1 && first.per_bar >= DOWNBEAT_MIN_PER_BAR;
        // Schläge mit demselben Grundton ab hier, über Variantenwechsel hinweg.
        let root_len = beats[i..]
            .iter()
            .take_while(|b| same_root(b.chord, first.chord))
            .count();
        let decision = if first.chord == shown {
            Some(shown)
        } else if same_root(shown, first.chord) {
            // Dieselbe Harmonie: Die Variante gilt erst, wenn sie lange genug allein hält.
            Some(if len >= MIN_RUN_BEATS.max(half_bar) {
                first.chord
            } else {
                shown
            })
        } else if len >= MIN_RUN_BEATS || downbeat {
            Some(first.chord)
        } else if root_len >= MIN_RUN_BEATS {
            common_form(&beats[i..i + root_len]).map(Some)
        } else {
            None
        };
        match decision {
            Some(chord) => {
                shown = chord;
                rejected = 0;
                out.extend(beats[i..i + len].iter().map(|b| BeatChord { chord, ..*b }));
            }
            None => {
                for b in &beats[i..i + len] {
                    rejected += 1;
                    if rejected >= 2 {
                        shown = None;
                    }
                    out.push(BeatChord { chord: shown, ..*b });
                }
            }
        }
        i += len;
    }
    out
}

impl ChordTimeline {
    /// Akkord-Zeitleiste eines Songs: Erkennung pro Schlag, dann geglättet (siehe
    /// [`stabilize`]). Gleiche Nachbarn werden zusammengelegt, Schläge ohne Akkord sind Lücken.
    pub fn build(notes: &[Sounding], beats: &[BeatMark]) -> ChordTimeline {
        ChordTimeline::from_beats(&stabilize(&per_beat_chords(notes, beats)))
    }

    /// Wie [`Self::build`], aber ungeglättet: das rohe Ergebnis jedes Schlags.
    pub fn per_beat(notes: &[Sounding], beats: &[BeatMark]) -> ChordTimeline {
        ChordTimeline::from_beats(&per_beat_chords(notes, beats))
    }

    fn from_beats(beats: &[BeatChord]) -> ChordTimeline {
        let mut spans: Vec<(f64, f64, Chord)> = Vec::new();
        for b in beats {
            let Some(chord) = b.chord else { continue };
            match spans.last_mut() {
                Some((_, end, last)) if *last == chord && *end == b.from => *end = b.to,
                _ => spans.push((b.from, b.to, chord)),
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

    /// Namen in der Schreibweise der Tonart, die am Beginn jeder Spanne gilt.
    pub fn spelled(mut self, keys: &KeyMap, naming: NoteNaming) -> ChordTimeline {
        for span in &mut self.spans {
            span.name = span
                .chord
                .name_in(keys.spelling_at(span.start), naming)
                .into();
        }
        self
    }

    /// Markierungen für die Roll: eine an jedem Wechsel, also am Beginn jeder Spanne (gleiche
    /// Nachbarn sind schon zusammengelegt; nach einer Lücke beginnt der Akkord neu). Lücken
    /// bekommen keine. Ein Etikett nur, wenn es mindestens `label_gap_s` nach dem letzten
    /// Etikett beginnt, sonst überlappten sie; die Linie bleibt.
    pub fn marks(&self, label_gap_s: f64) -> Vec<ChordMark> {
        let mut last_label = f64::NEG_INFINITY;
        self.spans
            .iter()
            .map(|span| {
                let labeled = span.start - last_label >= label_gap_s;
                if labeled {
                    last_label = span.start;
                }
                ChordMark {
                    time: span.start,
                    name: span.name.clone(),
                    labeled,
                }
            })
            .collect()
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
    use crate::theory::key::Key;
    use ChordKind::*;
    use NoteNaming::{English, German};

    fn pitch_class_name(pc: u8) -> &'static str {
        German.pitch_class_name(pc)
    }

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

    /// Kreuz- und b-Tonarten: Grundton und Bass in der Schreibweise der Tonart.
    #[test]
    fn names_in_sharp_and_flat_keys() {
        use Spelling::*;
        assert_eq!(Chord::new(3, Minor).name_in(Sharp, German), "D#m");
        assert_eq!(Chord::new(8, Dom7).name_in(Sharp, German), "G#7");
        assert_eq!(Chord::new(11, Major).over(3).name_in(Sharp, German), "H/D#");
        assert_eq!(Chord::new(10, Minor).name_in(Sharp, German), "A#m");
        assert_eq!(Chord::new(1, Maj7).name_in(Flat, German), "Desmaj7");
        assert_eq!(Chord::new(6, Major).name_in(Flat, German), "Ges");
        assert_eq!(Chord::new(8, Major).over(3).name_in(Flat, German), "As/Es");
        assert_eq!(Chord::new(10, Major).name_in(Flat, German), "B");
        assert_eq!(
            Chord::new(11, Dim).name_in(Flat, German),
            "Hdim",
            "H bleibt H"
        );
        assert_eq!(Chord::new(1, Major).name_in(Neutral, German), "C#");
    }

    /// Englisch: nur Grund- und Basston übersetzt, die Endung bleibt (Hm → Bm, Esm → Ebm).
    #[test]
    fn english_names_translate_only_root_and_bass() {
        use Spelling::*;
        assert_eq!(Chord::new(11, Minor).name_in(Neutral, English), "Bm");
        assert_eq!(Chord::new(10, Major).name_in(Neutral, English), "Bb");
        assert_eq!(Chord::new(3, Minor).name_in(Neutral, English), "Ebm");
        assert_eq!(Chord::new(11, HalfDim7).name_in(Neutral, English), "Bm7b5");
        assert_eq!(
            Chord::new(11, Major).over(3).name_in(Sharp, English),
            "B/D#"
        );
        assert_eq!(Chord::new(1, Maj7).name_in(Flat, English), "Dbmaj7");
        assert_eq!(Chord::new(8, Major).over(3).name_in(Flat, English), "Ab/Eb");
        assert_eq!(Chord::new(6, Sus4).name_in(Flat, English), "Gbsus4");
        assert_eq!(
            Chord::new(0, Major).over(4).name_in(Neutral, English),
            "C/E"
        );
    }

    /// Ein Tonartwechsel im Song: jede Spanne in der Schreibweise an ihrem Beginn.
    #[test]
    fn timeline_names_follow_key_changes() {
        // Des-Dur (pc 1) an Schlag 0–4, dann wieder an 4–8.
        let notes: Vec<Sounding> = [0.0, 4.0]
            .iter()
            .flat_map(|&t| {
                [49u8, 53, 56].map(|midi| Sounding {
                    midi,
                    start: t,
                    end: t + 4.0,
                })
            })
            .chain([Sounding {
                midi: 60,
                start: 3.9,
                end: 4.1,
            }]) // trennt nichts
            .collect();
        let beats: Vec<BeatMark> = (0..=8)
            .map(|i| BeatMark {
                time: f64::from(i),
                beat: (i % 4) as u32 + 1,
                per_bar: 4,
            })
            .collect();
        let keys = KeyMap::from_signatures(vec![
            (0.0, Key::from_signature(-4, false)), // As-Dur
            (4.0, Key::from_signature(4, false)),  // E-Dur
        ]);
        let plain = ChordTimeline::build(&notes, &beats);
        assert_eq!(
            plain.spans.len(),
            1,
            "eine Spanne über den Wechsel: {:?}",
            plain.spans
        );
        // Über den Wechsel hinweg gilt die Tonart am Beginn der Spanne.
        assert_eq!(&*plain.clone().spelled(&keys, German).spans[0].name, "Des");
        let split = ChordTimeline {
            spans: vec![
                ChordSpan {
                    end: 4.0,
                    ..plain.spans[0].clone()
                },
                ChordSpan {
                    start: 4.0,
                    ..plain.spans[0].clone()
                },
            ],
        }
        .spelled(&keys, German);
        let names: Vec<&str> = split.spans.iter().map(|s| &*s.name).collect();
        assert_eq!(names, ["Des", "C#"]);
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

    fn notes_of(chords: &[(&[u8], f64, f64)]) -> Vec<Sounding> {
        chords
            .iter()
            .flat_map(|&(midis, start, end)| {
                midis.iter().map(move |&midi| Sounding { midi, start, end })
            })
            .collect()
    }

    /// Geglättete Zeitleiste; `beats` beginnen auf Schlag 1, `per_bar` Schläge pro Takt.
    fn timeline_of(chords: &[(&[u8], f64, f64)], beats: &[f64], per_bar: u32) -> ChordTimeline {
        ChordTimeline::build(&notes_of(chords), &BeatMark::bars(beats, per_bar))
    }

    /// Ungeglättet (rohes Ergebnis pro Schlag).
    fn per_beat_of(chords: &[(&[u8], f64, f64)], beats: &[f64]) -> ChordTimeline {
        ChordTimeline::per_beat(&notes_of(chords), &BeatMark::bars(beats, 4))
    }

    /// Ganze Sekunden als Schläge: 0, 1, …, `n`.
    fn seconds(n: u32) -> Vec<f64> {
        (0..=n).map(f64::from).collect()
    }

    fn spans(t: &ChordTimeline) -> Vec<(f64, f64, &str)> {
        t.spans.iter().map(|s| (s.start, s.end, &*s.name)).collect()
    }

    /// Schläge werden ungleich lang (Tempowechsel von 120 auf 60 BPM bei 1 s): Fenster folgen
    /// den Schlägen, gleiche Nachbarn werden eins, ein Takt-Anfang ohne Akkord ist eine Lücke.
    #[test]
    fn timeline_follows_the_beats_and_merges_neighbours() {
        let beats = [0.0, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let t = timeline_of(
            &[
                (&[48, 52, 55], 0.0, 1.0),     // C über zwei kurze Schläge
                (&[45, 48, 52], 1.0, 3.0),     // Am über zwei lange
                (&[60], 3.0, 4.0),             // Schlag 1, nur ein Ton: kein Akkord
                (&[43, 47, 50, 53], 4.0, 6.0), // G7
            ],
            &beats,
            4,
        );
        assert_eq!(
            spans(&t),
            [(0.0, 1.0, "C"), (1.0, 3.0, "Am"), (4.0, 6.0, "G7")]
        );
    }

    /// Markierungen an jedem Wechsel, mit Tempowechsel (Schläge erst 0,5 s, dann 1 s lang);
    /// keine für Lücken, nach einer Lücke neu; Etiketten nur mit Abstand.
    #[test]
    fn marks_sit_at_every_change_and_skip_gaps() {
        let beats = [0.0, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
        let t = timeline_of(
            &[
                (&[48, 52, 55], 0.0, 1.0),     // C
                (&[45, 48, 52], 1.0, 3.0),     // Am
                (&[60], 3.0, 4.0),             // Lücke
                (&[43, 47, 50, 53], 4.0, 6.0), // G7
                (&[43, 47, 50, 53], 6.0, 8.0), // G7 weiter: kein Wechsel
            ],
            &beats,
            4,
        );
        let marks = t.marks(0.0);
        let at: Vec<(f64, &str, bool)> = marks
            .iter()
            .map(|m| (m.time, &*m.name, m.labeled))
            .collect();
        assert_eq!(at, [(0.0, "C", true), (1.0, "Am", true), (4.0, "G7", true)]);
        // Etiketten brauchen 1,5 s Abstand: Am (1 s nach C) bekommt nur die Linie.
        let labeled: Vec<bool> = t.marks(1.5).iter().map(|m| m.labeled).collect();
        assert_eq!(labeled, [true, false, true]);
        // Nach einer Lücke derselbe Akkord: neue Markierung.
        let t = timeline_of(
            &[(C, 0.0, 4.0), (&[60], 4.0, 8.0), (C, 8.0, 12.0)],
            &seconds(12),
            4,
        );
        let times: Vec<f64> = t.marks(0.0).iter().map(|m| m.time).collect();
        assert_eq!(times, [0.0, 8.0]);
        assert!(ChordTimeline::default().marks(0.0).is_empty());
    }

    const C: &[u8] = &[48, 52, 55];
    const C7: &[u8] = &[48, 52, 55, 58];
    const F: &[u8] = &[41, 45, 48];
    const G: &[u8] = &[43, 47, 50];
    const AM: &[u8] = &[45, 48, 52];
    const AS: &[u8] = &[44, 48, 51];
    const AS7: &[u8] = &[44, 48, 51, 54];

    /// Ein Akkord für einen einzelnen Schlag mitten im Takt gilt nicht, der alte klingt weiter.
    #[test]
    fn a_single_beat_inside_a_bar_does_not_count() {
        let t = timeline_of(
            &[(C, 0.0, 2.0), (F, 2.0, 3.0), (C, 3.0, 4.0)],
            &seconds(4),
            4,
        );
        assert_eq!(spans(&t), [(0.0, 4.0, "C")]);
        // Ein-Schlag-Akkord auf Schlag 4 vor dem neuen Takt: auch nicht.
        let t = timeline_of(
            &[(C, 0.0, 3.0), (G, 3.0, 4.0), (AM, 4.0, 8.0)],
            &seconds(8),
            4,
        );
        assert_eq!(spans(&t), [(0.0, 4.0, "C"), (4.0, 8.0, "Am")]);
    }

    /// Zwei Schläge in Folge reichen überall, ein einzelner nur auf Schlag 1.
    #[test]
    fn two_beats_or_the_downbeat_make_a_new_chord() {
        let t = timeline_of(&[(C, 0.0, 2.0), (AM, 2.0, 4.0)], &seconds(4), 4);
        assert_eq!(spans(&t), [(0.0, 2.0, "C"), (2.0, 4.0, "Am")]);
        let t = timeline_of(
            &[(C, 0.0, 4.0), (F, 4.0, 5.0), (G, 5.0, 8.0)],
            &seconds(8),
            4,
        );
        assert_eq!(
            spans(&t),
            [(0.0, 4.0, "C"), (4.0, 5.0, "F"), (5.0, 8.0, "G")]
        );
    }

    /// Nur die Erweiterung wechselt (As ↔ As7): erst ab einem halben Takt, auch auf Schlag 1.
    #[test]
    fn an_extension_change_needs_half_a_bar() {
        // 4/4: As7 für einen Schlag auf Schlag 1 → bleibt As.
        let t = timeline_of(
            &[(AS, 0.0, 4.0), (AS7, 4.0, 5.0), (AS, 5.0, 8.0)],
            &seconds(8),
            4,
        );
        assert_eq!(spans(&t), [(0.0, 8.0, "As")]);
        // Zwei Schläge = halber Takt → As7 gilt.
        let t = timeline_of(&[(AS, 0.0, 2.0), (AS7, 2.0, 4.0)], &seconds(4), 4);
        assert_eq!(spans(&t), [(0.0, 2.0, "As"), (2.0, 4.0, "As7")]);
        // 3/4: halber Takt aufgerundet = 2 Schläge.
        let t = timeline_of(
            &[(C, 0.0, 3.0), (C7, 3.0, 4.0), (C, 4.0, 6.0)],
            &seconds(6),
            3,
        );
        assert_eq!(spans(&t), [(0.0, 6.0, "C")]);
        let t = timeline_of(
            &[(C, 0.0, 3.0), (C7, 3.0, 5.0), (C, 5.0, 6.0)],
            &seconds(6),
            3,
        );
        // C7 gilt (2 Schläge); das letzte C dauert nur einen Schlag, also bleibt C7.
        assert_eq!(spans(&t), [(0.0, 3.0, "C"), (3.0, 6.0, "C7")]);
        // Umkehrung (C → C/E) zählt wie eine Erweiterung.
        let c6 = &[40u8, 48, 55]; // E2 C3 G3 = C/E
        let t = timeline_of(&[(C, 0.0, 3.0), (c6, 3.0, 4.0)], &seconds(4), 4);
        assert_eq!(spans(&t), [(0.0, 4.0, "C")]);
    }

    /// „Kein Akkord“ zählt wie ein Akkord: ein unklarer Schlag unterbricht nicht, zwei schon.
    #[test]
    fn a_short_gap_keeps_the_chord() {
        let t = timeline_of(&[(C, 0.0, 2.0), (C, 3.0, 4.0)], &seconds(4), 4);
        assert_eq!(spans(&t), [(0.0, 4.0, "C")]);
        let t = timeline_of(&[(C, 0.0, 2.0)], &seconds(4), 4);
        assert_eq!(spans(&t), [(0.0, 2.0, "C")]);
        // Am Songanfang: ein Ein-Schlag-Akkord mitten im Takt erscheint nicht.
        let t = timeline_of(&[(C, 1.0, 2.0)], &seconds(4), 4);
        assert!(spans(&t).is_empty());
    }

    /// 2er-Takte (2/4, 6/8 in punktierten Vierteln) sind so ruhig wie 4/4: Schlag 1 allein
    /// reicht nicht, ein Erweiterungswechsel braucht 2 Schläge, nicht nur einen halben Takt.
    #[test]
    fn two_beat_bars_are_as_calm_as_four_four() {
        // Ein Schlag F auf Schlag 1 (Sekunde 4): gilt in 4/4, in 2/4 nicht.
        let chords = [(C, 0.0, 4.0), (F, 4.0, 5.0), (C, 5.0, 8.0)];
        let t = timeline_of(&chords, &seconds(8), 4);
        assert_eq!(
            spans(&t),
            [(0.0, 4.0, "C"), (4.0, 5.0, "F"), (5.0, 8.0, "C")]
        );
        let t = timeline_of(&chords, &seconds(8), 2);
        assert_eq!(spans(&t), [(0.0, 8.0, "C")]);
        // Zwei Schläge reichen auch in 2/4, egal wo.
        let t = timeline_of(&[(C, 0.0, 3.0), (AM, 3.0, 5.0)], &seconds(5), 2);
        assert_eq!(spans(&t), [(0.0, 3.0, "C"), (3.0, 5.0, "Am")]);
        // As → As7 für einen Schlag (= halber 2/4-Takt): reicht nicht, zwei Schläge schon.
        let t = timeline_of(
            &[(AS, 0.0, 2.0), (AS7, 2.0, 3.0), (AS, 3.0, 4.0)],
            &seconds(4),
            2,
        );
        assert_eq!(spans(&t), [(0.0, 4.0, "As")]);
        let t = timeline_of(&[(AS, 0.0, 2.0), (AS7, 2.0, 4.0)], &seconds(4), 2);
        assert_eq!(spans(&t), [(0.0, 2.0, "As"), (2.0, 4.0, "As7")]);
        // Eine Lücke von einem Schlag auf Schlag 1 macht die Anzeige nicht leer.
        let t = timeline_of(&[(C, 0.0, 2.0), (C, 3.0, 4.0)], &seconds(4), 2);
        assert_eq!(spans(&t), [(0.0, 4.0, "C")]);
    }

    const ESM: &[u8] = &[39, 42, 46];
    const H: &[u8] = &[47, 51, 54];
    const B: &[u8] = &[46, 50, 53];
    const A: &[u8] = &[45, 49, 52];

    /// Grundton zuerst: As, As7, As je einen Schlag ergeben zusammen As, auch mitten im Takt.
    #[test]
    fn the_same_root_over_changing_variants_counts_as_one_chord() {
        // 2/4 wie in der Queen-Datei: Esm, dann As–As7–As je ein Schlag, dann wieder Esm.
        let t = timeline_of(
            &[
                (ESM, 0.0, 2.0),
                (AS, 2.0, 3.0),
                (AS7, 3.0, 4.0),
                (AS, 4.0, 5.0),
                (ESM, 5.0, 7.0),
            ],
            &seconds(7),
            2,
        );
        assert_eq!(
            spans(&t),
            [(0.0, 2.0, "Esm"), (2.0, 5.0, "As"), (5.0, 7.0, "Esm")]
        );
        // 4/4, mitten im Takt: As7–As je ein Schlag → As (gemeinsame Grundform).
        let t = timeline_of(
            &[
                (C, 0.0, 1.0),
                (C, 1.0, 2.0),
                (AS7, 2.0, 3.0),
                (AS, 3.0, 4.0),
            ],
            &seconds(4),
            4,
        );
        assert_eq!(spans(&t), [(0.0, 2.0, "C"), (2.0, 4.0, "As")]);
    }

    /// Hält eine Variante allein lang genug, gilt sie selbst (nach der bestehenden Regel).
    #[test]
    fn a_variant_that_holds_long_enough_shows_itself() {
        // As ein Schlag, dann As7 zwei Schläge (4/4, ab Schlag 2): As, dann As7.
        let t = timeline_of(
            &[(C, 0.0, 1.0), (AS, 1.0, 2.0), (AS7, 2.0, 4.0)],
            &seconds(4),
            4,
        );
        assert_eq!(
            spans(&t),
            [(0.0, 1.0, "C"), (1.0, 2.0, "As"), (2.0, 4.0, "As7")]
        );
        // As7 zwei Schläge gleich zu Beginn: As7 direkt.
        let t = timeline_of(
            &[(C, 0.0, 1.0), (AS7, 1.0, 3.0), (AS, 3.0, 4.0)],
            &seconds(4),
            4,
        );
        assert_eq!(spans(&t), [(0.0, 1.0, "C"), (1.0, 4.0, "As7")]);
    }

    /// Gemeinsame Form: Bass nur, wenn alle ihn teilen; ohne gemeinsame Grundform keine.
    #[test]
    fn common_form_of_variants() {
        let beat = |chord| BeatChord {
            from: 0.0,
            to: 1.0,
            chord: Some(chord),
            beat: 2,
            per_bar: 4,
        };
        let c = Chord::new(0, ChordKind::Major);
        let c7 = Chord::new(0, ChordKind::Dom7);
        let name = |cs: &[Chord]| {
            common_form(&cs.iter().map(|&c| beat(c)).collect::<Vec<_>>()).map(|c| c.name())
        };
        assert_eq!(name(&[c, c7, c]).as_deref(), Some("C"));
        assert_eq!(name(&[c.over(4), c7.over(4)]).as_deref(), Some("C/E"));
        assert_eq!(name(&[c.over(4), c7]).as_deref(), Some("C"));
        assert_eq!(
            name(&[
                Chord::new(9, ChordKind::Min7),
                Chord::new(9, ChordKind::Minor)
            ])
            .as_deref(),
            Some("Am")
        );
        assert_eq!(
            name(&[c, Chord::new(0, ChordKind::Minor)]),
            None,
            "Dur/Moll"
        );
        assert_eq!(name(&[c, Chord::new(0, ChordKind::Sus4)]), None);
        // In der Zeitleiste: C–Cm je ein Schlag ist kein Akkord (zwei abgelehnte Schläge).
        let cm: &[u8] = &[48, 51, 55];
        let t = timeline_of(
            &[(F, 0.0, 2.0), (C, 2.0, 3.0), (cm, 3.0, 4.0)],
            &seconds(4),
            4,
        );
        assert_eq!(spans(&t), [(0.0, 3.0, "F")]);
    }

    /// Der alte Akkord überbrückt einen abgelehnten Schlag, ab dem zweiten ist die Anzeige leer,
    /// bis wieder ein Akkord gilt.
    #[test]
    fn a_stale_chord_bridges_only_one_rejected_beat() {
        // 2/4: C, dann H–B–A–B je ein Schlag (wie „easy come, easy go“).
        let t = timeline_of(
            &[
                (C, 0.0, 2.0),
                (H, 2.0, 3.0),
                (B, 3.0, 4.0),
                (A, 4.0, 5.0),
                (B, 5.0, 6.0),
                (F, 6.0, 8.0),
            ],
            &seconds(8),
            2,
        );
        assert_eq!(spans(&t), [(0.0, 3.0, "C"), (6.0, 8.0, "F")]);
        // Eine Lücke („kein Akkord“) und ein fremder Schlag zählen zusammen.
        let t = timeline_of(&[(C, 0.0, 2.0), (G, 3.0, 4.0)], &seconds(4), 2);
        assert_eq!(spans(&t), [(0.0, 3.0, "C")]);
        // Eine andere Variante desselben Grundtons ist kein abgelehnter Schlag.
        let t = timeline_of(
            &[(C, 0.0, 2.0), (C7, 2.0, 3.0), (G, 3.0, 4.0), (C, 4.0, 6.0)],
            &seconds(6),
            2,
        );
        assert_eq!(spans(&t), [(0.0, 6.0, "C")]);
    }

    /// 3/4 bleibt wie bisher: Schlag 1 allein reicht, ein Erweiterungswechsel braucht 2 Schläge.
    #[test]
    fn three_four_keeps_the_downbeat_exception() {
        let t = timeline_of(
            &[(C, 0.0, 3.0), (F, 3.0, 4.0), (G, 4.0, 6.0)],
            &seconds(6),
            3,
        );
        assert_eq!(
            spans(&t),
            [(0.0, 3.0, "C"), (3.0, 4.0, "F"), (4.0, 6.0, "G")]
        );
    }

    /// Ungeglättet bleibt jeder Schlag sichtbar (zum Vergleich und für Tests der Erkennung).
    #[test]
    fn per_beat_is_unsmoothed() {
        let chords = [(C, 0.0, 2.0), (F, 2.0, 3.0), (C, 3.0, 4.0)];
        let t = per_beat_of(&chords, &seconds(4));
        assert_eq!(
            spans(&t),
            [(0.0, 2.0, "C"), (2.0, 3.0, "F"), (3.0, 4.0, "C")]
        );
    }

    /// Ein Akkordwechsel mitten im Schlag: Das Fenster sieht beide Hälften und zeigt lieber
    /// nichts als einen Mischakkord.
    #[test]
    fn a_change_inside_a_beat_does_not_invent_a_chord() {
        let t = per_beat_of(
            &[(&[48, 52, 55], 0.0, 1.5), (&[49, 53, 56], 1.5, 3.0)],
            &[0.0, 1.0, 2.0, 3.0],
        );
        assert_eq!(spans(&t), [(0.0, 1.0, "C"), (2.0, 3.0, "C#")]);
    }

    #[test]
    fn lookup_current_and_next() {
        let t = per_beat_of(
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
