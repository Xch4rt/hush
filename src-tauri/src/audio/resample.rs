//! Streaming band-limited resampler (windowed sinc, polyphase table).
//!
//! Small and dependency-free: speech only needs a clean anti-aliased
//! conversion to 16 kHz mono. Output is independent of how the input is
//! chunked, which the tests verify.

const PHASES: usize = 256;

pub struct Resampler {
    /// Input samples consumed per output sample.
    step: f64,
    half: usize,
    table: Vec<f32>,
    buf: Vec<f32>,
    /// Position of the next output sample, in input samples relative to buf[0].
    pos: f64,
    passthrough: bool,
}

fn blackman(x: f64) -> f64 {
    // x in [-1, 1]
    let t = (x + 1.0) / 2.0;
    0.42 - 0.5 * (2.0 * std::f64::consts::PI * t).cos() + 0.08 * (4.0 * std::f64::consts::PI * t).cos()
}

impl Resampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        let step = in_rate as f64 / out_rate as f64;
        let passthrough = in_rate == out_rate;
        // Cut-off slightly below the output Nyquist frequency.
        let cutoff = (out_rate as f64 / in_rate as f64).min(1.0) * 0.92;
        let half = ((16.0 / cutoff).ceil() as usize).max(8);
        let taps = 2 * half;
        let mut table = vec![0f32; (PHASES + 1) * taps];
        for p in 0..=PHASES {
            let frac = p as f64 / PHASES as f64;
            let mut sum = 0.0;
            let row = &mut table[p * taps..(p + 1) * taps];
            for (k, v) in row.iter_mut().enumerate() {
                // distance from the output instant to input tap
                let d = k as f64 - (half as f64 - 1.0) - frac;
                let x = d * cutoff;
                let sinc = if x.abs() < 1e-12 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
                let w = blackman((d / half as f64).clamp(-1.0, 1.0));
                let h = cutoff * sinc * w;
                *v = h as f32;
                sum += h;
            }
            for v in row.iter_mut() {
                *v = (*v as f64 / sum) as f32;
            }
        }
        Self { step, half, table, buf: vec![0.0; half], pos: half as f64, passthrough }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.passthrough {
            out.extend_from_slice(input);
            return;
        }
        self.buf.extend_from_slice(input);
        let taps = 2 * self.half;
        loop {
            let i0 = self.pos.floor() as usize;
            if i0 + self.half + 1 > self.buf.len() {
                break;
            }
            let frac = self.pos - i0 as f64;
            let phase = frac * PHASES as f64;
            let p0 = phase.floor() as usize;
            let t = (phase - p0 as f64) as f32;
            let r0 = &self.table[p0 * taps..(p0 + 1) * taps];
            let r1 = &self.table[(p0 + 1) * taps..(p0 + 2) * taps];
            let start = i0 + 1 - self.half;
            let window = &self.buf[start..start + taps];
            let mut acc = 0f32;
            for k in 0..taps {
                let h = r0[k] + (r1[k] - r0[k]) * t;
                acc += window[k] * h;
            }
            out.push(acc);
            self.pos += self.step;
        }
        // Drop input no longer needed, keeping `half` samples of history.
        let keep_from = (self.pos.floor() as usize).saturating_sub(self.half);
        if keep_from > 0 {
            self.buf.drain(..keep_from);
            self.pos -= keep_from as f64;
        }
    }

    /// Emit the tail by feeding silence through the filter.
    pub fn flush(&mut self, out: &mut Vec<f32>) {
        if self.passthrough {
            return;
        }
        let zeros = vec![0f32; self.half + 1];
        self.process(&zeros, out);
    }
}

/// Average interleaved channels into mono.
pub fn downmix_into(interleaved: &[f32], channels: usize, out: &mut Vec<f32>) {
    if channels <= 1 {
        out.extend_from_slice(interleaved);
        return;
    }
    let inv = 1.0 / channels as f32;
    for frame in interleaved.chunks_exact(channels) {
        out.push(frame.iter().sum::<f32>() * inv);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f64, rate: u32, secs: f64) -> Vec<f32> {
        let n = (rate as f64 * secs) as usize;
        (0..n).map(|i| (2.0 * std::f64::consts::PI * freq * i as f64 / rate as f64).sin() as f32 * 0.5).collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn run(r: &mut Resampler, x: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        r.process(x, &mut out);
        r.flush(&mut out);
        out
    }

    #[test]
    fn length_follows_ratio() {
        for in_rate in [44_100, 48_000, 96_000, 22_050] {
            let x = sine(440.0, in_rate, 1.0);
            let y = run(&mut Resampler::new(in_rate, 16_000), &x);
            assert!((y.len() as i64 - 16_000).abs() < 40, "{in_rate}: {}", y.len());
        }
    }

    #[test]
    fn passband_is_preserved() {
        let x = sine(440.0, 48_000, 1.0);
        let y = run(&mut Resampler::new(48_000, 16_000), &x);
        let mid = &y[2000..14000];
        let ratio = rms(mid) / rms(&x[6000..42000]);
        assert!((ratio - 1.0).abs() < 0.02, "gain {ratio}");
    }

    #[test]
    fn content_above_nyquist_is_rejected() {
        let x = sine(12_000.0, 48_000, 1.0);
        let y = run(&mut Resampler::new(48_000, 16_000), &x);
        assert!(rms(&y[2000..14000]) < 0.01, "alias {}", rms(&y[2000..14000]));
    }

    #[test]
    fn chunking_does_not_change_output() {
        let x = sine(1000.0, 44_100, 0.5);
        let whole = run(&mut Resampler::new(44_100, 16_000), &x);
        let mut r = Resampler::new(44_100, 16_000);
        let mut chunked = Vec::new();
        for c in x.chunks(317) {
            r.process(c, &mut chunked);
        }
        r.flush(&mut chunked);
        assert_eq!(whole.len(), chunked.len());
        for (a, b) in whole.iter().zip(&chunked) {
            assert!((a - b).abs() < 1e-5);
        }
    }

    #[test]
    fn downmix_averages_channels() {
        let mut out = Vec::new();
        downmix_into(&[1.0, 0.0, 0.5, 0.5], 2, &mut out);
        assert_eq!(out, vec![0.5, 0.5]);
    }
}
