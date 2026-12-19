//! Tastenbereich und Tastengeometrie der Klaviatur. Reines Rust, ohne Rune.

/// A0, die tiefste Taste eines 88er-Klaviers.
pub const LOWEST_MIDI: u8 = 21;
/// C8, die höchste Taste eines 88er-Klaviers.
pub const HIGHEST_MIDI: u8 = 108;

/// Schwarze Tasten sind so breit wie dieser Anteil einer weißen Taste.
const BLACK_WIDTH_RATIO: f32 = 0.6;

pub fn is_black(midi: u8) -> bool {
    matches!(midi % 12, 1 | 3 | 6 | 8 | 10)
}

/// Index of the white key at or directly left of `midi`, counted from MIDI 0.
fn global_white_index(midi: u8) -> u32 {
    const WITHIN_OCTAVE: [u32; 12] = [0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6];
    u32::from(midi / 12) * 7 + WITHIN_OCTAVE[(midi % 12) as usize]
}

/// Ein zusammenhängender Tastenbereich `first..=last`. `first` und `last` sind immer weiße Tasten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyRange {
    pub first: u8,
    pub last: u8,
}

impl KeyRange {
    /// Bereich für einen Song: vom C unter der tiefsten Note bis zum H über der höchsten,
    /// begrenzt auf A0–C8. Ohne Noten: C4–H5.
    pub fn for_notes(midis: impl IntoIterator<Item = u8>) -> KeyRange {
        let (lo, hi) = midis
            .into_iter()
            .fold(None, |acc: Option<(u8, u8)>, m| match acc {
                None => Some((m, m)),
                Some((lo, hi)) => Some((lo.min(m), hi.max(m))),
            })
            .unwrap_or((60, 83));
        let first = (lo / 12) * 12;
        let last = (hi / 12) * 12 + 11;
        KeyRange {
            first: first.max(LOWEST_MIDI),
            last: last.min(HIGHEST_MIDI),
        }
    }

    pub fn contains(&self, midi: u8) -> bool {
        (self.first..=self.last).contains(&midi)
    }

    pub fn len(&self) -> usize {
        usize::from(self.last - self.first) + 1
    }

    /// Immer `false`: `first..=last` enthält mindestens eine Taste.
    pub fn is_empty(&self) -> bool {
        self.last < self.first
    }

    /// Index of `midi` inside this range (for per-key arrays).
    pub fn index(&self, midi: u8) -> Option<usize> {
        self.contains(midi).then(|| usize::from(midi - self.first))
    }

    pub fn iter(&self) -> impl Iterator<Item = u8> + use<> {
        self.first..=self.last
    }

    pub fn white_count(&self) -> u32 {
        global_white_index(self.last) - global_white_index(self.first) + 1
    }

    /// Kleinster Bereich mit `lo` und `hi`, der auf weißen Tasten beginnt und endet (eine
    /// schwarze Randtaste nimmt ihre weiße Nachbarin dazu). Begrenzt auf A0–C8.
    pub fn spanning(lo: u8, hi: u8) -> KeyRange {
        let (lo, hi) = (lo.min(hi), lo.max(hi));
        let first = if is_black(lo) { lo - 1 } else { lo };
        let last = if is_black(hi) { hi + 1 } else { hi };
        KeyRange {
            first: first.clamp(LOWEST_MIDI, HIGHEST_MIDI),
            last: last.clamp(LOWEST_MIDI, HIGHEST_MIDI),
        }
    }

    /// Eine weiße Taste weiter nach unten (`None` an A0).
    fn grow_down(&self) -> Option<KeyRange> {
        let step = if is_black(self.first.checked_sub(1)?) {
            2
        } else {
            1
        };
        let first = self.first.checked_sub(step).filter(|&m| m >= LOWEST_MIDI)?;
        Some(KeyRange { first, ..*self })
    }

    /// Eine weiße Taste weiter nach oben (`None` an C8).
    fn grow_up(&self) -> Option<KeyRange> {
        let step = if is_black(self.last + 1) { 2 } else { 1 };
        let last = Some(self.last + step).filter(|&m| m <= HIGHEST_MIDI)?;
        Some(KeyRange { last, ..*self })
    }
}

/// Tastengeometrie für eine Klaviaturbreite in Punkten.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyLayout {
    pub range: KeyRange,
    pub white_w: f32,
    pub black_w: f32,
}

impl KeyLayout {
    /// Verteilt `width` gleichmäßig auf die weißen Tasten, höchstens `max_white_w` pro Taste.
    pub fn fit(range: KeyRange, width: f32, max_white_w: f32) -> KeyLayout {
        let white_w = (width / range.white_count() as f32).min(max_white_w);
        KeyLayout {
            range,
            white_w,
            black_w: white_w * BLACK_WIDTH_RATIO,
        }
    }

    /// Wie [`Self::fit`], aber jede weiße Taste mindestens `min_white_w` breit: Reicht `width`
    /// für `range` nicht, zeigt die Klaviatur nur die Noten `notes` (tiefste, höchste) und so viel
    /// Umgebung aus `range`, wie bei `min_white_w` noch passt, abwechselnd unten und oben.
    /// Passen schon die Noten allein nicht, werden die Tasten schmaler als `min_white_w`.
    pub fn fit_zoomed(
        range: KeyRange,
        notes: Option<(u8, u8)>,
        width: f32,
        min_white_w: f32,
        max_white_w: f32,
    ) -> KeyLayout {
        let fits = |r: &KeyRange| r.white_count() as f32 * min_white_w <= width + 1e-3;
        let Some((lo, hi)) = notes.filter(|_| !fits(&range)) else {
            return KeyLayout::fit(range, width, max_white_w);
        };
        let mut zoomed = KeyRange::spanning(lo, hi);
        let mut down = true;
        loop {
            let (first, second) = if down {
                (zoomed.grow_down(), zoomed.grow_up())
            } else {
                (zoomed.grow_up(), zoomed.grow_down())
            };
            let inside = |r: &KeyRange| r.first >= range.first && r.last <= range.last;
            match first.or(second).filter(|r| inside(r) && fits(r)) {
                Some(r) => zoomed = r,
                None => break,
            }
            down = !down;
        }
        KeyLayout::fit(zoomed, width, max_white_w)
    }

    pub fn width(&self) -> f32 {
        self.range.white_count() as f32 * self.white_w
    }

    /// Left edge of the key, relative to the left edge of the keyboard.
    pub fn key_x(&self, midi: u8) -> f32 {
        let white = (global_white_index(midi) - global_white_index(self.range.first)) as f32;
        let x = white * self.white_w;
        if is_black(midi) {
            x + self.white_w - self.black_w / 2.0
        } else {
            x
        }
    }

    pub fn key_w(&self, midi: u8) -> f32 {
        if is_black(midi) {
            self.black_w
        } else {
            self.white_w
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_rounds_to_whole_octaves() {
        let r = KeyRange::for_notes([62, 64, 79]);
        assert_eq!(
            r,
            KeyRange {
                first: 60,
                last: 83
            }
        ); // C4–H5
        assert_eq!(r.white_count(), 14);
        assert_eq!(r.len(), 24);
    }

    #[test]
    fn range_is_clamped_to_88_keys() {
        let r = KeyRange::for_notes([10, 120]);
        assert_eq!(
            r,
            KeyRange {
                first: LOWEST_MIDI,
                last: HIGHEST_MIDI
            }
        );
        assert_eq!(r.len(), 88);
        assert_eq!(r.white_count(), 52);
        assert!(!is_black(r.first) && !is_black(r.last));
    }

    #[test]
    fn empty_song_shows_two_octaves() {
        assert_eq!(
            KeyRange::for_notes([]),
            KeyRange {
                first: 60,
                last: 83
            }
        );
    }

    #[test]
    fn layout_fits_the_width_and_matches_a_real_piano() {
        let l = KeyLayout::fit(
            KeyRange {
                first: 60,
                last: 83,
            },
            700.0,
            100.0,
        );
        assert_eq!(l.white_w, 50.0);
        assert_eq!(l.width(), 700.0);
        assert_eq!(l.key_x(60), 0.0); // C4
        assert_eq!(l.key_x(72), 350.0); // C5
        assert!(l.key_x(61) > l.key_x(60) && l.key_x(61) < l.key_x(62));
        assert!(l.key_x(83) + l.key_w(83) <= l.width());
    }

    #[test]
    fn spanning_widens_black_edges_to_white_keys() {
        assert_eq!(
            KeyRange::spanning(61, 70),
            KeyRange {
                first: 60,
                last: 71
            }
        );
        assert_eq!(
            KeyRange::spanning(64, 64),
            KeyRange {
                first: 64,
                last: 64
            }
        );
    }

    /// Passt der ganze Bereich bei 18 pt pro weißer Taste, bleibt er; sonst Zoom auf die Noten
    /// mit so viel Umgebung, wie bei 18 pt passt.
    #[test]
    fn zoomed_layout_keeps_a_minimum_key_width() {
        let full = KeyRange::for_notes([21, 108]); // 52 weiße Tasten
        let wide = KeyLayout::fit_zoomed(full, Some((30, 100)), 1120.0, 18.0, 56.0);
        assert_eq!(wide.range, full);
        assert!(wide.white_w >= 18.0);

        let narrow = KeyLayout::fit_zoomed(full, Some((40, 90)), 600.0, 18.0, 56.0);
        assert!(narrow.white_w >= 18.0, "{}", narrow.white_w);
        assert!(narrow.range.contains(40) && narrow.range.contains(90));
        assert!(narrow.range.white_count() as f32 * 18.0 <= 600.0);
        assert!(narrow.width() <= 600.0 + 1e-3);
        // Mehr Umgebung passt nicht mehr (eine weiße Taste mehr wäre unter 18 pt).
        assert!((narrow.range.white_count() + 1) as f32 * 18.0 > 600.0);
        assert!(!is_black(narrow.range.first) && !is_black(narrow.range.last));

        // Noten allein schon zu breit: alle Noten bleiben sichtbar, Tasten werden schmaler.
        let tight = KeyLayout::fit_zoomed(full, Some((21, 108)), 600.0, 18.0, 56.0);
        assert_eq!(tight.range, full);
        assert!(tight.white_w < 18.0);
    }

    #[test]
    fn layout_starting_on_a0() {
        let l = KeyLayout::fit(KeyRange::for_notes([0, 127]), 520.0, 100.0);
        assert_eq!(l.white_w, 10.0);
        assert_eq!(l.key_x(21), 0.0); // A0
        assert_eq!(l.key_x(23), 10.0); // H0
        assert_eq!(l.key_x(24), 20.0); // C1
        assert_eq!(l.key_x(108), 510.0); // C8
    }
}
