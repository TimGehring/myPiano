//! Die Master-Stufe am Ausgang des eingebauten Klangs: weicher Clipper ([[0028-limiter-und-lautstaerke-ausgleich]]).
//!
//! Läuft im Audio-Callback nach dem Mischen von Song- und Live-Synth: ohne Zustand, ohne Lock,
//! ohne Allokation. Für einen MIDI-Ausgang (stiller Takt) bleibt sie aus.

/// Ab hier greift der Clipper: −2 dBFS. Darunter bleibt jedes Sample bitgleich.
pub const SOFT_CLIP_THRESHOLD: f32 = 0.794_328_2;

/// Weicher Clipper für ein Sample: bis [`SOFT_CLIP_THRESHOLD`] unverändert, darüber ein
/// tanh-Knie, das stetig (mit stetiger Steigung) anschließt und sich 1,0 nähert, ohne es zu
/// überschreiten. Nicht endliche Werte (NaN, ±∞ aus einem kaputten Synth) werden Stille.
#[inline]
pub fn soft_clip(x: f32) -> f32 {
    let magnitude = x.abs();
    if magnitude <= SOFT_CLIP_THRESHOLD {
        return x;
    }
    if !magnitude.is_finite() {
        return 0.0;
    }
    // 1 − T ist exakt (T liegt in [0,5; 1]), also T + (1 − T)·t ≤ 1 für t ≤ 1 auch gerundet;
    // das `min` ist nur die Versicherung.
    let knee = 1.0 - SOFT_CLIP_THRESHOLD;
    let shaped = SOFT_CLIP_THRESHOLD + knee * ((magnitude - SOFT_CLIP_THRESHOLD) / knee).tanh();
    shaped.min(1.0).copysign(x)
}

/// Was die Engine am Ende jedes Render-Durchgangs auf die gemischten Samples anwendet.
#[derive(Debug, Clone, Default)]
pub struct Master {
    limit: bool,
}

impl Master {
    /// Keine Stufe: Samples gehen unverändert hinaus (MIDI-Ausgang, Tests).
    pub fn off() -> Master {
        Master { limit: false }
    }

    /// Für den eingebauten Klang: weicher Clipper am Ausgang.
    pub fn built_in() -> Master {
        Master { limit: true }
    }

    pub fn is_limiting(&self) -> bool {
        self.limit
    }

    /// Auf einen gemischten Stereo-Puffer anwenden.
    pub fn apply(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.limit {
            return;
        }
        for x in left.iter_mut().chain(right.iter_mut()) {
            *x = soft_clip(*x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn below_threshold_is_bit_identical() {
        // Dichtes Raster über alle Beträge bis zur Schwelle, beide Vorzeichen.
        let steps = 200_000;
        for i in 0..=steps {
            let x = SOFT_CLIP_THRESHOLD * i as f32 / steps as f32;
            for x in [x, -x] {
                assert_eq!(soft_clip(x).to_bits(), x.to_bits(), "{x}");
            }
        }
        // Die Nachbarn der Schwelle und winzige Werte (subnormal, −0).
        for x in [
            SOFT_CLIP_THRESHOLD,
            f32::from_bits(SOFT_CLIP_THRESHOLD.to_bits() - 1),
            f32::MIN_POSITIVE / 2.0,
            -0.0,
        ] {
            assert_eq!(soft_clip(x).to_bits(), x.to_bits(), "{x}");
        }
    }

    #[test]
    fn never_exceeds_one() {
        let mut x = SOFT_CLIP_THRESHOLD;
        while x < 1e7 {
            for x in [x, -x] {
                let y = soft_clip(x);
                assert!(y.abs() <= 1.0, "{x} → {y}");
                assert_eq!(y.signum(), x.signum());
            }
            x *= 1.001;
        }
        assert!(soft_clip(f32::MAX) <= 1.0);
        assert!(soft_clip(f32::MIN) >= -1.0);
    }

    #[test]
    fn non_finite_becomes_silence() {
        for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(soft_clip(x), 0.0);
        }
    }

    #[test]
    fn knee_is_continuous_and_monotone() {
        let above = f32::from_bits(SOFT_CLIP_THRESHOLD.to_bits() + 1);
        assert!((soft_clip(above) - SOFT_CLIP_THRESHOLD).abs() < 1e-6);
        // Steigung direkt über der Schwelle ≈ 1 (kein Knick).
        let d = 1e-3;
        let slope = (soft_clip(SOFT_CLIP_THRESHOLD + d) - SOFT_CLIP_THRESHOLD) / d;
        assert!((slope - 1.0).abs() < 0.01, "{slope}");
        let mut last = soft_clip(SOFT_CLIP_THRESHOLD);
        let mut x = SOFT_CLIP_THRESHOLD;
        while x < 4.0 {
            x += 1e-4;
            let y = soft_clip(x);
            assert!(y >= last, "{x}");
            last = y;
        }
        // 0 dBFS hinein: noch deutlich unter 1 (das Knie beginnt sanft).
        assert!(soft_clip(1.0) < 0.98 && soft_clip(1.0) > 0.9);
    }

    #[test]
    fn off_leaves_everything_alone() {
        let mut left = [2.0, f32::NAN, -5.0];
        let mut right = [0.9, 0.1, -0.95];
        Master::off().apply(&mut left, &mut right);
        assert_eq!(left[0], 2.0);
        assert!(left[1].is_nan());
        assert_eq!(right, [0.9, 0.1, -0.95]);
        let mut left = [2.0, f32::NAN, -5.0];
        Master::built_in().apply(&mut left, &mut right);
        assert!(left.iter().chain(&right).all(|x| x.abs() <= 1.0));
        assert_eq!(right[1], 0.1);
    }
}
