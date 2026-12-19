//! Vorzähler: ein Bereich der Song-Zeitachse vor der Startstelle, in dem die Song-Noten stumm
//! sind und ein Holzblock klickt (siehe [[0018-vorzaehler-und-tempo-steigern]]).

use crate::song::Beat;

use super::LoopSpan;

/// MIDI-Kanal der Klicks (Kanal 10, Index 9: rustysynth spielt dort das Drum-Kit).
pub const CLICK_CHANNEL: u8 = 9;
/// Eins des Takts: GM-Schlagzeug 76, Hi Wood Block.
pub const CLICK_ACCENT_KEY: u8 = 76;
/// Übrige Schläge: GM-Schlagzeug 77, Low Wood Block.
pub const CLICK_KEY: u8 = 77;
pub const CLICK_ACCENT_VELOCITY: u8 = 127;
pub const CLICK_VELOCITY: u8 = 90;

/// Ein Takt Vorzähler höchstens so viele Schläge (12/4 o. ä.); mehr sind Unsinn.
const MAX_PER_BAR: u32 = 16;

/// Zwei Zeiten gelten als gleich (Startstelle auf einem Schlag).
const SAME_S: f64 = 1e-6;

/// Vorzähler: `[start, end)` liegt direkt vor der Startstelle `end`. Klicks bei
/// `first + k × beat` für `k < count`, Schlagnummer des ersten `first_beat` (ab 1). Eine
/// Rechenvorschrift statt einer Liste: `Copy`, echtzeitsicher, passt in einen `Command`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CountIn {
    pub start: f64,
    pub end: f64,
    /// Song-Sekunden pro Schlag.
    pub beat: f64,
    /// Zeit des ersten Klicks (≥ `start`).
    pub first: f64,
    pub count: u32,
    pub first_beat: u32,
    pub per_bar: u32,
}

/// Ein Klick des Vorzählers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Click {
    pub time: f64,
    /// Schlag im Takt ab 1 (1 = betont).
    pub beat: u32,
}

impl Click {
    pub fn key(&self) -> u8 {
        if self.beat == 1 {
            CLICK_ACCENT_KEY
        } else {
            CLICK_KEY
        }
    }

    pub fn velocity(&self) -> u8 {
        if self.beat == 1 {
            CLICK_ACCENT_VELOCITY
        } else {
            CLICK_VELOCITY
        }
    }
}

impl CountIn {
    /// `bars` Takte vor `at`, mit Taktart und Schlaglänge des Schlags, in dem `at` liegt (also
    /// im Tempo, das danach gespielt wird). Die Klicks liegen auf dem rückwärts verlängerten
    /// Raster, so läuft der Puls ohne Versatz in die Musik weiter. `None` ohne Raster oder bei
    /// `bars == 0`.
    pub fn before(beats: &[Beat], at: f64, bars: u32) -> Option<CountIn> {
        if bars == 0 || beats.len() < 2 || !at.is_finite() {
            return None;
        }
        // Der Schlag, in dem `at` liegt (vor dem ersten: der erste, hinter dem Raster: der letzte
        // volle).
        let i = beats
            .partition_point(|b| b.time_s <= at + SAME_S)
            .saturating_sub(1)
            .min(beats.len() - 2);
        let here = beats[i];
        let beat = beats[i + 1].time_s - here.time_s;
        if beat <= 0.0 {
            return None;
        }
        let per_bar = here.per_bar.clamp(1, MAX_PER_BAR);
        let count = bars.min(2) * per_bar;
        let lead = f64::from(count) * beat;
        let start = at - lead;
        // Rasterpunkt am Schlagbeginn (oder genau an `at`, wenn `at` auf ihm liegt).
        let grid = if (at - here.time_s).abs() <= SAME_S {
            at
        } else {
            here.time_s
        };
        // k Schläge vor `grid`, so viele, dass der erste ≥ start liegt (bei grid = at genau
        // `count`, sonst `count − 1`).
        let back = ((grid - start) / beat + SAME_S).floor() as u32;
        let first = grid - f64::from(back) * beat;
        let here_beat = here.beat.clamp(1, per_bar) - 1;
        let first_beat = (here_beat + per_bar * 4 - back % (per_bar * 4)) % per_bar + 1;
        Some(CountIn {
            start,
            end: at,
            beat,
            first,
            count,
            first_beat,
            per_bar,
        })
    }

    /// Vorlauf in Song-Sekunden.
    pub fn lead(&self) -> f64 {
        self.end - self.start
    }

    pub fn contains(&self, t: f64) -> bool {
        (self.start..self.end).contains(&t)
    }

    /// Der `k`-te Klick.
    pub fn click(&self, k: u32) -> Option<Click> {
        (k < self.count).then(|| Click {
            time: self.first + f64::from(k) * self.beat,
            beat: (self.first_beat - 1 + k) % self.per_bar + 1,
        })
    }

    /// Index des ersten Klicks bei oder nach `t`.
    pub fn click_index_at(&self, t: f64) -> u32 {
        if t <= self.first {
            return 0;
        }
        (((t - self.first) / self.beat - SAME_S).ceil() as u32).min(self.count)
    }

    pub fn clicks(&self) -> impl Iterator<Item = Click> + '_ {
        (0..self.count).filter_map(|k| self.click(k))
    }

    /// Derselbe Vorzähler vor `at` statt vor `end` (verschoben, gleiche Schläge).
    pub fn moved_to(&self, at: f64) -> CountIn {
        let d = at - self.end;
        CountIn {
            start: self.start + d,
            end: at,
            first: self.first + d,
            ..*self
        }
    }
}

/// Wohin Pause die Position setzt: Im Vorzähler (einmal vor der Startstelle oder vor A eines
/// Loops mit Vorzähler) an dessen Ende, damit keine Position im Vorlauf (und nie eine
/// negative) stehen bleibt; ein neues Play zählt dann wieder vor. Sonst unverändert.
pub fn pause_target(pos: f64, once: Option<CountIn>, looping: Option<LoopSpan>) -> f64 {
    if let Some(c) = once.filter(|c| c.contains(pos)) {
        return c.end;
    }
    if let Some(c) = looping.and_then(|l| l.count_in).filter(|c| c.contains(pos)) {
        return c.end;
    }
    pos.max(0.0)
}

/// Vorzähler-Einstellung pro Song.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CountInSettings {
    /// 0 = aus, 1 oder 2 Takte.
    pub bars: u32,
    /// Auch vor jedem Loop-Durchlauf (sonst nur vor der Startstelle).
    pub each_pass: bool,
}

impl CountInSettings {
    pub const MAX_BARS: u32 = 2;

    pub fn on(&self) -> bool {
        self.bars > 0
    }

    /// Vorzähler beim Start an der Stelle `at`.
    pub fn before(&self, beats: &[Beat], at: f64) -> Option<CountIn> {
        CountIn::before(beats, at, self.bars)
    }

    /// Der Loop, wie die Uhr ihn bekommt: mit Vorzähler vor A, wenn „vor jedem Durchlauf“.
    pub fn apply_to(&self, beats: &[Beat], span: LoopSpan) -> LoopSpan {
        let count_in = self
            .each_pass
            .then(|| CountIn::before(beats, span.start, self.bars))
            .flatten();
        span.with_count_in(count_in)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beats(interval: f64, per_bar: u32, len: f64) -> Vec<Beat> {
        Beat::regular(interval, per_bar, len)
    }

    fn times(c: &CountIn) -> Vec<(f64, u32)> {
        c.clicks()
            .map(|k| ((k.time * 1000.0).round() / 1000.0, k.beat))
            .collect()
    }

    /// 4/4 bei 120 BPM: ein Takt = 2 s, vier Klicks, die Eins betont.
    #[test]
    fn one_bar_of_four_four() {
        let b = beats(0.5, 4, 20.0);
        let c = CountIn::before(&b, 4.0, 1).unwrap();
        assert_eq!((c.start, c.end, c.lead()), (2.0, 4.0, 2.0));
        assert_eq!(times(&c), [(2.0, 1), (2.5, 2), (3.0, 3), (3.5, 4)]);
        assert_eq!(c.click(0).unwrap().key(), CLICK_ACCENT_KEY);
        assert_eq!(c.click(1).unwrap().key(), CLICK_KEY);
        assert!(c.click(0).unwrap().velocity() > c.click(1).unwrap().velocity());
        let two = CountIn::before(&b, 4.0, 2).unwrap();
        assert_eq!(two.lead(), 4.0);
        assert_eq!(two.count, 8);
        assert_eq!(
            two.clicks().filter(|k| k.beat == 1).count(),
            2,
            "zwei Einsen"
        );
    }

    /// 3/4: drei Klicks pro Takt; 6/8 zählt wie das Raster in punktierten Vierteln.
    #[test]
    fn three_four_and_six_eight() {
        let b = beats(0.5, 3, 20.0);
        let c = CountIn::before(&b, 3.0, 1).unwrap();
        assert_eq!(times(&c), [(1.5, 1), (2.0, 2), (2.5, 3)]);
        // 6/8, Achtel = 0,25 s: punktierte Viertel 0,75 s, zwei pro Takt.
        let b = beats(0.75, 2, 20.0);
        let c = CountIn::before(&b, 3.0, 2).unwrap();
        assert_eq!(c.lead(), 3.0);
        assert_eq!(times(&c), [(0.0, 1), (0.75, 2), (1.5, 1), (2.25, 2)]);
    }

    /// Tempo und Taktart der Startstelle, nicht der Takte davor.
    #[test]
    fn tempo_comes_from_the_start_point() {
        // Bis 4 s: 0,5 s pro Schlag (4/4), danach 1 s pro Schlag (3/4).
        let mut b = beats(0.5, 4, 4.0);
        b.pop();
        let slow: Vec<Beat> = (0..9)
            .map(|i| Beat {
                time_s: 4.0 + f64::from(i),
                bar: 3 + i / 3,
                beat: i % 3 + 1,
                per_bar: 3,
            })
            .collect();
        b.extend(slow);
        let c = CountIn::before(&b, 4.0, 1).unwrap();
        assert_eq!((c.beat, c.per_bar, c.lead()), (1.0, 3, 3.0));
        assert_eq!(times(&c), [(1.0, 1), (2.0, 2), (3.0, 3)]);
        // Kurz davor gilt noch das alte Tempo.
        let c = CountIn::before(&b, 2.0, 1).unwrap();
        assert_eq!((c.beat, c.per_bar, c.lead()), (0.5, 4, 2.0));
    }

    /// Am Songanfang liegt der Vorlauf ganz im Negativen.
    #[test]
    fn at_the_start_it_is_negative() {
        let b = beats(0.5, 4, 20.0);
        let c = CountIn::before(&b, 0.0, 1).unwrap();
        assert_eq!((c.start, c.end), (-2.0, 0.0));
        assert_eq!(times(&c), [(-2.0, 1), (-1.5, 2), (-1.0, 3), (-0.5, 4)]);
    }

    /// Mitten im Takt: Klicks auf dem verlängerten Raster, Schlagnummern passend.
    #[test]
    fn mid_bar_keeps_the_grid() {
        let b = beats(0.5, 4, 20.0);
        // Schlag 3 von Takt 3 (5,0 s), etwas später.
        let c = CountIn::before(&b, 5.2, 1).unwrap();
        assert!((c.start - 3.2).abs() < 1e-9);
        assert_eq!(times(&c), [(3.5, 4), (4.0, 1), (4.5, 2), (5.0, 3)]);
        assert_eq!(c.click_index_at(3.2), 0);
        assert_eq!(c.click_index_at(4.0), 1);
        assert_eq!(c.click_index_at(4.1), 2);
        assert_eq!(c.click_index_at(9.0), 4);
    }

    #[test]
    fn no_grid_or_zero_bars_means_none() {
        assert_eq!(CountIn::before(&[], 1.0, 1), None);
        assert_eq!(CountIn::before(&beats(0.5, 4, 10.0), 1.0, 0), None);
    }

    #[test]
    fn pause_in_a_count_in_goes_to_its_end() {
        let b = beats(0.5, 4, 20.0);
        let once = CountIn::before(&b, 0.0, 1);
        assert_eq!(pause_target(-1.2, once, None), 0.0);
        assert_eq!(pause_target(3.0, once, None), 3.0);
        let l = LoopSpan::new(4.0, 8.0)
            .unwrap()
            .with_count_in(CountIn::before(&b, 4.0, 1));
        assert_eq!(pause_target(2.5, None, Some(l)), 4.0);
        assert_eq!(pause_target(5.0, None, Some(l)), 5.0);
    }
}
