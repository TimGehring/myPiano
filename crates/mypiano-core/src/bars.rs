//! Taktgrenzen eines Songs: Rasten für Loop A–B und Sprünge um einen Takt.
//!
//! Rein, ohne Rune und Audio. Grundlage ist `Song::beats` (Schlag 1 jedes Takts), dazu das
//! Rasterende, damit auch der letzte Takt ganz in einen Loop passt.

use crate::playback::LoopSpan;
use crate::song::Song;

/// Kleiner Abstand, ab dem zwei Zeiten als verschieden gelten (Rundung in der Tempo-Map).
const EPS: f64 = 1e-6;

/// Welche Kante eines Loops: A (Beginn) oder B (Ende).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopEdge {
    Start,
    End,
}

/// Sortierte Taktgrenzen in Song-Sekunden, mindestens eine (0).
#[derive(Debug, Clone, PartialEq)]
pub struct Bars {
    starts: Vec<f64>,
}

impl Bars {
    /// Beginn jedes Takts plus Rasterende. Ohne Schlagraster: nur 0 und `duration_s`.
    pub fn of(song: &Song) -> Bars {
        let mut starts: Vec<f64> = song
            .beats
            .iter()
            .filter(|b| b.beat == 1)
            .map(|b| b.time_s)
            .collect();
        if let Some(last) = song.beats.last() {
            starts.push(last.time_s);
        } else {
            starts.push(0.0);
            starts.push(song.duration_s);
        }
        Bars::from_starts(starts)
    }

    /// Aus beliebigen Zeiten (sortiert, doppelte und ungültige entfernt).
    pub fn from_starts(mut starts: Vec<f64>) -> Bars {
        starts.retain(|t| t.is_finite() && *t >= 0.0);
        starts.sort_by(f64::total_cmp);
        starts.dedup_by(|a, b| (*a - *b).abs() < EPS);
        if starts.first().is_none_or(|&t| t > EPS) {
            starts.insert(0, 0.0);
        }
        Bars { starts }
    }

    pub fn starts(&self) -> &[f64] {
        &self.starts
    }

    /// Die Grenze, die `t` am nächsten liegt (bei Gleichstand die frühere).
    pub fn nearest(&self, t: f64) -> f64 {
        let i = self.starts.partition_point(|&s| s < t);
        let after = self.starts.get(i).copied();
        let before = i.checked_sub(1).map(|j| self.starts[j]);
        match (before, after) {
            (Some(b), Some(a)) => {
                if t - b <= a - t {
                    b
                } else {
                    a
                }
            }
            (Some(b), None) => b,
            (None, Some(a)) => a,
            (None, None) => 0.0,
        }
    }

    /// Letzte Grenze ≤ `t` (vor der ersten: die erste).
    pub fn floor(&self, t: f64) -> f64 {
        let i = self.starts.partition_point(|&s| s <= t + EPS);
        self.starts[i.saturating_sub(1)]
    }

    /// Erste Grenze ≥ `t` (hinter der letzten: die letzte).
    pub fn ceil(&self, t: f64) -> f64 {
        let i = self.starts.partition_point(|&s| s < t - EPS);
        self.starts
            .get(i)
            .copied()
            .unwrap_or_else(|| *self.starts.last().expect("mindestens eine Grenze"))
    }

    /// Erste Grenze echt hinter `t`.
    pub fn next(&self, t: f64) -> Option<f64> {
        let i = self.starts.partition_point(|&s| s <= t + EPS);
        self.starts.get(i).copied()
    }

    /// Letzte Grenze echt vor `t`.
    pub fn prev(&self, t: f64) -> Option<f64> {
        let i = self.starts.partition_point(|&s| s < t - EPS);
        i.checked_sub(1).map(|j| self.starts[j])
    }

    /// Loop über die Takte zwischen `t0` und `t1`, nach außen gerundet (Beginn ab-, Ende
    /// aufrunden), mindestens ein Takt. Für Shift+Ziehen auf der Fortschrittsleiste.
    pub fn span_around(&self, t0: f64, t1: f64) -> Option<LoopSpan> {
        let start = self.floor(t0.min(t1));
        let mut end = self.ceil(t0.max(t1));
        if end <= start + EPS {
            end = self.next(start)?;
        }
        LoopSpan::new(start, end)
    }

    /// Der Takt, in dem `t` liegt.
    pub fn bar_at(&self, t: f64) -> Option<LoopSpan> {
        self.span_around(t, t)
    }

    /// Erster und letzter Takt (ab 1) eines Loops, für „Loop T. 24–30“. Takt = Nummer der
    /// Taktgrenze, an der er beginnt; das Ende zählt den Takt vor `span.end`.
    pub fn bar_numbers(&self, span: LoopSpan) -> (usize, usize) {
        let starts = self.starts();
        let first = starts.partition_point(|&t| t <= span.start + EPS).max(1);
        let last = starts.partition_point(|&t| t < span.end - EPS).max(first);
        (first, last)
    }

    /// Loop über `count` Takte ab dem Takt, in dem `t` liegt (am Songende so viele, wie es
    /// gibt, mindestens einer). Für den langen Druck auf die Fortschrittsleiste (Touch).
    pub fn bars_from(&self, t: f64, count: usize) -> Option<LoopSpan> {
        let start = self.floor(t);
        let mut end = self.next(start)?;
        for _ in 1..count {
            match self.next(end) {
                Some(next) => end = next,
                None => break,
            }
        }
        LoopSpan::new(start, end)
    }

    /// Ein Griff des Loops (Touch: A oder B) wird nach `t` gezogen: Die Kante rastet auf den
    /// nächsten Takt, die andere bleibt, und zwischen beiden bleibt mindestens ein Takt (zieht
    /// man über die andere Kante hinaus, bleibt die gezogene einen Takt davor bzw. dahinter).
    pub fn move_loop_edge(&self, span: LoopSpan, edge: LoopEdge, t: f64) -> Option<LoopSpan> {
        let at = self.nearest(t);
        match edge {
            LoopEdge::Start => {
                let latest = self.prev(span.end).unwrap_or(0.0);
                LoopSpan::new(at.min(latest), span.end)
            }
            LoopEdge::End => {
                let earliest = self.next(span.start)?;
                LoopSpan::new(span.start, at.max(earliest))
            }
        }
    }

    /// Ziel von ←: Anfang des aktuellen Takts, außer man steht kurz dahinter (weniger als
    /// `tolerance`); dann der Anfang des vorigen. So springt zweimal ← auch während der
    /// Wiedergabe zwei Takte zurück.
    pub fn back_target(&self, t: f64, tolerance: f64) -> f64 {
        self.prev(t - tolerance.max(0.0)).unwrap_or(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::Beat;

    /// 4/4 mit 0,5 s pro Schlag: Takte bei 0, 2, 4, …; Song 9 s lang → Raster bis 9 s.
    fn bars() -> Bars {
        let mut song = Song::empty();
        song.duration_s = 9.0;
        song.beats = Beat::regular(0.5, 4, 9.0);
        Bars::of(&song)
    }

    #[test]
    fn bar_starts_and_the_grid_end() {
        assert_eq!(bars().starts(), [0.0, 2.0, 4.0, 6.0, 8.0, 9.0]);
        let mut empty = Song::empty();
        empty.duration_s = 3.0;
        assert_eq!(Bars::of(&empty).starts(), [0.0, 3.0]);
        assert_eq!(Bars::of(&Song::empty()).starts(), [0.0]);
    }

    #[test]
    fn loop_bar_numbers_start_at_one() {
        let b = bars();
        let numbers = |a, e| b.bar_numbers(LoopSpan::new(a, e).unwrap());
        assert_eq!(numbers(4.0, 8.0), (3, 4));
        assert_eq!(numbers(2.0, 4.0), (2, 2), "ein Takt");
        assert_eq!(numbers(0.0, 9.0), (1, 5));
    }

    #[test]
    fn rounding_to_bars() {
        let b = bars();
        assert_eq!(b.nearest(2.9), 2.0);
        assert_eq!(b.nearest(3.1), 4.0);
        assert_eq!(b.nearest(3.0), 2.0, "Gleichstand: die frühere");
        assert_eq!(b.nearest(50.0), 9.0);
        assert_eq!(b.floor(3.9), 2.0);
        assert_eq!(b.floor(4.0), 4.0);
        assert_eq!(b.floor(4.0 - 1e-9), 4.0, "Rundungsfehler zählt als Grenze");
        assert_eq!(b.ceil(2.1), 4.0);
        assert_eq!(b.ceil(4.0), 4.0);
        assert_eq!(b.ceil(99.0), 9.0);
        assert_eq!(b.next(4.0), Some(6.0));
        assert_eq!(b.next(9.0), None);
        assert_eq!(b.prev(4.0), Some(2.0));
        assert_eq!(b.prev(0.0), None);
    }

    #[test]
    fn loops_snap_outwards_to_bars() {
        let b = bars();
        let span = |t0, t1| b.span_around(t0, t1).map(|l| (l.start, l.end));
        assert_eq!(span(2.5, 5.1), Some((2.0, 6.0)));
        assert_eq!(span(5.1, 2.5), Some((2.0, 6.0)), "rückwärts gezogen");
        assert_eq!(span(3.0, 3.0), Some((2.0, 4.0)), "Klick: ein Takt");
        assert_eq!(span(4.0, 4.0), Some((4.0, 6.0)), "genau auf der Grenze");
        assert_eq!(
            span(8.5, 20.0),
            Some((8.0, 9.0)),
            "letzter Takt bis Rasterende"
        );
        assert_eq!(Bars::of(&Song::empty()).span_around(0.0, 1.0), None);
    }

    #[test]
    fn back_jumps_go_to_the_bar_start_then_the_one_before() {
        let b = bars();
        assert_eq!(b.back_target(5.0, 0.25), 4.0);
        assert_eq!(b.back_target(4.1, 0.25), 2.0, "kurz nach dem Taktbeginn");
        assert_eq!(b.back_target(4.0, 0.25), 2.0);
        assert_eq!(b.back_target(0.5, 0.25), 0.0);
        assert_eq!(b.back_target(0.0, 0.25), 0.0);
    }

    #[test]
    fn long_press_loops_two_bars_from_the_pressed_one() {
        let b = bars();
        let span = |a, e| LoopSpan::new(a, e);
        assert_eq!(b.bars_from(2.5, 2), span(2.0, 6.0));
        assert_eq!(b.bars_from(0.0, 2), span(0.0, 4.0));
        // Vorletzter Takt: 6–8 und der kurze letzte 8–9.
        assert_eq!(b.bars_from(6.1, 2), span(6.0, 9.0));
        // Im letzten Takt gibt es nur noch ihn.
        assert_eq!(b.bars_from(8.5, 2), span(8.0, 9.0));
        assert_eq!(Bars::from_starts(vec![0.0]).bars_from(0.0, 2), None);
    }

    #[test]
    fn loop_edges_snap_to_bars_and_keep_one_bar_between() {
        let b = bars();
        let l = LoopSpan::new(2.0, 6.0).unwrap();
        let span = |a, e| LoopSpan::new(a, e);
        assert_eq!(b.move_loop_edge(l, LoopEdge::Start, 0.9), span(0.0, 6.0));
        assert_eq!(b.move_loop_edge(l, LoopEdge::Start, 3.1), span(4.0, 6.0));
        // Über B hinaus: A bleibt einen Takt vor B.
        assert_eq!(b.move_loop_edge(l, LoopEdge::Start, 8.7), span(4.0, 6.0));
        assert_eq!(b.move_loop_edge(l, LoopEdge::End, 7.5), span(2.0, 8.0));
        assert_eq!(b.move_loop_edge(l, LoopEdge::End, 9.0), span(2.0, 9.0));
        // Vor A: B bleibt einen Takt hinter A.
        assert_eq!(b.move_loop_edge(l, LoopEdge::End, 0.0), span(2.0, 4.0));
    }
}
