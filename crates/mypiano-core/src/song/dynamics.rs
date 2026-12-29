//! Dynamik für die Anzeige: Stufe pro Note und Erkennung „flacher“ Dateien (siehe
//! `docs/design/dynamics.md`).
//!
//! Rein, beim Bauen der Roll berechnet. Gerechnet wird in dB, wie rustysynth die Velocity hört
//! (Gain = 40·log₁₀(v/127)), damit „kaum Unterschied“ auch klanglich kaum einer ist.

use std::collections::BTreeMap;

use super::Song;

/// Stufen 0 (leise) bis `LEVELS - 1` (laut), etwa pp, p, mf, f, ff.
pub const LEVELS: u8 = 5;
/// Mittlere Stufe: so sieht eine Note ohne Dynamik-Anzeige aus.
pub const MID_LEVEL: u8 = LEVELS / 2;
/// Unter dieser Streuung der Takt-Mediane (p90 − p10) gilt eine Stimme als flach.
pub const FLAT_DB: f64 = 3.0;
/// Eine Note so weit über dem Median ihres Takts ist betont …
pub const ACCENT_DB: f64 = 6.0;
/// … und ab diesem Anteil betonter Noten ist die Stimme nicht flach, auch wenn die Takte
/// gleich laut sind.
pub const ACCENT_SHARE: f64 = 0.05;
/// So weit vom Median ihres Takts weg zeigt eine Note ihre eigene Stufe, sonst die des Takts.
/// Sonst flackerten kleine Schwankungen (34 gegen 36) über eine Stufengrenze.
pub const OWN_LEVEL_DB: f64 = 3.0;
/// Ohne Taktraster: Fenster statt Takten.
const WINDOW_S: f64 = 2.0;

/// Velocity in dB relativ zu 127, wie rustysynth sie in Lautstärke umsetzt.
pub fn velocity_db(velocity: u8) -> f64 {
    40.0 * (f64::from(velocity.clamp(1, 127)) / 127.0).log10()
}

/// Stufe pro Note (Index wie `Song::notes`), `None` in flachen Stimmen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dynamics {
    levels: Vec<Option<u8>>,
}

impl Dynamics {
    /// Wertet den Song aus. Die beiden Hände einer Klavierstimme bilden eine Gruppe (die meist
    /// leisere linke Hand soll nicht auf dieselbe Helligkeit hochgerechnet werden), sonst jede
    /// Stimme für sich. Pro Gruppe:
    /// - **flach**, wenn die Takt-Mediane (in dB) um weniger als [`FLAT_DB`] streuen (p90 − p10)
    ///   und weniger als [`ACCENT_SHARE`] der Noten betont sind (≥ [`ACCENT_DB`] über dem
    ///   Median ihres Takts). Takt-Mediane, damit zufällige Schwankungen pro Note („Humanize“)
    ///   als flach gelten, ein Crescendo über Takte aber nicht. Mit nur einem Takt zählen die
    ///   Noten selbst.
    /// - sonst Stufe = Lage zwischen p5 und p95 der Gruppe, linear in dB, auf [`LEVELS`] gerundet.
    ///   Gemessen wird der Median des Takts, außer die Note weicht um [`OWN_LEVEL_DB`] oder mehr
    ///   davon ab (betont oder zurückgenommen).
    pub fn analyze(song: &Song) -> Dynamics {
        let group_of = |voice: usize| match song.hands {
            Some(h) if voice == h.left => h.right,
            _ => voice,
        };
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, n) in song.notes.iter().enumerate() {
            groups.entry(group_of(n.voice)).or_default().push(i);
        }
        let mut levels = vec![None; song.notes.len()];
        for notes in groups.values() {
            let db: Vec<f64> = notes
                .iter()
                .map(|&i| velocity_db(song.notes[i].velocity))
                .collect();
            let medians = bar_medians(song, notes, &db);
            if is_flat(song, notes, &db, &medians) {
                continue;
            }
            let mut sorted = db.clone();
            sorted.sort_by(f64::total_cmp);
            let (lo, hi) = (quantile(&sorted, 0.05), quantile(&sorted, 0.95));
            for (&i, &d) in notes.iter().zip(&db) {
                let bar = medians[&bar_at(song, song.notes[i].start_s)];
                let d = if (d - bar).abs() >= OWN_LEVEL_DB {
                    d
                } else {
                    bar
                };
                let t = if hi > lo {
                    ((d - lo) / (hi - lo)).clamp(0.0, 1.0)
                } else {
                    0.5
                };
                levels[i] = Some((t * f64::from(LEVELS - 1)).round() as u8);
            }
        }
        Dynamics { levels }
    }

    /// Stufe der Note `index` (in `Song::notes`), `None` in einer flachen Stimme.
    pub fn level(&self, index: usize) -> Option<u8> {
        self.levels.get(index).copied().flatten()
    }

    /// Keine Stimme hat Dynamik: Die Anzeige bleibt ganz weg.
    pub fn is_flat(&self) -> bool {
        self.levels.iter().all(Option::is_none)
    }
}

/// Nächster Rang (`sorted` aufsteigend, nicht leer).
fn quantile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    quantile(values, 0.5)
}

/// Takt der Zeit `t` (Taktraster des Songs, sonst [`WINDOW_S`]-Fenster).
fn bar_at(song: &Song, t: f64) -> u32 {
    let i = song.beats.partition_point(|b| b.time_s <= t);
    match i.checked_sub(1).and_then(|i| song.beats.get(i)) {
        Some(b) => b.bar,
        None if song.beats.is_empty() => (t.max(0.0) / WINDOW_S) as u32,
        None => 0,
    }
}

/// Median (dB) pro Takt.
fn bar_medians(song: &Song, notes: &[usize], db: &[f64]) -> BTreeMap<u32, f64> {
    let mut bars: BTreeMap<u32, Vec<f64>> = BTreeMap::new();
    for (&i, &d) in notes.iter().zip(db) {
        bars.entry(bar_at(song, song.notes[i].start_s))
            .or_default()
            .push(d);
    }
    bars.iter_mut()
        .map(|(&bar, values)| (bar, median(values)))
        .collect()
}

fn is_flat(song: &Song, notes: &[usize], db: &[f64], medians: &BTreeMap<u32, f64>) -> bool {
    let mut spread_of: Vec<f64> = if medians.len() >= 2 {
        medians.values().copied().collect()
    } else {
        db.to_vec()
    };
    spread_of.sort_by(f64::total_cmp);
    let spread = quantile(&spread_of, 0.9) - quantile(&spread_of, 0.1);
    let accents = notes
        .iter()
        .zip(db)
        .filter(|&(&i, &d)| d - medians[&bar_at(song, song.notes[i].start_s)] >= ACCENT_DB)
        .count();
    spread < FLAT_DB && (accents as f64) < ACCENT_SHARE * notes.len() as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::{Beat, Note, SongInfo, Voice};

    /// Eine Stimme, eine Note pro Sekunde mit diesen Velocities; Takt = 4 Noten (4 s).
    fn song(velocities: &[u8]) -> Song {
        let mut s = Song::empty();
        s.info = SongInfo::default();
        s.voices = vec![Voice::for_test(0, 0, velocities.len())];
        s.notes = velocities
            .iter()
            .enumerate()
            .map(|(i, &velocity)| Note {
                midi: 60,
                start_s: i as f64,
                duration_s: 0.5,
                velocity,
                voice: 0,
                channel: 0,
            })
            .collect();
        s.beats = (0..velocities.len() as u32)
            .map(|i| Beat {
                time_s: f64::from(i),
                bar: i / 4 + 1,
                beat: i % 4 + 1,
                per_bar: 4,
            })
            .collect();
        s.duration_s = velocities.len() as f64;
        s
    }

    #[test]
    fn velocity_in_db_like_rustysynth() {
        assert_eq!(velocity_db(127), 0.0);
        assert!((velocity_db(64) + 11.9).abs() < 0.1);
        assert_eq!(velocity_db(0), velocity_db(1), "0 wie 1");
    }

    /// Ein einziger Wert, „Humanize“ (±8 pro Note um 100) und eine Stimme fast nur bei 110–125
    /// (wie Bohemian Rhapsody) sind flach.
    #[test]
    fn constant_humanized_and_narrow_files_are_flat() {
        assert!(Dynamics::analyze(&song(&[80; 16])).is_flat());
        let humanized: Vec<u8> = (0..32).map(|i| [92, 108, 100, 96, 104][i % 5]).collect();
        assert!(Dynamics::analyze(&song(&humanized)).is_flat());
        let narrow: Vec<u8> = (0..32).map(|i| [114, 122, 123, 119, 18][i % 5]).collect();
        let d = Dynamics::analyze(&song(&narrow));
        assert!(
            d.is_flat(),
            "ein leiser Ausreißer pro Takt macht noch keine Dynamik"
        );
        assert_eq!(d.level(0), None);
    }

    /// Crescendo über Takte: Stufen von 0 bis 4, nie fallend.
    #[test]
    fn a_crescendo_rises_through_all_levels() {
        let cresc: Vec<u8> = (0..16).map(|i| 30 + 5 * i as u8).collect();
        let d = Dynamics::analyze(&song(&cresc));
        let levels: Vec<u8> = (0..16).map(|i| d.level(i).unwrap()).collect();
        assert!(levels.windows(2).all(|w| w[0] <= w[1]), "{levels:?}");
        assert_eq!((levels[0], levels[15]), (0, LEVELS - 1));
    }

    /// Gleich laute Takte mit betonter Eins: nicht flach, die Einsen sind lauter.
    #[test]
    fn accents_in_even_bars_count() {
        let accents: Vec<u8> = (0..16).map(|i| if i % 4 == 0 { 115 } else { 60 }).collect();
        let d = Dynamics::analyze(&song(&accents));
        assert!(!d.is_flat());
        assert!(d.level(0) > d.level(1));
    }

    /// Ohne Taktraster zählen 2-s-Fenster.
    #[test]
    fn without_beats_windows_stand_in_for_bars() {
        let mut s = song(&(0..16).map(|i| 30 + 5 * i as u8).collect::<Vec<_>>());
        s.beats.clear();
        assert!(!Dynamics::analyze(&s).is_flat());
    }

    fn load(name: &str) -> Song {
        let path = format!("{}/../../assets/midi/{name}", env!("CARGO_MANIFEST_DIR"));
        Song::load(&path).unwrap_or_else(|e| panic!("{name}: {e:?}"))
    }

    /// Eigene Testdatei: Klavier (beide Hände eine Gruppe) mit Dynamik, Streicher flach.
    #[test]
    fn test_dynamics_mid_has_levels_on_the_piano_only() {
        let song = load("test-dynamics.mid");
        let d = Dynamics::analyze(&song);
        let hands = song.hands.unwrap();
        let levels = |voice: usize| -> Vec<Option<u8>> {
            song.notes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.voice == voice)
                .map(|(i, _)| d.level(i))
                .collect()
        };
        let right = levels(hands.right);
        assert!(right.iter().all(Option::is_some));
        let cresc: Vec<u8> = right[..16].iter().flatten().copied().collect();
        assert!(cresc.windows(2).all(|w| w[0] <= w[1]), "{cresc:?}");
        assert!(cresc[0] <= 1 && cresc[15] == LEVELS - 1, "{cresc:?}");
        let pp = &right[48..];
        assert!(
            pp.iter().all(|l| *l == pp[0] && *l <= Some(1)),
            "pp ruhig: {pp:?}"
        );
        assert!(right[32] > right[33], "betonte Eins");
        let left = levels(hands.left);
        assert!(
            left.iter().all(Option::is_some),
            "linke Hand in derselben Gruppe"
        );
        assert!(
            left[0] < Some(LEVELS - 1),
            "links leiser, nicht hochgerechnet"
        );
        assert!(
            levels(3 - hands.right - hands.left)
                .iter()
                .all(Option::is_none)
        );
        assert!(!d.is_flat());
    }

    /// Die beiden Testdateien ohne Dynamik und die Klavier-Hände von Bohemian Rhapsody (fast nur
    /// 114–123) sind flach, das Piano Solo (immer 50) ganz.
    #[test]
    #[cfg_attr(
        not(private_midi),
        ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
    )]
    fn real_files_without_dynamics_are_flat() {
        assert!(Dynamics::analyze(&load("test.mid")).is_flat());
        assert!(Dynamics::analyze(&load("test-format0.mid")).is_flat());
        assert!(Dynamics::analyze(&load("bohemian rhapsody piano solo.mid")).is_flat());
        let boh = load("Queen - Bohemian Rhapsody.mid");
        let d = Dynamics::analyze(&boh);
        let hands = boh.hands.unwrap();
        for (i, n) in boh.notes.iter().enumerate() {
            if n.voice == hands.right || n.voice == hands.left {
                assert_eq!(d.level(i), None, "Klavier flach");
            }
        }
        let dynamic: Vec<&str> = boh
            .voices
            .iter()
            .enumerate()
            .filter(|(v, _)| {
                boh.notes
                    .iter()
                    .enumerate()
                    .any(|(i, n)| n.voice == *v && d.level(i).is_some())
            })
            .map(|(_, voice)| voice.name.as_str())
            .collect();
        eprintln!("Stimmen mit Dynamik: {dynamic:?}");
    }
}
