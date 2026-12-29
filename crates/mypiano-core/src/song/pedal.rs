//! Haltepedal für die Anzeige: Spannen, in denen CC64 getreten ist (siehe
//! `docs/design/dynamics.md`).

use super::{ControlKind, Song};

/// Ab diesem Wert gilt das Haltepedal als getreten (wie rustysynth).
pub const PEDAL_DOWN: u8 = 64;

/// Eine Spanne mit getretenem Pedal, in Song-Sekunden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PedalSpan {
    pub start_s: f64,
    pub end_s: f64,
    /// Halbpedal: getreten, aber nicht ganz (Wert 64–126).
    pub half: bool,
}

/// Spannen des Haltepedals auf den Quellkanälen der Stimmen `voices`, nach Beginn sortiert.
/// Nachtreten (hoch und gleich wieder runter) gibt zwei Spannen mit Lücke; ein Wechsel zwischen
/// ganz und halb getreten ebenso. Ein am Ende noch getretenes Pedal endet mit dem Song.
pub fn sustain_spans(song: &Song, voices: &[usize]) -> Vec<PedalSpan> {
    let mut channels = 0u16;
    for &v in voices {
        if let Some(voice) = song.voices.get(v) {
            channels |= 1 << (voice.channel & 0x0f);
        }
    }
    let end_of_song = song
        .controls
        .last()
        .map_or(song.duration_s, |c| c.time_s.max(song.duration_s));
    let mut spans = Vec::new();
    for channel in (0..16u8).filter(|c| channels & (1 << c) != 0) {
        let mut open: Option<(f64, bool)> = None;
        for c in song.controls.iter().filter(|c| c.channel & 0x0f == channel) {
            let ControlKind::Controller {
                controller: 64,
                value,
            } = c.kind
            else {
                continue;
            };
            let down = value >= PEDAL_DOWN;
            let half = value < 127;
            match open {
                Some((start, was_half)) if !down || was_half != half => {
                    if c.time_s > start {
                        spans.push(PedalSpan {
                            start_s: start,
                            end_s: c.time_s,
                            half: was_half,
                        });
                    }
                    open = down.then_some((c.time_s, half));
                }
                None if down => open = Some((c.time_s, half)),
                _ => {}
            }
        }
        if let Some((start, half)) = open
            && end_of_song > start
        {
            spans.push(PedalSpan {
                start_s: start,
                end_s: end_of_song,
                half,
            });
        }
    }
    spans.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
    spans
}

/// Ist das Pedal bei `t` getreten? `spans` sortiert wie aus [`sustain_spans`].
pub fn is_down_at(spans: &[PedalSpan], t: f64) -> bool {
    let i = spans.partition_point(|s| s.start_s <= t);
    spans[..i].iter().rev().take(4).any(|s| t < s.end_s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::{ControlEvent, SongInfo, Voice};

    fn song(pedal: &[(f64, u8, u8)]) -> Song {
        let mut s = Song::empty();
        s.info = SongInfo::default();
        s.voices = vec![Voice::for_test(0, 0, 1), Voice::for_test(1, 1, 1)];
        s.controls = pedal
            .iter()
            .map(|&(time_s, channel, value)| ControlEvent {
                time_s,
                channel,
                kind: ControlKind::Controller {
                    controller: 64,
                    value,
                },
            })
            .collect();
        s.duration_s = 10.0;
        s
    }

    fn span(start_s: f64, end_s: f64, half: bool) -> PedalSpan {
        PedalSpan {
            start_s,
            end_s,
            half,
        }
    }

    #[test]
    fn spans_follow_cc64_with_repedaling_and_half_pedal() {
        let s = song(&[
            (1.0, 0, 127),
            (2.0, 0, 0),
            (2.05, 0, 127), // Nachtreten
            (3.0, 0, 70),   // Halbpedal
            (4.0, 0, 30),   // unter 64: hoch
            (5.0, 1, 127),  // anderer Kanal
            (8.0, 0, 127),  // bis zum Ende
        ]);
        assert_eq!(
            sustain_spans(&s, &[0]),
            [
                span(1.0, 2.0, false),
                span(2.05, 3.0, false),
                span(3.0, 4.0, true),
                span(8.0, 10.0, false),
            ]
        );
        assert_eq!(sustain_spans(&s, &[1]), [span(5.0, 10.0, false)]);
        assert!(sustain_spans(&song(&[]), &[0, 1]).is_empty());
    }

    #[test]
    fn down_at_a_time() {
        let spans = sustain_spans(&song(&[(1.0, 0, 127), (2.0, 0, 0), (2.05, 0, 127)]), &[0]);
        assert!(!is_down_at(&spans, 0.5));
        assert!(is_down_at(&spans, 1.0));
        assert!(!is_down_at(&spans, 2.0), "Lücke beim Nachtreten");
        assert!(is_down_at(&spans, 9.9));
    }
}
