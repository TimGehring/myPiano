//! Schlagraster: Taktart aus der Datei und Schläge über die Tempo-Map.

use super::*;

/// Ein Schlag im Takt (siehe [[0007-akkorderkennung]]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    /// Beginn in Song-Sekunden.
    pub time_s: f64,
    /// Takt ab 1 (Takt 1 beginnt bei Tick 0, Auftakte werden nicht erkannt).
    pub bar: u32,
    /// Schlag im Takt ab 1.
    pub beat: u32,
    /// Schläge pro Takt (aus der Taktart).
    pub per_bar: u32,
}

impl Beat {
    /// Gleichmäßiges Raster: alle `interval_s` ein Schlag, `per_bar` Schläge pro Takt, bis zur
    /// ersten Grenze ≥ `duration_s`.
    pub fn regular(interval_s: f64, per_bar: u32, duration_s: f64) -> Vec<Beat> {
        if duration_s <= 0.0 || interval_s <= 0.0 {
            return Vec::new();
        }
        let count = (duration_s / interval_s).ceil() as u32;
        (0..=count)
            .map(|i| Beat {
                time_s: f64::from(i) * interval_s,
                bar: i / per_bar + 1,
                beat: i % per_bar + 1,
                per_bar,
            })
            .collect()
    }
}

/// Taktart ab einem Tick: Zähler und Nenner als Zweierpotenz (wie in MIDI: 2 = Viertel).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Meter {
    pub tick: u64,
    pub numerator: u8,
    pub denominator_pow: u8,
}

impl Meter {
    /// Schlaglänge in Ticks und Schläge pro Takt. Schlag = Nenner; zusammengesetzte Takte
    /// (6/8, 9/8, 12/8, …) zählen in punktierten Schlägen (drei Nenner-Einheiten).
    fn beat(&self, ticks_per_quarter: u16) -> (u64, u32) {
        let unit = (u64::from(ticks_per_quarter) * 4) >> self.denominator_pow.min(6);
        let numerator = u32::from(self.numerator.max(1));
        if self.denominator_pow >= 3 && numerator > 3 && numerator.is_multiple_of(3) {
            (unit * 3, numerator / 3)
        } else {
            (unit, numerator)
        }
    }
}

/// Alle Time-Signature-Events der Datei, nach Tick sortiert (stabil).
pub(super) fn meters_of(smf: &Smf) -> Vec<Meter> {
    let mut meters = Vec::new();
    for events in &smf.tracks {
        let mut tick = 0u64;
        for event in events {
            tick += u64::from(event.delta.as_int());
            if let TrackEventKind::Meta(MetaMessage::TimeSignature(numerator, pow, _, _)) =
                event.kind
            {
                meters.push(Meter {
                    tick,
                    numerator,
                    denominator_pow: pow,
                });
            }
        }
    }
    meters.sort_by_key(|m| m.tick);
    meters
}

/// Schlagraster über die Tempo-Map, bis zur ersten Schlaggrenze ≥ `duration_s`. Ohne Taktart
/// gilt 4/4. Eine neue Taktart beginnt an ihrem Tick einen neuen Takt; ein angebrochener
/// Schlag davor endet dort.
pub fn beat_grid(
    tempo: &TempoMap,
    ticks_per_quarter: u16,
    meters: &[Meter],
    duration_s: f64,
) -> Vec<Beat> {
    if duration_s <= 0.0 {
        return Vec::new();
    }
    let mut segments = vec![Meter {
        tick: 0,
        numerator: 4,
        denominator_pow: 2,
    }];
    for &m in meters {
        match segments.last_mut() {
            Some(last) if last.tick == m.tick => *last = m, // am selben Tick gewinnt das letzte
            _ => segments.push(m),
        }
    }
    let mut beats = Vec::new();
    let mut bar = 0;
    for (i, meter) in segments.iter().enumerate() {
        let (step, per_bar) = meter.beat(ticks_per_quarter.max(1));
        let until = segments.get(i + 1).map(|m| m.tick);
        let mut tick = meter.tick;
        let mut beat = 0;
        while until.is_none_or(|u| tick < u) {
            if beat % per_bar == 0 {
                bar += 1;
            }
            let time_s = tempo.seconds(tick);
            beats.push(Beat {
                time_s,
                bar,
                beat: beat % per_bar + 1,
                per_bar,
            });
            if time_s >= duration_s {
                return beats;
            }
            beat += 1;
            tick += step.max(1);
        }
    }
    beats
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::tests::{TEST_MID, close};

    /// Schlagraster von test.mid (4/4 ohne Taktangabe): 120 BPM bis 4 s, dann 60 BPM.
    #[test]
    fn beats_follow_the_tempo_map() {
        let song = Song::load(TEST_MID).expect("test.mid lesbar");
        let times: Vec<f64> = song.beats.iter().map(|b| b.time_s).collect();
        // 8 Schläge à 0,5 s, danach 1 s pro Schlag bis 24 s.
        let mut expected: Vec<f64> = (0..8).map(|i| f64::from(i) * 0.5).collect();
        expected.extend((4..=24).map(f64::from));
        assert_eq!(times.len(), expected.len());
        assert!(
            times.iter().zip(&expected).all(|(a, b)| close(*a, *b)),
            "{times:?}"
        );
        let bb = |i: usize| (song.beats[i].bar, song.beats[i].beat);
        assert_eq!(bb(0), (1, 1));
        assert_eq!(bb(3), (1, 4));
        assert_eq!(bb(4), (2, 1));
        assert_eq!(bb(8), (3, 1)); // 4,0 s
        assert_eq!(bb(20), (6, 1)); // 16,0 s
    }

    /// Taktarten: Nenner zählt (3/4, 2/2), 6/8 in punktierten Vierteln, Wechsel beginnt einen Takt.
    #[test]
    fn beats_follow_the_meter() {
        let tempo = TempoMap::metrical(480, &[]); // 120 BPM: Viertel = 0,5 s
        let meter = |tick, numerator, denominator_pow| Meter {
            tick,
            numerator,
            denominator_pow,
        };
        let grid = |meters: &[Meter], dur| -> Vec<(f64, u32, u32)> {
            beat_grid(&tempo, 480, meters, dur)
                .iter()
                .map(|b| (b.time_s, b.bar, b.beat))
                .collect()
        };
        assert_eq!(
            grid(&[meter(0, 3, 2)], 2.0),
            [
                (0.0, 1, 1),
                (0.5, 1, 2),
                (1.0, 1, 3),
                (1.5, 2, 1),
                (2.0, 2, 2)
            ]
        );
        assert_eq!(
            grid(&[meter(0, 2, 1)], 2.0),
            [(0.0, 1, 1), (1.0, 1, 2), (2.0, 2, 1)]
        );
        assert_eq!(
            grid(&[meter(0, 6, 3)], 1.5),
            [(0.0, 1, 1), (0.75, 1, 2), (1.5, 2, 1)]
        );
        // 3/4 für einen Takt, dann 2/4 ab Tick 1440 (1,5 s).
        assert_eq!(
            grid(&[meter(0, 3, 2), meter(1440, 2, 2)], 2.5),
            [
                (0.0, 1, 1),
                (0.5, 1, 2),
                (1.0, 1, 3),
                (1.5, 2, 1),
                (2.0, 2, 2),
                (2.5, 3, 1)
            ]
        );
        assert!(grid(&[], 0.0).is_empty());
    }
}
