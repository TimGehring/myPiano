//! Tempo-Map: Ticks → Sekunden über alle Tempowechsel (metrisch und SMPTE).

use super::*;

/// Umrechnung Ticks → Sekunden über alle Tempowechsel hinweg.
#[derive(Debug, Clone)]
pub struct TempoMap {
    kind: TempoKind,
}

#[derive(Debug, Clone)]
pub(super) enum TempoKind {
    /// Ticks pro Viertel und stückweise konstante Tempo-Abschnitte, sortiert nach Tick.
    Metrical {
        ticks_per_beat: f64,
        segments: Vec<TempoSegment>,
    },
    /// SMPTE: feste Ticks pro Sekunde, Tempo-Events spielen keine Rolle.
    Timecode { ticks_per_second: f64 },
}

#[derive(Debug, Clone, Copy)]
pub(super) struct TempoSegment {
    tick: u64,
    /// Sekunden bis zum Beginn dieses Abschnitts.
    seconds: f64,
    us_per_beat: u32,
}

impl TempoMap {
    /// `changes`: (Tick, Mikrosekunden pro Viertel), in beliebiger Reihenfolge.
    pub fn metrical(ticks_per_beat: u16, changes: &[(u64, u32)]) -> TempoMap {
        let mut changes = changes.to_vec();
        // Stabil sortieren: bei mehreren Tempi am selben Tick gewinnt das letzte.
        changes.sort_by_key(|&(tick, _)| tick);
        let ticks_per_beat = f64::from(ticks_per_beat.max(1));
        let mut segments = vec![TempoSegment {
            tick: 0,
            seconds: 0.0,
            us_per_beat: DEFAULT_US_PER_BEAT,
        }];
        for (tick, us_per_beat) in changes {
            let last = *segments.last().expect("never empty");
            if tick == last.tick {
                segments.last_mut().expect("never empty").us_per_beat = us_per_beat;
            } else {
                let seconds =
                    last.seconds + seconds_in(tick - last.tick, last.us_per_beat, ticks_per_beat);
                segments.push(TempoSegment {
                    tick,
                    seconds,
                    us_per_beat,
                });
            }
        }
        TempoMap {
            kind: TempoKind::Metrical {
                ticks_per_beat,
                segments,
            },
        }
    }

    /// Mikrosekunden pro Viertel an Tick 0 (SMPTE: Standardwert).
    pub fn us_per_beat_at_start(&self) -> u32 {
        match &self.kind {
            TempoKind::Metrical { segments, .. } => segments[0].us_per_beat,
            TempoKind::Timecode { .. } => DEFAULT_US_PER_BEAT,
        }
    }

    pub fn timecode(frames_per_second: f32, ticks_per_frame: u8) -> TempoMap {
        let ticks_per_second = f64::from(frames_per_second) * f64::from(ticks_per_frame.max(1));
        TempoMap {
            kind: TempoKind::Timecode { ticks_per_second },
        }
    }

    /// Tempo-Events aus allen Spuren (in Format 1 stehen sie meist in Spur 0).
    pub fn from_smf(smf: &Smf) -> TempoMap {
        match smf.header.timing {
            Timing::Metrical(tpb) => {
                let mut changes = Vec::new();
                for events in &smf.tracks {
                    let mut tick = 0u64;
                    for event in events {
                        tick += u64::from(event.delta.as_int());
                        if let TrackEventKind::Meta(MetaMessage::Tempo(us)) = event.kind {
                            changes.push((tick, us.as_int()));
                        }
                    }
                }
                TempoMap::metrical(tpb.as_int(), &changes)
            }
            Timing::Timecode(fps, sub) => TempoMap::timecode(fps.as_f32(), sub),
        }
    }

    pub fn seconds(&self, tick: u64) -> f64 {
        match &self.kind {
            TempoKind::Metrical {
                ticks_per_beat,
                segments,
            } => {
                let i = segments.partition_point(|s| s.tick <= tick) - 1; // segments[0].tick == 0
                let seg = segments[i];
                seg.seconds + seconds_in(tick - seg.tick, seg.us_per_beat, *ticks_per_beat)
            }
            TempoKind::Timecode { ticks_per_second } => tick as f64 / ticks_per_second,
        }
    }
}

pub(super) fn seconds_in(ticks: u64, us_per_beat: u32, ticks_per_beat: f64) -> f64 {
    ticks as f64 / ticks_per_beat * f64::from(us_per_beat) / 1_000_000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::tests::close;

    #[test]
    fn default_tempo_is_120_bpm() {
        let map = TempoMap::metrical(480, &[]);
        assert!(close(map.seconds(480), 0.5));
        assert!(close(map.seconds(1920), 2.0));
    }

    #[test]
    fn tempo_changes_accumulate() {
        // 120 BPM, ab Tick 960 60 BPM, ab Tick 1920 240 BPM.
        let map = TempoMap::metrical(480, &[(1920, 250_000), (0, 500_000), (960, 1_000_000)]);
        assert!(close(map.seconds(960), 1.0)); // 2 Viertel à 0,5 s
        assert!(close(map.seconds(1440), 2.0)); // + 1 Viertel à 1 s
        assert!(close(map.seconds(1920), 3.0));
        assert!(close(map.seconds(2400), 3.25)); // + 1 Viertel à 0,25 s
    }

    #[test]
    fn last_tempo_at_the_same_tick_wins() {
        let map = TempoMap::metrical(480, &[(0, 1_000_000), (0, 250_000)]);
        assert!(close(map.seconds(480), 0.25));
    }

    #[test]
    fn timecode_ignores_tempo() {
        let map = TempoMap::timecode(25.0, 40); // 1000 Ticks pro Sekunde
        assert!(close(map.seconds(2500), 2.5));
    }
}
