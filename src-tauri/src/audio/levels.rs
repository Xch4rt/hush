//! Level metering for the waveform and a light energy-based voice detector.

/// One-pole envelope follower with separate attack and release times,
/// mapped to a perceptual 0–1 scale.
#[derive(Debug, Clone)]
pub struct Envelope {
    attack_s: f32,
    release_s: f32,
    value: f32,
}

impl Envelope {
    /// Hush defaults: ~35 ms attack, ~160 ms release.
    pub fn new(attack_s: f32, release_s: f32) -> Self {
        Self { attack_s, release_s, value: 0.0 }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    /// Feed the RMS of a block lasting `dt` seconds; returns the new level.
    pub fn update(&mut self, block_rms: f32, dt: f32) -> f32 {
        let target = to_unit(block_rms);
        let tau = if target > self.value { self.attack_s } else { self.release_s };
        let k = 1.0 - (-dt / tau).exp();
        self.value += (target - self.value) * k;
        if self.value < 1e-4 {
            self.value = 0.0;
        }
        self.value
    }
}

/// dBFS → 0..1, with −58 dB as silence and −12 dB as full scale.
pub fn to_unit(rms: f32) -> f32 {
    if rms <= 0.0 {
        return 0.0;
    }
    let db = 20.0 * rms.log10();
    ((db + 58.0) / 46.0).clamp(0.0, 1.0)
}

pub fn rms(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

/// Frame-based voice activity: a frame is speech when its energy clearly
/// exceeds an adaptive noise floor. Used to skip decoding pure silence so the
/// recogniser never invents text.
#[derive(Debug, Clone)]
pub struct Vad {
    noise: f32,
    pub frame: usize,
}

pub const VAD_MIN_RMS: f32 = 0.004;

impl Default for Vad {
    fn default() -> Self {
        Self { noise: 0.002, frame: 480 } // 30 ms at 16 kHz
    }
}

impl Vad {
    /// Returns the number of speech frames in `x`.
    pub fn speech_frames(&mut self, x: &[f32]) -> usize {
        let mut speech = 0;
        for f in x.chunks(self.frame) {
            let e = rms(f);
            let threshold = (self.noise * 3.0).max(VAD_MIN_RMS);
            if e > threshold {
                speech += 1;
            } else {
                // Track the floor slowly upward, quickly downward.
                let k = if e < self.noise { 0.2 } else { 0.02 };
                self.noise += (e - self.noise) * k;
            }
        }
        speech
    }
}

/// Count speech frames without updating any state.
pub fn has_speech(x: &[f32], min_frames: usize) -> bool {
    let mut v = Vad::default();
    v.speech_frames(x) >= min_frames
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attack_is_fast_and_release_slow() {
        let mut e = Envelope::new(0.035, 0.160);
        let dt = 1.0 / 60.0;
        // ~35 ms of loud signal reaches most of the target.
        let mut v = 0.0;
        for _ in 0..3 {
            v = e.update(0.25, dt);
        }
        let target = to_unit(0.25);
        assert!(v > 0.7 * target, "attack {v} vs {target}");
        // After 50 ms of silence it is still clearly above zero…
        for _ in 0..3 {
            v = e.update(0.0, dt);
        }
        assert!(v > 0.3 * target, "release too fast {v}");
        // …and after 800 ms it is gone.
        for _ in 0..48 {
            v = e.update(0.0, dt);
        }
        assert!(v < 0.02);
    }

    #[test]
    fn unit_scale_bounds() {
        assert_eq!(to_unit(0.0), 0.0);
        assert_eq!(to_unit(1.0), 1.0);
        assert!(to_unit(0.001) < 0.05);
    }

    #[test]
    fn vad_ignores_silence_and_low_noise() {
        let silence = vec![0f32; 16_000];
        assert!(!has_speech(&silence, 3));
        let noise: Vec<f32> = (0..16_000).map(|i| ((i * 7919 % 97) as f32 / 97.0 - 0.5) * 0.004).collect();
        assert!(!has_speech(&noise, 3));
    }

    #[test]
    fn vad_detects_voice_like_energy() {
        let voice: Vec<f32> = (0..16_000).map(|i| (i as f32 * 0.05).sin() * 0.2).collect();
        assert!(has_speech(&voice, 3));
    }
}
