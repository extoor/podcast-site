//! The sound as presets see it: the waveform of the last moment (576 samples a channel, on
//! the scale of 8-bit audio, ±128), its spectrum, and the loudness of three bands (bass,
//! mid, treble) relative to the last seconds: `bass` is about 1 on average, above 1 on a
//! beat; `bass_att` is the same, smoothed.
//!
//! The analysis follows MilkDrop 2 (`CPluginShell::AnalyzeNewSound`,
//! `CPlugin::DoCustomSoundAnalysis` and its `FFT` class), so the presets move as their authors
//! saw them move:
//!
//! Copyright 2005-2013 Nullsoft, Inc. All rights reserved.
//!
//! Redistribution and use in source and binary forms, with or without modification, are
//! permitted provided that the following conditions are met:
//!
//! * Redistributions of source code must retain the above copyright notice, this list of
//!   conditions and the following disclaimer.
//! * Redistributions in binary form must reproduce the above copyright notice, this list of
//!   conditions and the following disclaimer in the documentation and/or other materials
//!   provided with the distribution.
//! * Neither the name of Nullsoft nor the names of its contributors may be used to endorse or
//!   promote products derived from this software without specific prior written permission.
//!
//! THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS
//! OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF
//! MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE
//! COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
//! EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
//! SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
//! HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR
//! TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
//! SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

/// Waveform samples a channel, as Winamp gave them.
pub const SAMPLES: usize = 576;
/// Frequencies of the spectrum (0 to half the sample rate).
pub const FREQS: usize = 512;
/// Waveform samples a frame draws: the first of [`SAMPLES`] after the alignment
/// (MilkDrop's `NUM_WAVEFORM_SAMPLES`).
pub const DRAWN: usize = 480;
/// Levels of the alignment's search: log2 of the room to shift in (576 − 480).
const OCTAVES: usize = 6;

/// A frame's sound.
#[derive(Clone)]
pub struct Sound {
    /// Left and right, ±128.
    pub wave: [[f32; SAMPLES]; 2],
    /// The spectrum of each channel (custom waves with `bSpectrum`).
    pub spectrum: [[f32; FREQS]; 2],
    /// The spectrum of the left channel, as the bands are measured on it (main wave mode 8).
    pub spec_left: [f32; FREQS],
    /// Bass, mid, treble: now, smoothed, over the last seconds.
    pub imm: [f32; 3],
    pub avg: [f32; 3],
    pub long_avg: [f32; 3],
    /// `imm` and `avg` relative to `long_avg`: the presets' `bass` and `bass_att`.
    pub imm_rel: [f32; 3],
    pub avg_rel: [f32; 3],
    fft: Fft,
    /// projectM's: on the first 480 samples (`MilkdropFFT{WaveformSamples, …}`), MilkDrop's
    /// on all 576.
    fft_projectm: Fft,
    /// The last frame's aligned waveform, its levels halved again and again.
    old: [[[f32; SAMPLES]; OCTAVES]; 2],
}

impl Default for Sound {
    fn default() -> Self {
        Sound {
            wave: [[0.0; SAMPLES]; 2],
            spectrum: [[0.0; FREQS]; 2],
            spec_left: [0.0; FREQS],
            imm: [0.0; 3],
            avg: [0.0; 3],
            long_avg: [0.0; 3],
            // nothing heard yet: MilkDrop's sound starts zeroed (memset), and the init code
            // of the first preset sees 0
            imm_rel: [0.0; 3],
            avg_rel: [0.0; 3],
            fft: Fft::new(SAMPLES, FREQS, false),
            fft_projectm: Fft::new(DRAWN, FREQS, true),
            old: [[[0.0; SAMPLES]; OCTAVES]; 2],
        }
    }
}

/// The equivalent of a per-frame rate tuned at `fps1` frames a second, at `fps`.
pub fn rate_at(rate: f32, fps1: f32, fps: f32) -> f32 {
    // two powers, as MilkDrop's AdjustRateToFPS (a second's rate, then a frame's): the
    // bands' last bits depend on it
    rate.powf(fps1).powf(1.0 / fps.max(1.0))
}

impl Sound {
    /// Takes a new frame: `left` and `right` are the last [`SAMPLES`] samples (or fewer: the
    /// rest is silence), in −1..1; `frame` counts frames from the start, `fps` is the rate.
    /// `projectm`: measured as projectM measures it — the samples not cut to 8 bits, the
    /// spectra of the first 480 samples, the bands on the damped spectrum of the left
    /// channel, not on its plain one.
    pub fn update(&mut self, left: &[f32], right: &[f32], frame: u64, fps: f32, projectm: bool) {
        for (ch, src) in [left, right].into_iter().enumerate() {
            for (i, w) in self.wave[ch].iter_mut().enumerate() {
                let s = src.get(i).copied().unwrap_or(0.0);
                *w = if projectm {
                    s * 128.0
                } else {
                    // 8-bit samples in Winamp: the 16-bit sample's high byte, signed — a
                    // shift, so down, not toward 0: the faintest negative sample is −1, and a
                    // quiet start is already sound to MilkDrop
                    ((s * 32767.0).clamp(-32768.0, 32767.0).trunc() / 256.0).floor()
                };
            }
        }
        // the spectra of the shell: the input damped a little against high-frequency noise
        let mut damped = [0.0f32; SAMPLES];
        for ch in 0..2 {
            let w = &self.wave[ch];
            let mut old = 0;
            for i in 0..SAMPLES {
                damped[i] = 0.5 * (w[i] + w[old]);
                old = i;
            }
            let fft = if projectm {
                &mut self.fft_projectm
            } else {
                &mut self.fft
            };
            fft.run(&damped, &mut self.spectrum[ch]);
        }
        // then the waveform is aligned with the last frame's (the spectra above are taken
        // before: AnalyzeNewSound, then AlignWaves)
        if !projectm {
            for ch in 0..2 {
                align(&mut self.wave[ch], &mut self.old[ch]);
            }
        }
        // the bands: the lower half of the left channel's spectrum in three — MilkDrop's
        // DoCustomSoundAnalysis runs later, on the aligned waveform
        if projectm {
            self.spec_left = self.spectrum[0];
        } else {
            self.fft.run(&self.wave[0], &mut self.spec_left);
        }
        for i in 0..3 {
            let (start, end) = (FREQS * i / 6, FREQS * (i + 1) / 6);
            self.imm[i] = self.spec_left[start..end].iter().sum();
        }
        for i in 0..3 {
            let rate = if self.imm[i] > self.avg[i] { 0.2 } else { 0.5 };
            let rate = rate_at(rate, 30.0, fps);
            self.avg[i] = self.avg[i] * rate + self.imm[i] * (1.0 - rate);
            let rate = if frame < 50 { 0.9 } else { 0.992 };
            let rate = rate_at(rate, 30.0, fps);
            self.long_avg[i] = self.long_avg[i] * rate + self.imm[i] * (1.0 - rate);
            let quiet = self.long_avg[i].abs() < 0.001;
            self.imm_rel[i] = if quiet {
                1.0
            } else {
                self.imm[i] / self.long_avg[i]
            };
            self.avg_rel[i] = if quiet {
                1.0
            } else {
                self.avg[i] / self.long_avg[i]
            };
        }
        // projectM aligns its waveform last
        if projectm {
            for ch in 0..2 {
                align(&mut self.wave[ch], &mut self.old[ch]);
            }
        }
    }
}

/// The weights of the alignment's comparison at each level: a pyramid, its middle
/// steepened, so the middle third counts.
fn weights() -> &'static [[f32; SAMPLES]; OCTAVES] {
    static W: std::sync::OnceLock<[[f32; SAMPLES]; OCTAVES]> = std::sync::OnceLock::new();
    W.get_or_init(|| {
        let mut w = [[0.0; SAMPLES]; OCTAVES];
        for (o, w) in w.iter_mut().enumerate() {
            let compare = (SAMPLES >> o) - ((SAMPLES - DRAWN) >> o);
            for (n, w) in w.iter_mut().enumerate().take(compare) {
                let x = if n < compare / 2 {
                    (n * 2) as f32 / compare as f32
                } else {
                    ((compare - 1 - n) * 2) as f32 / compare as f32
                };
                *w = ((x - 0.8) * 5.0 + 0.8).clamp(0.0, 1.0);
            }
        }
        w
    })
}

/// Halves `mips[0]` into the levels above it.
fn halve(mips: &mut [[f32; SAMPLES]; OCTAVES]) {
    for o in 1..OCTAVES {
        for n in 0..SAMPLES >> o {
            mips[o][n] = 0.5 * (mips[o - 1][n * 2] + mips[o - 1][n * 2 + 1]);
        }
    }
}

/// MilkDrop's `AlignWaves`: finds the shift (0 to 96 samples) at which the waveform's
/// first [`DRAWN`] samples best match the last frame's, coarse to fine over the halved
/// levels, and moves them to the start (the rest then 0), so a steady tone stands still.
fn align(wave: &mut [f32; SAMPLES], old: &mut [[f32; SAMPLES]; OCTAVES]) {
    let w = weights();
    let mut new = [[0.0; SAMPLES]; OCTAVES];
    new[0] = *wave;
    halve(&mut new);
    let mut offset = 0;
    let (mut n1, mut n2) = (0usize, (SAMPLES - DRAWN) >> (OCTAVES - 1));
    for o in (0..OCTAVES).rev() {
        let compare = (SAMPLES >> o) - ((SAMPLES - DRAWN) >> o);
        let first = w[o][..compare]
            .iter()
            .position(|&x| x != 0.0)
            .unwrap_or(compare);
        let last = w[o][..compare].iter().rposition(|&x| x != 0.0).unwrap_or(0);
        let mut best: Option<(usize, f32)> = None;
        for n in n1..n2 {
            let mut err = 0.0f32;
            for i in first..=last {
                err += ((new[o][i + n] - old[o][i]) * w[o][i]).abs();
            }
            if best.is_none_or(|(_, e)| err < e) {
                best = Some((n, err));
            }
        }
        let found = best.map_or(0, |(n, _)| n);
        if o > 0 {
            n1 = (found * 2).saturating_sub(1);
            n2 = (found * 2 + 3).min((SAMPLES - DRAWN) >> (o - 1));
        } else {
            offset = found;
        }
    }
    if offset > 0 {
        wave.copy_within(offset..offset + DRAWN, 0);
        wave[DRAWN..].fill(0.0);
    }
    old[0] = *wave;
    halve(old);
}

/// MilkDrop's FFT: `samples_in` samples with a sine envelope, zero-padded to twice the
/// output, magnitudes equalized on a log scale.
#[derive(Clone)]
struct Fft {
    n: usize,
    /// projectM's own arithmetic (its `MilkdropFFT`): the magnitude by `hypot`.
    projectm: bool,
    envelope: Vec<f32>,
    equalize: Vec<f32>,
    bitrev: Vec<usize>,
    cossin: Vec<(f32, f32)>,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Fft {
    /// `projectm`: the tables and the magnitude as projectM's `MilkdropFFT` computes them
    /// (its last bits differ from MilkDrop's).
    fn new(samples_in: usize, samples_out: usize, projectm: bool) -> Fft {
        let n = samples_out * 2;
        let mut bitrev: Vec<usize> = (0..n).collect();
        let mut j = 0;
        for i in 0..n {
            if j > i {
                bitrev.swap(i, j);
            }
            let mut m = n >> 1;
            while m >= 1 && j >= m {
                j -= m;
                m >>= 1;
            }
            j += m;
        }
        let mut cossin = Vec::new();
        let mut size = 2;
        while size <= n {
            let theta = -2.0 * std::f32::consts::PI / size as f32;
            cossin.push((theta.cos(), theta.sin()));
            size <<= 1;
        }
        // as MilkDrop's InitEnvelopeTable: 1/n, then times 2π (its 6.2831853f is TAU as a float)
        let mult = if projectm {
            // 1/n · 2 · π, two products
            1.0 / samples_in as f32 * 2.0 * std::f32::consts::PI
        } else {
            1.0 / samples_in as f32 * std::f32::consts::TAU
        };
        let envelope: Vec<f32> = (0..samples_in)
            .map(|i| 0.5 + 0.5 * (i as f32 * mult - std::f32::consts::FRAC_PI_2).sin())
            .collect();
        let half = n / 2;
        let inv_half = 1.0 / half as f32;
        let equalize: Vec<f32> = (0..half)
            .map(|i| {
                if projectm {
                    // times the reciprocal, as projectM
                    -0.02 * ((half - i) as f32 * inv_half).ln()
                } else {
                    -0.02 * ((half - i) as f32 / half as f32).ln()
                }
            })
            .collect();
        Fft {
            n,
            projectm,
            envelope,
            equalize,
            bitrev,
            cossin,
            re: vec![0.0; n],
            im: vec![0.0; n],
        }
    }

    fn run(&mut self, input: &[f32], out: &mut [f32]) {
        let n = self.n;
        for i in 0..n {
            let idx = self.bitrev[i];
            self.re[i] = match (input.get(idx), self.envelope.get(idx)) {
                (Some(x), Some(e)) => x * e,
                _ => 0.0,
            };
            self.im[i] = 0.0;
        }
        let mut size = 2;
        let mut t = 0;
        while size <= n {
            let (wpr, wpi) = self.cossin[t];
            let (mut wr, mut wi) = (1.0f32, 0.0f32);
            let half = size >> 1;
            for m in 0..half {
                let mut i = m;
                while i < n {
                    let j = i + half;
                    let tr = wr * self.re[j] - wi * self.im[j];
                    let ti = wr * self.im[j] + wi * self.re[j];
                    self.re[j] = self.re[i] - tr;
                    self.im[j] = self.im[i] - ti;
                    self.re[i] += tr;
                    self.im[i] += ti;
                    i += size;
                }
                let w = wr;
                wr = w * wpr - wi * wpi;
                wi = wi * wpr + w * wpi;
            }
            size <<= 1;
            t += 1;
        }
        for (i, o) in out.iter_mut().enumerate().take(n / 2) {
            // projectM: std::abs of a complex<float>, hypotf
            let m = if self.projectm {
                self.re[i].hypot(self.im[i])
            } else {
                (self.re[i] * self.re[i] + self.im[i] * self.im[i]).sqrt()
            };
            *o = self.equalize[i] * m;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, rate: f32, amp: f32) -> Vec<f32> {
        (0..SAMPLES)
            .map(|i| amp * (std::f32::consts::TAU * freq * i as f32 / rate).sin())
            .collect()
    }

    #[test]
    fn a_tone_lands_in_its_bin() {
        let mut fft = Fft::new(SAMPLES, FREQS, false);
        let mut out = [0.0; FREQS];
        // bin k is k/1024 of the sample rate
        let wave: Vec<f32> = sine(100.0 * 44100.0 / 1024.0, 44100.0, 100.0);
        fft.run(&wave, &mut out);
        let peak = (0..FREQS)
            .max_by(|&a, &b| out[a].total_cmp(&out[b]))
            .unwrap();
        assert_eq!(peak, 100);
    }

    #[test]
    fn bands_are_relative_to_the_past() {
        let mut s = Sound::default();
        let bass = sine(100.0, 44100.0, 0.5);
        for frame in 0..3000 {
            s.update(&bass, &bass, frame, 60.0, false);
        }
        // a steady tone: its band is at its average, the others quiet
        assert!((s.imm_rel[0] - 1.0).abs() < 0.01, "{:?}", s.imm_rel);
        assert!((s.avg_rel[0] - 1.0).abs() < 0.01);
        // twice as loud: above the average
        let loud = sine(100.0, 44100.0, 1.0);
        s.update(&loud, &loud, 3000, 60.0, false);
        assert!(s.imm_rel[0] > 1.8, "{:?}", s.imm_rel);
        assert!(s.avg_rel[0] > 1.0 && s.avg_rel[0] < s.imm_rel[0]);
        // silence from the start: everything 1
        let mut q = Sound::default();
        q.update(&[], &[], 0, 60.0, false);
        assert_eq!(q.imm_rel, [1.0; 3]);
    }

    #[test]
    fn a_steady_tone_stands_still() {
        // a tone of 64 samples a period; each frame's window starts 735 samples on (60 fps
        // at 44.1 kHz), a phase of 31 samples further each time
        let tone: Vec<f32> = (0..20000)
            .map(|i| 0.5 * (std::f32::consts::TAU * i as f32 / 64.0).sin())
            .collect();
        let mut s = Sound::default();
        let mut last = [0.0f32; DRAWN];
        for frame in 0..10 {
            let w = &tone[frame * 735..frame * 735 + SAMPLES];
            s.update(w, w, frame as u64, 60.0, false);
            if frame > 1 {
                let diff = (0..DRAWN)
                    .map(|i| (s.wave[0][i] - last[i]).abs())
                    .fold(0.0, f32::max);
                assert!(diff <= 1.0, "frame {frame}: {diff}");
                assert_eq!(s.wave[0][DRAWN..], [0.0; SAMPLES - DRAWN]);
            }
            last.copy_from_slice(&s.wave[0][..DRAWN]);
        }
    }
}
