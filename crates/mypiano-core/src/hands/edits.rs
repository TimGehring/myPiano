//! Korrekturen der Händetrennung: Trennpunkt pro Abschnitt und feste Hand einzelner Noten
//! (Schritt 18, [[0022-trennpunkt-pro-abschnitt]]).
//!
//! Drei Ebenen, die genauere gewinnt: Einzelnote > Abschnitt > global
//! ([`HandSource`](super::HandSource)).
//! „Auto“ heißt überall: das Ergebnis der einen Automatik über die ganze Klavierstimme
//! (`Song::hand_auto`). Die Hand einer Note ist damit eine reine Funktion des gespeicherten
//! Stands, unabhängig von der Reihenfolge der Änderungen; eine Änderung ordnet nur die Noten
//! ihres Bereichs neu zu.

use super::{Hand, Hands, MIDDLE_C};
use crate::song::Song;

/// Toleranz an Abschnittsgrenzen und beim Wiederfinden einer Note (s): Die Bibliothek rundet
/// Zeiten auf Millisekunden, eine Note genau auf dem Taktstrich soll trotzdem im richtigen
/// Abschnitt bleiben.
pub const EDGE_S: f64 = 0.001;

/// Tiefster und höchster Trennpunkt (Tasten A0–C8).
pub const SPLIT_MIN: u8 = 21;
pub const SPLIT_MAX: u8 = 108;

/// Beginnt eine Note bei `t` im Bereich `[start, end)`? Mit [`EDGE_S`] Toleranz, an beiden
/// Enden gleich: Eine Note auf der Grenze gehört zum späteren Abschnitt.
pub fn begins_in(t: f64, start: f64, end: f64) -> bool {
    t >= start - EDGE_S && t < end - EDGE_S
}

/// Ein Abschnitt mit eigener Regel: `split: Some(key)` = Töne ab `key` rechts, `None` =
/// Automatik. Zeiten in Song-Sekunden, `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectionSplit {
    pub start: f64,
    pub end: f64,
    pub split: Option<u8>,
}

impl SectionSplit {
    /// Beginnt eine Note bei `t` in diesem Abschnitt?
    pub fn contains(&self, t: f64) -> bool {
        begins_in(t, self.start, self.end)
    }

    /// Gleicher Bereich (bis auf [`EDGE_S`])?
    pub fn same_span(&self, start: f64, end: f64) -> bool {
        (self.start - start).abs() <= EDGE_S && (self.end - end).abs() <= EDGE_S
    }

    fn valid(&self) -> bool {
        self.end - self.start > EDGE_S
            && self.start.is_finite()
            && self.end.is_finite()
            && self
                .split
                .is_none_or(|k| (SPLIT_MIN..=SPLIT_MAX).contains(&k))
    }
}

/// Feste Hand einer Note, erkannt an Taste und Beginn (±[`EDGE_S`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoteHand {
    pub midi: u8,
    pub start_s: f64,
    pub hand: Hand,
}

impl NoteHand {
    pub fn is(&self, midi: u8, start_s: f64) -> bool {
        self.midi == midi && (self.start_s - start_s).abs() <= EDGE_S
    }
}

/// Alle Korrekturen eines Songs. `sections` sortiert und ohne Überlappung, `notes` nach
/// Beginn und Taste sortiert, ohne Doppelte (siehe [`HandEdits::normalized`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HandEdits {
    pub sections: Vec<SectionSplit>,
    pub notes: Vec<NoteHand>,
}

impl HandEdits {
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty() && self.notes.is_empty()
    }

    /// Der Abschnitt, in dem eine Note bei `t` beginnt.
    pub fn section_at(&self, t: f64) -> Option<&SectionSplit> {
        self.sections.iter().find(|s| s.contains(t))
    }

    /// Der Abschnitt genau über `[start, end)` (bis auf [`EDGE_S`]).
    pub fn exact(&self, start: f64, end: f64) -> Option<&SectionSplit> {
        self.sections.iter().find(|s| s.same_span(start, end))
    }

    /// Feste Hand der Note mit Taste `midi` und Beginn `start_s`.
    pub fn note(&self, midi: u8, start_s: f64) -> Option<Hand> {
        self.notes
            .iter()
            .find(|n| n.is(midi, start_s))
            .map(|n| n.hand)
    }

    /// Gibt es in `[start, end)` eine Korrektur (ein Abschnitt, der hineinreicht, oder eine
    /// Einzelnote, die darin beginnt)?
    pub fn touches(&self, start: f64, end: f64) -> bool {
        self.sections
            .iter()
            .any(|s| s.end - EDGE_S > start && s.start < end - EDGE_S)
            || self.notes.iter().any(|n| begins_in(n.start_s, start, end))
    }

    /// Aufgeräumt (z. B. nach dem Laden): ungültige Einträge weg, Abschnitte in der gegebenen
    /// Reihenfolge übereinandergelegt (spätere gewinnen), Einzelnoten ohne Doppelte (die
    /// spätere gewinnt), beides sortiert.
    pub fn normalized(self) -> HandEdits {
        let mut out = HandEdits::default();
        for s in self.sections.into_iter().filter(SectionSplit::valid) {
            out.set_section(s);
        }
        for n in self.notes {
            if (SPLIT_MIN..=SPLIT_MAX).contains(&n.midi) && n.start_s.is_finite() {
                out.set_note(n.midi, n.start_s, Some(n.hand));
            }
        }
        out
    }

    /// `[start, end)` aus allen Abschnitten herausschneiden (kürzen bzw. teilen).
    fn cut(&mut self, start: f64, end: f64) {
        let mut kept = Vec::with_capacity(self.sections.len() + 1);
        for s in self.sections.drain(..) {
            let before = SectionSplit {
                end: s.end.min(start),
                ..s
            };
            let after = SectionSplit {
                start: s.start.max(end),
                ..s
            };
            if s.end <= start || s.start >= end {
                kept.push(s);
                continue;
            }
            kept.extend([before, after].into_iter().filter(SectionSplit::valid));
        }
        self.sections = kept;
    }

    /// Abschnitt setzen: Er überlagert, was in seinem Bereich lag (alte Abschnitte werden
    /// gekürzt oder geteilt). Einzelnoten bleiben.
    pub fn set_section(&mut self, section: SectionSplit) {
        if !section.valid() {
            return;
        }
        self.cut(section.start, section.end);
        self.sections.push(section);
        self.sections.sort_by(|a, b| a.start.total_cmp(&b.start));
    }

    /// Alle Korrekturen in `[start, end)` entfernen: Abschnitte gekürzt bzw. geteilt,
    /// Einzelnoten, die darin beginnen, weg.
    pub fn clear(&mut self, start: f64, end: f64) {
        self.cut(start, end);
        self.notes.retain(|n| !begins_in(n.start_s, start, end));
    }

    /// Feste Hand einer Note setzen (`None`: Eintrag weg).
    pub fn set_note(&mut self, midi: u8, start_s: f64, hand: Option<Hand>) {
        self.notes.retain(|n| !n.is(midi, start_s));
        if let Some(hand) = hand {
            self.notes.push(NoteHand {
                midi,
                start_s,
                hand,
            });
            self.notes
                .sort_by(|a, b| a.start_s.total_cmp(&b.start_s).then(a.midi.cmp(&b.midi)));
        }
    }
}

/// Hand nach einer Regel (`Some(key)`: ab `key` rechts, `None`: Automatik).
fn by_rule(split: Option<u8>, midi: u8, auto: Hand) -> Hand {
    match split {
        Some(key) if midi >= key => Hand::Right,
        Some(_) => Hand::Left,
        None => auto,
    }
}

impl Song {
    fn adjustable_hands(&self) -> Option<Hands> {
        self.hands.filter(Hands::adjustable)
    }

    /// Hand der Note `i` (Index in `notes`) nach Abschnitt bzw. globaler Regel, ohne ihre
    /// Einzelkorrektur. `auto`: ihr Ergebnis der Automatik.
    fn rule_hand(&self, hands: Hands, i: usize, auto: Hand) -> Hand {
        let n = &self.notes[i];
        let split = match self.hand_edits.section_at(n.start_s) {
            Some(section) => section.split,
            None => hands.split(),
        };
        by_rule(split, n.midi, auto)
    }

    /// Hand-Noten neu zuordnen, nur die, die in `range` beginnen (`None`: alle). Danach Zähler
    /// und mittlere Tonhöhe der beiden Hand-Stimmen neu. Die Reihenfolge von `notes` bleibt
    /// (nur `voice` ändert sich), damit die Indizes in `hand_auto` gültig bleiben.
    pub(crate) fn reassign_hands(&mut self, range: Option<(f64, f64)>) {
        let Some(hands) = self.adjustable_hands() else {
            return;
        };
        let auto = self.hand_auto.clone();
        // `hand_auto` ist nach Index sortiert, `notes` nach Beginn: Der Bereich ist ein
        // zusammenhängendes Stück.
        let (from, to) = match range {
            Some((start, end)) => (
                auto.partition_point(|&(i, _)| self.notes[i].start_s < start - EDGE_S),
                auto.partition_point(|&(i, _)| self.notes[i].start_s < end - EDGE_S),
            ),
            None => (0, auto.len()),
        };
        for &(i, auto_hand) in &auto[from..to] {
            let n = &self.notes[i];
            let hand = self
                .hand_edits
                .note(n.midi, n.start_s)
                .unwrap_or_else(|| self.rule_hand(hands, i, auto_hand));
            self.notes[i].voice = hands.voice(hand);
        }
        for hand in [Hand::Right, Hand::Left] {
            let v = hands.voice(hand);
            let (count, sum) = auto
                .iter()
                .map(|&(i, _)| &self.notes[i])
                .filter(|n| n.voice == v)
                .fold((0usize, 0.0f64), |(c, s), n| (c + 1, s + f64::from(n.midi)));
            self.voices[v].note_count = count;
            self.voices[v].mean_pitch = if count == 0 {
                0.0
            } else {
                (sum / count as f64) as f32
            };
        }
    }

    /// Eigener Trennpunkt für `[start, end)` (`None`: Automatik in diesem Abschnitt). Er
    /// überlagert ältere Abschnitte in seinem Bereich; nur die Noten, die darin beginnen,
    /// werden neu zugeordnet. `true`, wenn sich etwas geändert hat.
    pub fn set_section_split(&mut self, start: f64, end: f64, split: Option<u8>) -> bool {
        if self.adjustable_hands().is_none() {
            return false;
        }
        let section = SectionSplit { start, end, split };
        if !section.valid() || self.hand_edits.exact(start, end) == Some(&section) {
            return false;
        }
        self.hand_edits.set_section(section);
        self.reassign_hands(Some((start, end)));
        true
    }

    /// Alle Korrekturen in `[start, end)` zurücksetzen: Abschnitte gekürzt bzw. geteilt,
    /// Einzelnoten weg. Die Noten dort folgen wieder der globalen Regel. `true`, wenn es dort
    /// etwas gab.
    pub fn clear_section(&mut self, start: f64, end: f64) -> bool {
        if self.adjustable_hands().is_none() || !self.hand_edits.touches(start, end) {
            return false;
        }
        // Ein Abschnitt, der nur hineinragt, ändert sich nur im Bereich.
        self.hand_edits.clear(start, end);
        self.reassign_hands(Some((start, end)));
        true
    }

    /// Der Abschnitt, in dem eine Note bei `t` beginnen würde.
    pub fn section_split_at(&self, t: f64) -> Option<SectionSplit> {
        self.hand_edits.section_at(t).copied()
    }

    /// Note `i` (Index in `notes`) in die andere Hand. Ist das die Hand, die Abschnitt bzw.
    /// globale Regel ohnehin gäben (zweiter Klick), fällt die Einzelkorrektur weg. `false` für
    /// Noten außerhalb der Klavierstimme.
    pub fn toggle_note_hand(&mut self, i: usize) -> bool {
        let Some(hands) = self.adjustable_hands() else {
            return false;
        };
        let Some(k) = self.hand_auto.iter().position(|&(j, _)| j == i) else {
            return false;
        };
        let n = self.notes[i].clone();
        let current = if n.voice == hands.right {
            Hand::Right
        } else {
            Hand::Left
        };
        let target = current.other();
        let rule = self.rule_hand(hands, i, self.hand_auto[k].1);
        self.hand_edits
            .set_note(n.midi, n.start_s, (target != rule).then_some(target));
        self.reassign_hands(Some((n.start_s, n.start_s + 2.0 * EDGE_S)));
        true
    }

    /// Hat Note `i` eine Einzelkorrektur?
    pub fn note_hand_edited(&self, i: usize) -> bool {
        self.adjustable_hands().is_some()
            && self
                .notes
                .get(i)
                .is_some_and(|n| self.hand_edits.note(n.midi, n.start_s).is_some())
    }

    /// Alle Korrekturen ersetzen (Laden aus der Bibliothek), aufgeräumt
    /// ([`HandEdits::normalized`]). `true`, wenn sich etwas geändert hat.
    pub fn set_hand_edits(&mut self, edits: HandEdits) -> bool {
        if self.adjustable_hands().is_none() {
            return false;
        }
        let edits = edits.normalized();
        if edits == self.hand_edits {
            return false;
        }
        self.hand_edits = edits;
        self.reassign_hands(None);
        true
    }
}

/// Trennpunkt, der zu den gegebenen Noten (Taste, rechts?) am besten passt: die wenigsten auf
/// der falschen Seite, bei Gleichstand der nächste an C4.
pub(super) fn best_split(notes: impl Iterator<Item = (u8, bool)> + Clone) -> u8 {
    (SPLIT_MIN..=SPLIT_MAX)
        .min_by_key(|&key| {
            let wrong = notes
                .clone()
                .filter(|&(midi, right)| (midi >= key) != right)
                .count();
            (wrong, key.abs_diff(MIDDLE_C))
        })
        .unwrap_or(MIDDLE_C)
}

/// Startwert für −/+ in `[start, end)`: der eigene Trennpunkt des Abschnitts genau über dem
/// Bereich, sonst der, der der aktuellen Zuordnung der dort beginnenden Noten am besten
/// entspricht; ohne Noten dort der globale (bzw. [`super::suggest_split`]). `None` ohne
/// verstellbare Hände.
pub fn suggest_split_in(song: &Song, start: f64, end: f64) -> Option<u8> {
    let hands = song.adjustable_hands()?;
    if let Some(key) = song.hand_edits.exact(start, end).and_then(|s| s.split) {
        return Some(key);
    }
    let notes = song
        .hand_auto
        .iter()
        .map(|&(i, _)| &song.notes[i])
        .filter(|n| begins_in(n.start_s, start, end))
        .map(|n| (n.midi, n.voice == hands.right));
    if notes.clone().next().is_none() {
        return super::suggest_split(song);
    }
    Some(best_split(notes))
}

/// Wie viele Noten in `[start, end)` hätten mit dem Trennpunkt `key` eine andere Hand als
/// jetzt? Für den Bericht (Rock-Teil von Bohemian Rhapsody).
pub fn changed_by_split(song: &Song, start: f64, end: f64, key: u8) -> usize {
    let Some(hands) = song.adjustable_hands() else {
        return 0;
    };
    song.hand_auto
        .iter()
        .map(|&(i, _)| &song.notes[i])
        .filter(|n| begins_in(n.start_s, start, end))
        .filter(|n| (n.midi >= key) != (n.voice == hands.right))
        .count()
}
