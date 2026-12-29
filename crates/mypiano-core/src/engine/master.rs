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

/// Größter Ausgleich: +18 dB (kleiner geht bis Stille).
pub const MAX_GAIN: f32 = 7.943_282;

/// So lange gleitet ein neuer Gain (kein Knacken beim Nachjustieren).
pub const GAIN_RAMP_S: f64 = 0.05;

/// Was die Engine am Ende jedes Render-Durchgangs auf die gemischten Samples anwendet:
/// Gain (Lautstärke-Ausgleich der SoundFont), dann der weiche Clipper.
#[derive(Debug, Clone)]
pub struct Master {
    enabled: bool,
    gain: f32,
    target: f32,
    step: f32,
    /// Frames bis zum Ziel (0 = keine Rampe).
    ramp: u32,
}

impl Default for Master {
    fn default() -> Master {
        Master::off()
    }
}

/// Gain auf `[0, MAX_GAIN]`, Unsinn (NaN) → 1.
fn sane(gain: f32) -> f32 {
    if gain.is_nan() {
        1.0
    } else {
        gain.clamp(0.0, MAX_GAIN)
    }
}

impl Master {
    /// Keine Stufe: Samples gehen unverändert hinaus, ein Gain wird ignoriert (MIDI-Ausgang,
    /// Tests).
    pub fn off() -> Master {
        Master {
            enabled: false,
            gain: 1.0,
            target: 1.0,
            step: 0.0,
            ramp: 0,
        }
    }

    /// Für den eingebauten Klang: `gain` gilt **sofort** (ein neuer Stream setzt mit seinem
    /// Ausgleich ein), dann der weiche Clipper.
    pub fn built_in(gain: f32) -> Master {
        let gain = sane(gain);
        Master {
            enabled: true,
            gain,
            target: gain,
            step: 0.0,
            ramp: 0,
        }
    }

    pub fn is_limiting(&self) -> bool {
        self.enabled
    }

    /// Ziel-Gain (nach der Rampe).
    pub fn target_gain(&self) -> f32 {
        self.target
    }

    /// Neuer Gain, gleitet linear über [`GAIN_RAMP_S`].
    pub fn set_gain(&mut self, gain: f32, sample_rate: f64) {
        if !self.enabled {
            return;
        }
        let gain = sane(gain);
        let frames = (GAIN_RAMP_S * sample_rate).round().max(1.0) as u32;
        self.target = gain;
        self.step = (gain - self.gain) / frames as f32;
        self.ramp = frames;
    }

    /// Auf einen gemischten Stereo-Puffer anwenden.
    pub fn apply(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.enabled {
            return;
        }
        if self.ramp == 0 && self.gain == 1.0 {
            // Ohne Ausgleich: nur der Clipper, unter der Schwelle bitgleich.
            for x in left.iter_mut().chain(right.iter_mut()) {
                *x = soft_clip(*x);
            }
            return;
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            if self.ramp > 0 {
                self.ramp -= 1;
                // Vom Ziel aus gerechnet: keine aufsummierte Rundung, am Ende genau das Ziel.
                self.gain = self.target - self.step * self.ramp as f32;
            }
            *l = soft_clip(*l * self.gain);
            *r = soft_clip(*r * self.gain);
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
        Master::built_in(1.0).apply(&mut left, &mut right);
        assert!(left.iter().chain(&right).all(|x| x.abs() <= 1.0));
        assert_eq!(right[1], 0.1);
    }

    #[test]
    fn gain_starts_at_once_and_glides_without_jumps() {
        let sr = 48_000.0;
        let mut m = Master::built_in(0.5);
        let mut left = [0.4; 64];
        let mut right = [0.4; 64];
        m.apply(&mut left, &mut right);
        assert!(left.iter().all(|&x| x == 0.2), "sofort mit dem Gain");

        m.set_gain(1.0, sr);
        let ramp = (GAIN_RAMP_S * sr) as usize;
        let mut left = vec![0.4; ramp + 100];
        let mut right = left.clone();
        m.apply(&mut left, &mut right);
        let step = 0.4 * 0.5 / ramp as f32;
        for w in left.windows(2) {
            assert!(w[1] >= w[0] && w[1] - w[0] <= step * 1.01, "{w:?}");
        }
        assert!(left[ramp - 2] < 0.4);
        assert_eq!(left[ramp - 1], 0.4);
        assert_eq!(*left.last().unwrap(), 0.4);
        assert_eq!(m.target_gain(), 1.0);
        // Zurück bei 1: wieder bitgleich, ohne Multiplikation.
        let mut left = [0.3f32; 8];
        let mut right = [0.1f32; 8];
        m.apply(&mut left, &mut right);
        assert_eq!(left, [0.3; 8]);
    }

    #[test]
    fn gain_is_clamped_and_clipped() {
        let mut m = Master::built_in(f32::INFINITY);
        assert_eq!(m.target_gain(), MAX_GAIN);
        let mut left = [0.5; 4];
        let mut right = [-0.5; 4];
        m.apply(&mut left, &mut right);
        assert!(left.iter().chain(&right).all(|x| x.abs() <= 1.0));
        assert_eq!(Master::built_in(f32::NAN).target_gain(), 1.0);
        assert_eq!(Master::built_in(-2.0).target_gain(), 0.0);
        let mut off = Master::off();
        off.set_gain(0.1, 48_000.0);
        let mut left = [0.5; 4];
        off.apply(&mut left, &mut [0.5; 4]);
        assert_eq!(left, [0.5; 4]);
    }
}
