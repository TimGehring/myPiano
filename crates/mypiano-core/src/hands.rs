//! Hände trennen: welche Noten einer Klavierstimme die rechte und welche die linke Hand spielt,
//! und der Übemodus (eine Hand üben, die App spielt die andere).
//!
//! Hände sind **eigene Stimmen** (gleiche Spur und gleicher Kanal, `Voice::hand`), damit alles,
//! was pro Stimme arbeitet (Sehen/Hören, Gains, Warte-Plan, Bibliothek, MIDI-Ausgang), ohne
//! Sonderfall funktioniert. Quellen, in dieser Reihenfolge (siehe [`separate`]):
//! 1. Spuren mit Hand-Namen („Right Hand“, „LH“, „Links“ …) oder „Piano 1“/„Piano 2“,
//! 2. genau eine Klavierstimme: automatische Trennung ([`split_auto`]),
//! 3. als Korrektur zu 2: ein fester Trennpunkt pro Song ([`Song::set_hand_split`]).
//!
//! Rein, ohne Rune und Audio. Siehe `docs/architecture.md` (*Hände trennen*) und
//! [[0016-haende-trennen]].

use crate::practice::CHORD_S;
use crate::song::mix::VoiceMix;
use crate::song::{Song, Voice};

#[cfg(test)]
mod tests;

/// Eine Hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hand {
    Right,
    Left,
}

impl Hand {
    /// Beschriftung auf den Balken.
    pub fn letter(self) -> &'static str {
        match self {
            Hand::Right => "R",
            Hand::Left => "L",
        }
    }

    /// Für Stimmennamen („Klavier · rechts“).
    pub fn label(self) -> &'static str {
        match self {
            Hand::Right => "rechts",
            Hand::Left => "links",
        }
    }

    pub fn other(self) -> Hand {
        match self {
            Hand::Right => Hand::Left,
            Hand::Left => Hand::Right,
        }
    }

    /// Stabiler Name für die Bibliothek (`"right"`, `"left"`).
    pub fn key(self) -> &'static str {
        match self {
            Hand::Right => "right",
            Hand::Left => "left",
        }
    }

    pub fn from_key(key: &str) -> Option<Hand> {
        match key {
            "right" => Some(Hand::Right),
            "left" => Some(Hand::Left),
            _ => None,
        }
    }

    fn index(self) -> usize {
        match self {
            Hand::Right => 0,
            Hand::Left => 1,
        }
    }
}

/// Woher die Trennung kommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandSource {
    /// Zwei Spuren mit Hand-Namen: so übernommen, nicht verstellbar.
    Tracks,
    /// Eine Klavierstimme, automatisch geteilt ([`split_auto`]).
    Auto,
    /// Eine Klavierstimme, fest geteilt: Töne ab dieser MIDI-Nummer rechts, darunter links.
    Split(u8),
}

/// Die beiden Hand-Stimmen eines Songs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hands {
    pub source: HandSource,
    /// Index in `Song::voices`.
    pub right: usize,
    pub left: usize,
}

impl Hands {
    pub fn voice(&self, hand: Hand) -> usize {
        match hand {
            Hand::Right => self.right,
            Hand::Left => self.left,
        }
    }

    /// Lässt sich der Trennpunkt verstellen (eine geteilte Klavierstimme, keine Hand-Spuren)?
    pub fn adjustable(&self) -> bool {
        self.source != HandSource::Tracks
    }

    /// Der manuelle Trennpunkt, `None` bei Automatik und Hand-Spuren.
    pub fn split(&self) -> Option<u8> {
        match self.source {
            HandSource::Split(key) => Some(key),
            _ => None,
        }
    }
}

// ─────────── Quellen ───────────

/// Wörter in Spurnamen, die eine Hand bezeichnen (klein, ohne Punkte: „R.H.“ → „rh“).
const RIGHT_WORDS: [&str; 7] = [
    "right", "rechts", "rechte", "rh", "treble", "upper", "droite",
];
const LEFT_WORDS: [&str; 6] = ["left", "links", "linke", "lh", "lower", "gauche"];

/// Hand, die ein Spurname nennt („Right Hand“, „Piano RH“, „Klavier links“), sonst `None`.
/// Nennt er beide, zählt keine.
pub fn hand_of_name(name: &str) -> Option<Hand> {
    let lower = name.to_lowercase().replace('.', "");
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let right = words.iter().any(|w| RIGHT_WORDS.contains(w));
    let left = words.iter().any(|w| LEFT_WORDS.contains(w));
    match (right, left) {
        (true, false) => Some(Hand::Right),
        (false, true) => Some(Hand::Left),
        _ => None,
    }
}

/// „Piano 1“ → („piano“, 1): Name ohne Endziffer 1 oder 2 (klein, getrimmt).
fn numbered(name: &str) -> Option<(String, u8)> {
    let name = name.trim();
    let digit = match name.chars().last()? {
        '1' => 1,
        '2' => 2,
        _ => return None,
    };
    let base = name[..name.len() - 1].trim_end();
    // „Piano 12“ ist nicht „Piano 1“ + „2“; ohne Basis kein Name.
    if base.is_empty() || base.ends_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Some((base.to_lowercase(), digit))
}

/// Zwei Stimmen, deren Spurnamen die Hände nennen: `(rechts, links)`. `track_names[i]` = Spurname
/// der Stimme `i`, nur wenn ihre Spur genau diese eine Stimme hat (sonst `None`).
fn named_pair(voices: &[Voice], track_names: &[Option<&str>]) -> Option<(usize, usize)> {
    let named = || {
        voices
            .iter()
            .zip(track_names)
            .enumerate()
            .filter(|(_, (v, _))| !v.is_drums())
            .filter_map(|(i, (_, n))| n.map(|n| (i, n)))
    };
    let of = |hand| -> Vec<usize> {
        named()
            .filter(|(_, n)| hand_of_name(n) == Some(hand))
            .map(|(i, _)| i)
            .collect()
    };
    if let ([r], [l]) = (of(Hand::Right).as_slice(), of(Hand::Left).as_slice()) {
        return Some((*r, *l));
    }
    // „Piano 1“ / „Piano 2“: zwei Klavierstimmen mit gleichem Namen bis auf die Endziffer.
    let pianos: Vec<(usize, String, u8)> = named()
        .filter(|(i, _)| voices[*i].is_piano())
        .filter_map(|(i, n)| numbered(n).map(|(base, d)| (i, base, d)))
        .collect();
    let mut pairs = pianos
        .iter()
        .filter(|(_, _, d)| *d == 1)
        .filter_map(|(a, base, _)| {
            let twos: Vec<usize> = pianos
                .iter()
                .filter(|(_, b, d)| *d == 2 && b == base)
                .map(|(i, _, _)| *i)
                .collect();
            (twos.len() == 1).then(|| (*a, twos[0]))
        });
    let (a, b) = pairs.next()?;
    if pairs.next().is_some() {
        return None;
    }
    Some(if voices[a].mean_pitch >= voices[b].mean_pitch {
        (a, b)
    } else {
        (b, a)
    })
}

/// Beim Import: Hände erkennen bzw. bilden (siehe Modul-Doku). `track_names` wie bei
/// [`named_pair`]. Ohne Hände bleibt der Song unverändert (`hands = None`).
pub(crate) fn separate(song: &mut Song, track_names: &[Option<&str>]) {
    if let Some((right, left)) = named_pair(&song.voices, track_names) {
        song.voices[right].hand = Some(Hand::Right);
        song.voices[left].hand = Some(Hand::Left);
        song.hands = Some(Hands {
            source: HandSource::Tracks,
            right,
            left,
        });
        return;
    }
    let pianos: Vec<usize> = (0..song.voices.len())
        .filter(|&i| song.voices[i].is_piano())
        .collect();
    if let [piano] = pianos[..] {
        split_voice(song, piano);
    }
}

/// Stimme `p` in zwei Hand-Stimmen teilen: rechts an ihrer Stelle, links direkt dahinter (die
/// späteren Stimmen rücken um eins), Zuordnung automatisch.
fn split_voice(song: &mut Song, p: usize) {
    let base = song.voices[p].clone();
    let hand_voice = |hand: Hand| Voice {
        name: format!("{} · {}", base.name, hand.label()),
        hand: Some(hand),
        ..base.clone()
    };
    song.voices[p] = hand_voice(Hand::Right);
    song.voices.insert(p + 1, hand_voice(Hand::Left));
    for n in &mut song.notes {
        if n.voice > p {
            n.voice += 1;
        }
    }
    song.hands = Some(Hands {
        source: HandSource::Auto,
        right: p,
        left: p + 1,
    });
    song.assign_hands();
}

impl Song {
    /// Trennpunkt setzen (`Some(key)`: Töne ab `key` rechts) oder zurück zur Automatik
    /// (`None`). Nur bei einer geteilten Klavierstimme; die Stimmen bleiben, nur die Noten
    /// wechseln die Hand. `true`, wenn sich etwas geändert hat.
    pub fn set_hand_split(&mut self, split: Option<u8>) -> bool {
        let Some(hands) = self.hands.filter(Hands::adjustable) else {
            return false;
        };
        let source = split.map_or(HandSource::Auto, HandSource::Split);
        if hands.source == source {
            return false;
        }
        self.hands = Some(Hands { source, ..hands });
        self.assign_hands();
        true
    }

    /// Noten der beiden Hand-Stimmen neu verteilen (nach `hands.source`), Zähler und
    /// mittlere Tonhöhe neu, Noten wieder sortiert.
    fn assign_hands(&mut self) {
        let Some(hands) = self.hands.filter(Hands::adjustable) else {
            return;
        };
        let indices: Vec<usize> = (0..self.notes.len())
            .filter(|&i| {
                let v = self.notes[i].voice;
                v == hands.right || v == hands.left
            })
            .collect();
        let assigned: Vec<Hand> = match hands.source {
            HandSource::Split(key) => indices
                .iter()
                .map(|&i| {
                    if self.notes[i].midi >= key {
                        Hand::Right
                    } else {
                        Hand::Left
                    }
                })
                .collect(),
            _ => split_auto(
                &indices
                    .iter()
                    .map(|&i| {
                        let n = &self.notes[i];
                        HandNote {
                            midi: n.midi,
                            start: n.start_s,
                            end: n.end_s(),
                        }
                    })
                    .collect::<Vec<_>>(),
            ),
        };
        for (&i, &hand) in indices.iter().zip(&assigned) {
            self.notes[i].voice = hands.voice(hand);
        }
        for hand in [Hand::Right, Hand::Left] {
            let v = hands.voice(hand);
            let pitches: Vec<f64> = self
                .notes
                .iter()
                .filter(|n| n.voice == v)
                .map(|n| f64::from(n.midi))
                .collect();
            self.voices[v].note_count = pitches.len();
            self.voices[v].mean_pitch = if pitches.is_empty() {
                0.0
            } else {
                (pitches.iter().sum::<f64>() / pitches.len() as f64) as f32
            };
        }
        self.notes.sort_by(|a, b| {
            a.start_s
                .total_cmp(&b.start_s)
                .then(a.midi.cmp(&b.midi))
                .then(a.voice.cmp(&b.voice))
        });
    }
}

// ─────────── Automatische Trennung ───────────

/// Spannweite einer Hand (Halbtöne, inklusive gehaltener Töne), darüber wird es teuer: eine None.
pub const REACH: u8 = 14;
/// Höchstens so viele Töne pro Hand (inklusive gehaltener), darüber wird es teuer.
pub const FINGERS: usize = 5;
/// Kosten pro Halbton über [`REACH`] und pro Ton über [`FINGERS`].
const OVER_COST: f64 = 10.0;
/// Überkreuzte Hände: fest plus pro Halbton Überlappung.
const CROSS_COST: f64 = 5.0;
const CROSS_PER_SEMITONE: f64 = 2.0;
/// Die Hand lässt gehaltene Töne los, weil die neuen sonst nicht mehr in den Griff passen (das
/// Pedal oder die lange Notendauer der Datei hält sie weiter).
const RELEASE_COST: f64 = 8.0;
/// Eine Anschlag-Gruppe auf beide Hände verteilt (Akkorde bleiben lieber in einer Hand).
const SPLIT_GROUP_COST: f64 = 2.0;
/// Eine Note gilt beim nächsten Anschlag als noch gehalten, wenn sie mindestens so viel
/// später endet (Legato-Überlappungen von ein paar Millisekunden zählen nicht).
const HELD_MIN_S: f64 = 0.02;
/// Länger als so lange nach dem Anschlag bindet eine klingende Note die Hand nicht mehr: Lange
/// Notendauern in MIDI-Dateien sind oft Pedal, die Hand ist längst woanders (ein Bass über 4,8 s
/// in „bohemian rhapsody piano solo“ schob sonst die folgenden Töne der linken Hand nach rechts).
pub const HELD_MAX_S: f64 = 1.0;

/// Bindet eine Note (Beginn, Ende) die Hand beim Anschlag zur Zeit `t` noch?
fn binds(start: f64, end: f64, t: f64) -> bool {
    end - t >= HELD_MIN_S && t - start <= HELD_MAX_S
}
/// Ohne anderes Kriterium: unterhalb von C4 links.
const MIDDLE_C: u8 = 60;

/// Eine Note für [`split_auto`]: Taste, Beginn und Ende in Song-Sekunden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandNote {
    pub midi: u8,
    pub start: f64,
    pub end: f64,
}

/// Zuordnung der Noten einer Klavierstimme zu den Händen (gleiche Reihenfolge wie `notes`).
///
/// Pro Anschlag-Gruppe (Beginne < [`CHORD_S`] nach dem ersten): Jede Teilung „untere k Töne
/// links, Rest rechts“ wird bewertet, zusammen mit der besten Teilung der nächsten Gruppe
/// (Vorausschau um eine), die billigste gewinnt. Kosten: Weg von der letzten
/// Position der Hand (Gedächtnis), Spannweite über [`REACH`] und mehr als [`FINGERS`] Töne
/// (jeweils mit den noch klingenden Tönen der Hand), überkreuzte Hände, eine geteilte Gruppe.
/// Startpositionen: 25.- und 75.-Perzentil der Tonhöhen.
pub fn split_auto(notes: &[HandNote]) -> Vec<Hand> {
    let mut out = vec![Hand::Right; notes.len()];
    if notes.is_empty() {
        return out;
    }
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by(|&a, &b| {
        notes[a]
            .start
            .total_cmp(&notes[b].start)
            .then(notes[a].midi.cmp(&notes[b].midi))
    });
    // Anschlag-Gruppen, in sich nach Tonhöhe sortiert.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut i = 0;
    while i < order.len() {
        let t = notes[order[i]].start;
        let mut j = i;
        while j < order.len() && notes[order[j]].start - t < CHORD_S {
            j += 1;
        }
        let mut group = order[i..j].to_vec();
        group.sort_by_key(|&n| notes[n].midi);
        groups.push(group);
        i = j;
    }
    let mut state = HandState {
        pos: start_positions(notes),
        held: [Vec::new(), Vec::new()],
    };
    for (g, group) in groups.iter().enumerate() {
        let t = notes[group[0]].start;
        state.release(t);
        let pitches: Vec<u8> = group.iter().map(|&n| notes[n].midi).collect();
        let next = groups.get(g + 1);
        // Vorausschau um eine Gruppe: Kosten dieser Teilung plus die beste der nächsten.
        let by_pitch = pitches.iter().filter(|&&p| p < MIDDLE_C).count();
        let k = (0..=pitches.len())
            .map(|k| {
                let mut cost = state.cost(&pitches, k);
                if let Some(next) = next {
                    let mut after = state.clone();
                    after.play(notes, group, k);
                    after.release(notes[next[0]].start);
                    let next_pitches: Vec<u8> = next.iter().map(|&n| notes[n].midi).collect();
                    cost += (0..=next_pitches.len())
                        .map(|k2| after.cost(&next_pitches, k2))
                        .fold(f64::INFINITY, f64::min);
                }
                (cost, k.abs_diff(by_pitch), k)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map_or(0, |(_, _, k)| k);
        for (i, &n) in group.iter().enumerate() {
            out[n] = if i < k { Hand::Left } else { Hand::Right };
        }
        state.play(notes, group, k);
    }
    out
}

/// Was [`split_auto`] über die Hände weiß: letzte Position und noch bindende Töne (Taste,
/// Beginn, Ende), Index wie `Hand::index`.
#[derive(Clone)]
struct HandState {
    pos: [f64; 2],
    held: [Vec<(u8, f64, f64)>; 2],
}

impl HandState {
    /// Töne, die beim Anschlag zur Zeit `t` nicht mehr binden, loslassen.
    fn release(&mut self, t: f64) {
        for h in &mut self.held {
            h.retain(|&(_, start, end)| binds(start, end, t));
        }
    }

    /// Gruppe (nach Tonhöhe sortiert) spielen: die unteren `k` links, der Rest rechts.
    fn play(&mut self, notes: &[HandNote], group: &[usize], k: usize) {
        for (i, &n) in group.iter().enumerate() {
            let hand = if i < k { Hand::Left } else { Hand::Right };
            self.held[hand.index()].push((notes[n].midi, notes[n].start, notes[n].end));
        }
        let pitches: Vec<u8> = group.iter().map(|&n| notes[n].midi).collect();
        if let Some(m) = mean(&pitches[..k]) {
            self.pos[Hand::Left.index()] = m;
        }
        if let Some(m) = mean(&pitches[k..]) {
            self.pos[Hand::Right.index()] = m;
        }
    }

    fn cost(&self, pitches: &[u8], k: usize) -> f64 {
        let held = self
            .held
            .each_ref()
            .map(|h| h.iter().map(|&(p, _, _)| p).collect::<Vec<u8>>());
        split_cost(pitches, k, &self.pos, &held)
    }
}

/// Startpositionen `[rechts, links]`: 75.- und 25.-Perzentil, mindestens 7 Halbtöne auseinander.
fn start_positions(notes: &[HandNote]) -> [f64; 2] {
    let mut pitches: Vec<u8> = notes.iter().map(|n| n.midi).collect();
    pitches.sort_unstable();
    let at = |q: f64| f64::from(pitches[((pitches.len() - 1) as f64 * q).round() as usize]);
    let (mut lo, mut hi) = (at(0.25), at(0.75));
    if hi - lo < 7.0 {
        let mid = (lo + hi) / 2.0;
        lo = mid - 3.5;
        hi = mid + 3.5;
    }
    [hi, lo]
}

fn mean(pitches: &[u8]) -> Option<f64> {
    (!pitches.is_empty())
        .then(|| pitches.iter().map(|&p| f64::from(p)).sum::<f64>() / pitches.len() as f64)
}

/// Tiefster und höchster Ton, `None` ohne Töne.
fn extent(pitches: impl Iterator<Item = u8>) -> Option<(u8, u8)> {
    pitches.fold(None, |acc, p| {
        Some(acc.map_or((p, p), |(lo, hi): (u8, u8)| (lo.min(p), hi.max(p))))
    })
}

fn split_cost(pitches: &[u8], k: usize, pos: &[f64; 2], held: &[Vec<u8>; 2]) -> f64 {
    let (left, right) = pitches.split_at(k);
    let mut cost = 0.0;
    let mut reach: [Option<(u8, u8)>; 2] = [None, None];
    for (hand, group) in [(Hand::Right, right), (Hand::Left, left)] {
        let h = hand.index();
        let with_held = extent(group.iter().chain(&held[h]).copied());
        let Some(m) = mean(group) else {
            reach[h] = with_held;
            continue;
        };
        cost += (m - pos[h]).abs();
        // Was die neuen Töne selbst greifen müssen: über der Spannweite teuer.
        let own = extent(group.iter().copied());
        if let Some((lo, hi)) = own {
            cost += OVER_COST * f64::from((hi - lo).saturating_sub(REACH));
        }
        cost += OVER_COST * group.len().saturating_sub(FINGERS) as f64;
        // Passt es erst mit den gehaltenen Tönen nicht: loslassen (das Pedal hält sie).
        let fits = with_held.is_some_and(|(lo, hi)| hi - lo <= REACH)
            && group.len() + held[h].len() <= FINGERS;
        if fits {
            reach[h] = with_held;
        } else {
            cost += RELEASE_COST;
            reach[h] = own;
        }
    }
    if let (Some((_, left_hi)), Some((right_lo, _))) =
        (reach[Hand::Left.index()], reach[Hand::Right.index()])
        && left_hi >= right_lo
    {
        cost += CROSS_COST + CROSS_PER_SEMITONE * f64::from(left_hi - right_lo);
    }
    if !left.is_empty() && !right.is_empty() {
        cost += SPLIT_GROUP_COST;
    }
    cost
}

/// Trennpunkt, der der aktuellen Zuordnung am besten entspricht (die wenigsten Noten auf der
/// falschen Seite, bei Gleichstand der nächste an C4). Startwert, wenn man von der Automatik
/// auf einen festen Punkt wechselt. `None` ohne verstellbare Hände.
pub fn suggest_split(song: &Song) -> Option<u8> {
    let hands = song.hands.filter(Hands::adjustable)?;
    if let Some(key) = hands.split() {
        return Some(key);
    }
    let notes: Vec<(u8, bool)> = song
        .notes
        .iter()
        .filter(|n| n.voice == hands.right || n.voice == hands.left)
        .map(|n| (n.midi, n.voice == hands.right))
        .collect();
    (21..=108u8).min_by_key(|&key| {
        let wrong = notes
            .iter()
            .filter(|&&(midi, right)| (midi >= key) != right)
            .count();
        (wrong, key.abs_diff(MIDDLE_C))
    })
}

/// Lesbare Übersicht der Trennung (für `--hands` und den Bericht): Quelle, pro Hand Noten,
/// Umfang, Noten auf der „anderen“ Seite von C4, größter gleichzeitiger Griff, dazu Wechsel
/// zwischen den Händen über C4 und der passende feste Trennpunkt.
pub fn report(song: &Song) -> String {
    let Some(hands) = song.hands else {
        return "Hände: keine (kein Klavier oder mehrere ohne Hand-Namen)\n".into();
    };
    let source = match hands.source {
        HandSource::Tracks => "Spuren mit Hand-Namen".to_string(),
        HandSource::Auto => "automatisch".to_string(),
        HandSource::Split(k) => format!("Trennpunkt {}", crate::theory::note_label(k)),
    };
    let mut out = format!("Hände: {source}\n");
    for hand in [Hand::Right, Hand::Left] {
        let v = hands.voice(hand);
        let notes: Vec<&crate::song::Note> = song.notes.iter().filter(|n| n.voice == v).collect();
        let (lo, hi) = notes
            .iter()
            .fold((u8::MAX, 0), |(lo, hi), n| (lo.min(n.midi), hi.max(n.midi)));
        let other_side = notes
            .iter()
            .filter(|n| (n.midi >= MIDDLE_C) != (hand == Hand::Right))
            .count();
        // Griffe über der Spannweite: Anschlag-Gruppen, deren neue Töne in dieser Hand weiter
        // als `REACH` auseinanderliegen (gehaltene Töne darf die Hand loslassen).
        let mut too_wide = 0;
        let mut i = 0;
        while i < notes.len() {
            let t = notes[i].start_s;
            let mut j = i;
            while j < notes.len() && notes[j].start_s - t < CHORD_S {
                j += 1;
            }
            if extent(notes[i..j].iter().map(|n| n.midi)).is_some_and(|(lo, hi)| hi - lo > REACH) {
                too_wide += 1;
            }
            i = j;
        }
        let label = |k: u8| crate::theory::note_label(k);
        out.push_str(&format!(
            "  {}: {} Noten, {}–{}, {} auf der anderen Seite von C4, {} Griffe weiter als {} Halbtöne\n",
            hand.label(),
            notes.len(),
            if notes.is_empty() {
                "–".into()
            } else {
                label(lo)
            },
            if notes.is_empty() {
                "–".into()
            } else {
                label(hi)
            },
            other_side,
            too_wide,
            REACH
        ));
    }
    if let Some(k) = suggest_split(song) {
        let wrong = song
            .notes
            .iter()
            .filter(|n| n.voice == hands.right || n.voice == hands.left)
            .filter(|n| (n.midi >= k) != (n.voice == hands.right))
            .count();
        out.push_str(&format!(
            "  passender fester Trennpunkt: {} ({wrong} Noten wichen davon ab)\n",
            crate::theory::note_label(k)
        ));
    }
    out
}

/// Farbplatz pro Stimme (Index in die Palette der App): Beide Hände teilen sich einen Platz,
/// alle anderen Stimmen bekommen der Reihe nach je einen.
pub fn color_slots(voices: &[Voice]) -> Vec<usize> {
    let mut next = 0;
    let mut hands_slot = None;
    voices
        .iter()
        .map(|v| {
            let fresh = |next: &mut usize| {
                *next += 1;
                *next - 1
            };
            if v.hand.is_some() {
                *hands_slot.get_or_insert_with(|| fresh(&mut next))
            } else {
                fresh(&mut next)
            }
        })
        .collect()
}

// ─────────── Übemodus ───────────

/// Welche Hand geübt wird. Die andere spielt die App mit (blass in der Roll), der Warte-Modus
/// wartet nur auf die geübte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HandMode {
    #[default]
    Both,
    Right,
    Left,
}

impl HandMode {
    /// Reihenfolge im Segment-Control.
    pub const ALL: [HandMode; 3] = [HandMode::Right, HandMode::Left, HandMode::Both];

    pub fn label(self) -> &'static str {
        match self {
            HandMode::Right => "Rechte Hand",
            HandMode::Left => "Linke Hand",
            HandMode::Both => "Beide",
        }
    }

    /// Stabiler Schlüssel fürs UI.
    pub fn key(self) -> &'static str {
        match self {
            HandMode::Right => "hands-right",
            HandMode::Left => "hands-left",
            HandMode::Both => "hands-both",
        }
    }

    /// Die geübte Hand, `None` bei beiden.
    pub fn hand(self) -> Option<Hand> {
        match self {
            HandMode::Right => Some(Hand::Right),
            HandMode::Left => Some(Hand::Left),
            HandMode::Both => None,
        }
    }

    pub fn of(hand: Option<Hand>) -> HandMode {
        match hand {
            Some(Hand::Right) => HandMode::Right,
            Some(Hand::Left) => HandMode::Left,
            None => HandMode::Both,
        }
    }

    /// Zählt diese (sichtbare) Stimme für Warte-Plan und Feedback? Beide: jede, sonst nur die
    /// geübte Hand.
    pub fn waits_for(self, voice: &Voice) -> bool {
        self.hand().is_none_or(|h| voice.hand == Some(h))
    }

    /// Ist das die mitspielende Hand (blass)?
    pub fn accompanies(self, voice: &Voice) -> bool {
        self.hand().is_some_and(|h| voice.hand == Some(h.other()))
    }

    /// Auswahl beim Wählen des Modus, wie ein Preset: die geübte Hand sichtbar mit voller
    /// Lautstärke (stumm bleibt stumm), die andere sichtbar und hörbar im Hintergrund (die App
    /// spielt sie, [`VoiceMix::ACCOMPANYING`]). Beide: beide Hände sichtbar und voll. Andere
    /// Stimmen bleiben, wie sie sind.
    pub fn apply(self, mix: &[VoiceMix], voices: &[Voice]) -> Vec<VoiceMix> {
        mix.iter()
            .zip(voices)
            .map(|(&m, v)| match v.hand {
                None => m,
                Some(_) if self.accompanies(v) => VoiceMix::ACCOMPANYING,
                Some(_) => VoiceMix {
                    visible: true,
                    volume_pct: VoiceMix::FULL_PCT,
                    ..m
                },
            })
            .collect()
    }

    /// Standard-Lautstärken für eine Auswahl ohne gespeicherte Werte (Bibliothek vor Schritt
    /// 16): sichtbar voll, sonst im Hintergrund, die mitspielende Hand im Hintergrund.
    /// Sichtbar und hörbar bleiben.
    pub fn standard_volumes(self, mix: &[VoiceMix], voices: &[Voice]) -> Vec<VoiceMix> {
        mix.iter()
            .zip(voices)
            .map(|(&m, v)| VoiceMix {
                volume_pct: if self.accompanies(v) {
                    VoiceMix::BACKGROUND_PCT
                } else {
                    VoiceMix::standard_pct(m.visible)
                },
                ..m
            })
            .collect()
    }
}
