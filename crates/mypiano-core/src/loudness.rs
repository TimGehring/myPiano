//! Lautheit nach ITU-R BS.1770-4 (integriert, LUFS) für den Lautstärke-Ausgleich der
//! SoundFonts ([[loudness]], [[0028-limiter-und-lautstaerke-ausgleich]]). Rein: Samples hinein,
//! Zahl heraus; das Rendern macht die App (`adapters::offline`).
//!
//! K-Filter (Shelf + Hochpass) pro Kanal, mittlere Leistung in Blöcken zu 400 ms mit 100 ms
//! Schritt, Gate −70 LUFS absolut und −10 LU relativ, `L = −0,691 + 10·log10(Σ Kanäle)`.

/// Ein Biquad (Direktform I, f64).
#[derive(Debug, Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Biquad {
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// Die beiden Stufen des K-Filters für `sample_rate` (Formeln wie in BS.1770 bzw. libebur128,
/// bei 48 kHz genau die Koeffizienten der Norm).
fn k_filter(sample_rate: f64) -> [Biquad; 2] {
    use std::f64::consts::PI;
    // Stufe 1: Höhen-Shelf (Kopf-Modell), +4 dB.
    let (f0, gain_db, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (PI * f0 / sample_rate).tan();
    let vh = 10f64.powf(gain_db / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad {
        b: [
            (vh + vb * k / q + k * k) / a0,
            2.0 * (k * k - vh) / a0,
            (vh - vb * k / q + k * k) / a0,
        ],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        ..Biquad::default()
    };
    // Stufe 2: Hochpass (RLB), ~38 Hz.
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (PI * f0 / sample_rate).tan();
    let a0 = 1.0 + k / q + k * k;
    let high_pass = Biquad {
        b: [1.0, -2.0, 1.0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        ..Biquad::default()
    };
    [shelf, high_pass]
}

const ABSOLUTE_GATE_LUFS: f64 = -70.0;
const RELATIVE_GATE_LU: f64 = -10.0;

fn lufs(power: f64) -> f64 {
    -0.691 + 10.0 * power.log10()
}

/// Misst ein Stereo-Signal (verschränkt) Stück für Stück.
#[derive(Debug, Clone)]
pub struct Meter {
    filters: [[Biquad; 2]; 2],
    /// Frames pro 100-ms-Schritt.
    hop: usize,
    /// Frames im laufenden Schritt und dessen Energie (Summe beider Kanäle).
    in_hop: usize,
    hop_energy: f64,
    /// Energie der letzten vier Schritte (= ein 400-ms-Block).
    recent: [f64; 4],
    hops: usize,
    /// Mittlere Leistung jedes fertigen Blocks.
    blocks: Vec<f64>,
}

impl Meter {
    pub fn new(sample_rate: u32) -> Meter {
        let sr = f64::from(sample_rate.max(1));
        let filter = k_filter(sr);
        Meter {
            filters: [filter, filter],
            hop: ((0.1 * sr).round() as usize).max(1),
            in_hop: 0,
            hop_energy: 0.0,
            recent: [0.0; 4],
            hops: 0,
            blocks: Vec::new(),
        }
    }

    /// Weitere Samples, Stereo verschränkt (L, R, L, R, …).
    pub fn push(&mut self, interleaved: &[f32]) {
        for frame in interleaved.as_chunks::<2>().0 {
            let mut energy = 0.0;
            for (channel, &x) in self.filters.iter_mut().zip(frame) {
                let shelved = channel[0].process(f64::from(x));
                let y = channel[1].process(shelved);
                energy += y * y;
            }
            self.hop_energy += energy;
            self.in_hop += 1;
            if self.in_hop == self.hop {
                self.recent = [
                    self.recent[1],
                    self.recent[2],
                    self.recent[3],
                    self.hop_energy,
                ];
                self.hops += 1;
                if self.hops >= 4 {
                    let sum: f64 = self.recent.iter().sum();
                    self.blocks.push(sum / (4 * self.hop) as f64);
                }
                self.in_hop = 0;
                self.hop_energy = 0.0;
            }
        }
    }

    /// Integrierte Lautheit in LUFS; `None`, solange kein Block über dem absoluten Gate liegt
    /// (Stille, kürzer als 400 ms).
    pub fn integrated(&self) -> Option<f64> {
        let mean = |threshold: f64| {
            let (sum, n) = self
                .blocks
                .iter()
                .filter(|&&p| p > 0.0 && lufs(p) > threshold)
                .fold((0.0, 0usize), |(s, n), &p| (s + p, n + 1));
            (n > 0).then(|| sum / n as f64)
        };
        let ungated = mean(ABSOLUTE_GATE_LUFS)?;
        let relative = lufs(ungated) + RELATIVE_GATE_LU;
        mean(relative.max(ABSOLUTE_GATE_LUFS)).map(lufs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(sr: u32, freq: f64, amp: f64, seconds: f64, left_only: bool) -> Vec<f32> {
        let n = (seconds * f64::from(sr)) as usize;
        let mut out = Vec::with_capacity(2 * n);
        for i in 0..n {
            let x =
                (amp * (2.0 * std::f64::consts::PI * freq * i as f64 / f64::from(sr)).sin()) as f32;
            out.push(x);
            out.push(if left_only { 0.0 } else { x });
        }
        out
    }

    #[test]
    fn k_filter_matches_the_standard_at_48k() {
        let [shelf, high_pass] = k_filter(48_000.0);
        let close = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-8);
        assert!(close(
            &shelf.b,
            &[1.53512485958697, -2.69169618940638, 1.19839281085285]
        ));
        assert!(close(&shelf.a, &[-1.69065929318241, 0.73248077421585]));
        assert!(close(&high_pass.b, &[1.0, -2.0, 1.0]));
        assert!(close(&high_pass.a, &[-1.99004745483398, 0.99007225036621]));
    }

    #[test]
    fn full_scale_sine_on_one_channel_is_minus_three() {
        // BS.1770: 997 Hz, 0 dBFS, ein Kanal → −3,01 LKFS.
        for sr in [44_100, 48_000, 96_000] {
            let mut m = Meter::new(sr);
            m.push(&sine(sr, 997.0, 1.0, 5.0, true));
            let l = m.integrated().unwrap();
            assert!((l + 3.01).abs() < 0.05, "{sr}: {l}");
        }
    }

    #[test]
    fn doubling_amplitude_adds_six_db_and_both_channels_three() {
        let loud = |amp, left_only| {
            let mut m = Meter::new(48_000);
            m.push(&sine(48_000, 1000.0, amp, 3.0, left_only));
            m.integrated().unwrap()
        };
        assert!((loud(0.5, true) - loud(0.25, true) - 6.02).abs() < 0.02);
        assert!((loud(0.5, false) - loud(0.5, true) - 3.01).abs() < 0.02);
    }

    #[test]
    fn gates_ignore_silence_and_quiet_parts() {
        let mut m = Meter::new(48_000);
        m.push(&vec![0.0; 2 * 48_000]);
        assert_eq!(m.integrated(), None, "Stille");
        m.push(&sine(48_000, 1000.0, 0.5, 3.0, false));
        let tone = m.integrated().unwrap();
        // Lange Stille: zählt nicht (nur die drei Übergangsblöcke drücken etwas).
        m.push(&vec![0.0; 2 * 10 * 48_000]);
        let with_silence = m.integrated().unwrap();
        assert!((with_silence - tone).abs() < 0.3, "{tone} / {with_silence}");
        // Ein sehr leiser Teil (−40 dB) fällt durch das relative Gate.
        m.push(&sine(48_000, 1000.0, 0.005, 5.0, false));
        let with_quiet = m.integrated().unwrap();
        assert!((with_quiet - with_silence).abs() < 1e-9, "{with_quiet}");
        assert!(Meter::new(48_000).integrated().is_none());
    }
}
