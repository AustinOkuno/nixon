//! Pure audio helpers (no device access): format conversion, levels for the pill
//! waveform, whisper-mode gain, silence trimming and WAV encoding.

/// Mono PCM, f32 in [-1, 1].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AudioClip {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

pub const WHISPER_RATE: u32 = 16_000;

impl AudioClip {
    pub fn duration_ms(&self) -> u64 {
        if self.sample_rate == 0 {
            return 0;
        }
        self.samples.len() as u64 * 1000 / self.sample_rate as u64
    }
}

/// Analysis frame for energy-based decisions.
const FRAME_MS: u32 = 20;
/// Audio kept on both sides of detected speech by [`trim_silence`].
const TRIM_PAD_MS: u32 = 200;
/// Below this RMS nothing counts as speech (-50 dBFS).
const SPEECH_MIN_RMS: f32 = 0.003_162;
/// Loud frames must stay below this (-45 dBFS) for a clip to count as silent.
const SILENT_RMS: f32 = 0.005_623;
/// A stationary signal (no speech dynamics) quieter than this (-35 dBFS) is background noise.
const STATIONARY_NOISE_RMS: f32 = 0.017_78;
/// Maximum whisper-mode boost (30 dB).
const MAX_GAIN: f32 = 31.62;

/// Average interleaved channels to mono. A trailing partial frame is dropped.
pub fn downmix(interleaved: &[f32], channels: u16) -> Vec<f32> {
    let ch = channels.max(1) as usize;
    if ch == 1 {
        return interleaved.to_vec();
    }
    interleaved
        .chunks_exact(ch)
        .map(|f| f.iter().sum::<f32>() / ch as f32)
        .collect()
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Resample to 16 kHz for Whisper.
///
/// Polyphase windowed-sinc (Blackman, 16 zero crossings per side). When downsampling, the
/// cutoff sits at 92% of the output Nyquist so content above 8 kHz is removed instead of
/// aliasing into the speech band. A no-op at 16 kHz.
pub fn resample_to_16k(clip: &AudioClip) -> AudioClip {
    let from = clip.sample_rate as u64;
    let to = WHISPER_RATE as u64;
    if from == to || from == 0 || clip.samples.is_empty() {
        return AudioClip {
            samples: clip.samples.clone(),
            sample_rate: if from == 0 { 0 } else { WHISPER_RATE },
        };
    }
    let g = gcd(from, to);
    // Output sample n sits at input position n * step_num / step_den.
    let (step_num, step_den) = (from / g, to / g);
    // Distinct fractional phases; exact for common rates, quantized for odd ones.
    let phases = step_den.min(1024);

    let fc = 0.5 * 0.92 * (to as f64 / from as f64).min(1.0); // cycles per input sample
    let half = (16.0 / (2.0 * fc)).ceil() as i64; // taps per side
    let taps = (2 * half) as usize;
    let mut table = vec![0f32; phases as usize * taps];
    for p in 0..phases as usize {
        let frac = p as f64 / phases as f64;
        let row = &mut table[p * taps..(p + 1) * taps];
        let mut sum = 0.0;
        for (j, v) in row.iter_mut().enumerate() {
            // Distance from the output position to input tap `base - half + 1 + j`.
            let d = j as f64 - half as f64 + 1.0 - frac;
            let x = 2.0 * fc * d;
            let sinc = if x.abs() < 1e-12 {
                1.0
            } else {
                (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
            };
            // Blackman window over |d| <= half.
            let w = (d / half as f64 + 1.0) / 2.0; // 0..1
            let win = if (0.0..=1.0).contains(&w) {
                let a = std::f64::consts::TAU * w;
                0.42 - 0.5 * a.cos() + 0.08 * (2.0 * a).cos()
            } else {
                0.0
            };
            let h = sinc * win;
            *v = h as f32;
            sum += h;
        }
        // Unity DC gain for every phase.
        for v in row.iter_mut() {
            *v = (*v as f64 / sum) as f32;
        }
    }

    let input = &clip.samples;
    let n_in = input.len() as u64;
    let n_out = (n_in * step_den).div_ceil(step_num);
    let mut out = Vec::with_capacity(n_out as usize);
    for n in 0..n_out {
        let pos = n * step_num;
        let base = (pos / step_den) as i64;
        let phase = ((pos % step_den) * phases / step_den) as usize;
        let row = &table[phase * taps..(phase + 1) * taps];
        let start = base - half + 1;
        let mut acc = 0f32;
        if start >= 0 && start + taps as i64 <= n_in as i64 {
            let s = start as usize;
            for (x, h) in input[s..s + taps].iter().zip(row) {
                acc += x * h;
            }
        } else {
            for (j, h) in row.iter().enumerate() {
                let i = start + j as i64;
                if i >= 0 && (i as u64) < n_in {
                    acc += input[i as usize] * h;
                }
            }
        }
        out.push(acc);
    }
    AudioClip {
        samples: out,
        sample_rate: WHISPER_RATE,
    }
}

fn rms(chunk: &[f32]) -> f32 {
    if chunk.is_empty() {
        return 0.0;
    }
    (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt()
}

fn to_db(x: f32) -> f32 {
    20.0 * x.max(1e-10).log10()
}

/// RMS level 0..1 of a chunk, for the live waveform: dB-scaled, -60 dBFS → 0, 0 dBFS → 1.
pub fn level(chunk: &[f32]) -> f32 {
    ((to_db(rms(chunk)) + 60.0) / 60.0).clamp(0.0, 1.0)
}

fn frame_len(sample_rate: u32) -> usize {
    ((sample_rate as u64 * FRAME_MS as u64 / 1000) as usize).max(1)
}

/// RMS of every 20 ms frame (the last partial frame included).
fn frame_rms(clip: &AudioClip) -> Vec<f32> {
    clip.samples
        .chunks(frame_len(clip.sample_rate))
        .map(rms)
        .collect()
}

/// The value at quantile `q` (0..1) of `v`.
fn quantile(v: &[f32], q: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(f32::total_cmp);
    s[((s.len() - 1) as f32 * q).round() as usize]
}

/// Speech has pauses and syllables; stationary noise (fans, hiss) and empty rooms do not.
fn is_stationary(frames: &[f32]) -> bool {
    quantile(frames, 0.9) < 2.0 * quantile(frames, 0.1).max(1e-9)
}

/// Whisper mode: boost quiet speech so its peak hits `target_peak` without clipping.
///
/// Gain is capped at +30 dB. Clips without speech dynamics (stationary noise) and digital
/// silence are never boosted, so an empty room stays below the [`is_silent`] gate. Clips
/// louder than the target are scaled down.
pub fn normalize(clip: &mut AudioClip, target_peak: f32) {
    let target = target_peak.clamp(0.0, 1.0);
    let peak = clip.samples.iter().fold(0f32, |m, s| m.max(s.abs()));
    if peak < 1e-6 {
        return;
    }
    let mut gain = (target / peak).min(MAX_GAIN);
    if gain > 1.0 && is_stationary(&frame_rms(clip)) {
        gain = 1.0;
    }
    if (gain - 1.0).abs() < 1e-6 {
        return;
    }
    for s in &mut clip.samples {
        *s = (*s * gain).clamp(-1.0, 1.0);
    }
}

/// Trim leading/trailing silence, keeping a 200 ms pad on both sides.
///
/// A frame is speech when its RMS clears -50 dBFS and the noise floor (10th percentile frame)
/// by 8 dB; the floor margin is relaxed for clips that are speech all the way through.
/// Returns an empty clip when nothing clears the threshold.
pub fn trim_silence(clip: &AudioClip) -> AudioClip {
    let frames = frame_rms(clip);
    let loudest = frames.iter().copied().fold(0f32, f32::max);
    let floor = quantile(&frames, 0.1);
    let thr = SPEECH_MIN_RMS.max((floor * 2.5).min(loudest * 0.1));
    let active = |r: &&f32| **r >= thr;
    let (Some(first), Some(last)) = (
        frames.iter().position(|r| active(&r)),
        frames.iter().rposition(|r| active(&r)),
    ) else {
        return AudioClip {
            samples: Vec::new(),
            sample_rate: clip.sample_rate,
        };
    };
    let fl = frame_len(clip.sample_rate);
    let pad = (clip.sample_rate as u64 * TRIM_PAD_MS as u64 / 1000) as usize;
    let start = (first * fl).saturating_sub(pad);
    let end = ((last + 1) * fl + pad).min(clip.samples.len());
    AudioClip {
        samples: clip.samples[start..end].to_vec(),
        sample_rate: clip.sample_rate,
    }
}

/// True when there is no speech worth transcribing (prevents Whisper hallucinations on silence).
///
/// Silent means: no samples, the loudest 10% of frames stay under -45 dBFS, or the clip is
/// stationary (no speech dynamics) and under -35 dBFS.
pub fn is_silent(clip: &AudioClip) -> bool {
    let frames = frame_rms(clip);
    if frames.is_empty() {
        return true;
    }
    let loud = quantile(&frames, 0.9);
    loud < SILENT_RMS || (loud < STATIONARY_NOISE_RMS && is_stationary(&frames))
}

/// 16-bit PCM mono WAV bytes (for cloud STT and optional audio retention).
pub fn encode_wav(clip: &AudioClip) -> Vec<u8> {
    let data_len = (clip.samples.len() * 2) as u32;
    let rate = clip.sample_rate;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVE");
    b.extend_from_slice(b"fmt ");
    b.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes()); // byte rate
    b.extend_from_slice(&2u16.to_le_bytes()); // block align
    b.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in &clip.samples {
        let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        b.extend_from_slice(&v.to_le_bytes());
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn sine(freq: f32, amp: f32, rate: u32, ms: u32) -> AudioClip {
        let n = rate as usize * ms as usize / 1000;
        AudioClip {
            samples: (0..n)
                .map(|i| (i as f32 * freq * TAU / rate as f32).sin() * amp)
                .collect(),
            sample_rate: rate,
        }
    }

    /// Deterministic white noise with the given RMS (xorshift, uniform → rms = amp/sqrt(3)).
    fn noise(rms_target: f32, rate: u32, ms: u32) -> AudioClip {
        let n = rate as usize * ms as usize / 1000;
        let mut x: u32 = 0x1234_5678;
        let amp = rms_target * 3f32.sqrt();
        AudioClip {
            samples: (0..n)
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    (x as f32 / u32::MAX as f32 * 2.0 - 1.0) * amp
                })
                .collect(),
            sample_rate: rate,
        }
    }

    fn db(x: f32) -> f32 {
        10f32.powf(x / 20.0)
    }

    /// Speech-like: 200 ms tone bursts (syllables) separated by 150 ms pauses, over a faint floor.
    fn quiet_speech(peak: f32) -> AudioClip {
        let mut clip = noise(db(-70.0), 16000, 2000);
        for (i, s) in clip.samples.iter_mut().enumerate() {
            let t = i % 5600;
            if (1600..4800).contains(&t) {
                *s += (i as f32 * 180.0 * TAU / 16000.0).sin() * peak;
            }
        }
        clip
    }

    /// Amplitude of `freq` in `x` (single-bin DFT).
    fn tone_amp(x: &[f32], freq: f32, rate: u32) -> f32 {
        let (mut re, mut im) = (0f64, 0f64);
        for (i, s) in x.iter().enumerate() {
            let a = i as f64 * freq as f64 * std::f64::consts::TAU / rate as f64;
            re += *s as f64 * a.cos();
            im += *s as f64 * a.sin();
        }
        (2.0 * (re * re + im * im).sqrt() / x.len() as f64) as f32
    }

    fn peak(c: &AudioClip) -> f32 {
        c.samples.iter().fold(0f32, |m, s| m.max(s.abs()))
    }

    #[test]
    fn downmix_averages_channels() {
        assert_eq!(
            downmix(&[1.0, 0.0, 0.5, 0.5, -1.0, 1.0], 2),
            [0.5, 0.5, 0.0]
        );
        assert_eq!(downmix(&[0.25, 0.5, 0.75], 3), [0.5]);
        assert_eq!(downmix(&[0.1, 0.2], 1), [0.1, 0.2]);
        assert_eq!(downmix(&[0.1, 0.2], 0), [0.1, 0.2]);
        // Trailing partial frame dropped.
        assert_eq!(downmix(&[1.0, 1.0, 1.0], 2), [1.0]);
    }

    #[test]
    fn resample_noop_at_16k() {
        let c = sine(440.0, 0.5, 16000, 100);
        assert_eq!(resample_to_16k(&c), c);
        let empty = AudioClip {
            samples: vec![],
            sample_rate: 48000,
        };
        assert!(resample_to_16k(&empty).samples.is_empty());
    }

    #[test]
    fn resample_keeps_speech_band_tones() {
        for rate in [48000, 44100, 22050, 8000] {
            let c = sine(1000.0, 0.5, rate, 1000);
            let r = resample_to_16k(&c);
            assert_eq!(r.sample_rate, 16000);
            assert!(
                (r.samples.len() as i64 - 16000).abs() <= 1,
                "{rate}: {}",
                r.samples.len()
            );
            // Skip filter edges.
            let mid = &r.samples[800..15200];
            let a = tone_amp(mid, 1000.0, 16000);
            assert!((a - 0.5).abs() < 0.01, "{rate}: amp {a}");
        }
    }

    #[test]
    fn resample_rejects_content_above_8k() {
        for rate in [48000, 44100] {
            // 10 kHz would alias to 6 kHz with naive decimation.
            let r = resample_to_16k(&sine(10_000.0, 0.5, rate, 1000));
            let mid = &r.samples[800..15200];
            assert!(rms(mid) < 0.005, "{rate}: rms {}", rms(mid));
        }
    }

    #[test]
    fn resample_is_fast() {
        let c = noise(0.1, 48000, 30_000);
        let t = std::time::Instant::now();
        let r = resample_to_16k(&c);
        assert_eq!(r.samples.len(), 480_000);
        // Generous bound for unoptimized debug builds on slow CI runners.
        assert!(t.elapsed().as_secs_f32() < 5.0, "{:?}", t.elapsed());
    }

    #[test]
    fn level_is_db_scaled() {
        assert_eq!(level(&[]), 0.0);
        assert_eq!(level(&[0.0; 100]), 0.0);
        assert!((level(&[1.0; 100]) - 1.0).abs() < 1e-4);
        // -30 dBFS RMS sits halfway.
        assert!((level(&[db(-30.0); 100]) - 0.5).abs() < 1e-3);
        assert!(level(&[db(-70.0); 100]) == 0.0);
        let quiet = level(&sine(200.0, 0.01, 16000, 50).samples);
        let loud = level(&sine(200.0, 0.5, 16000, 50).samples);
        assert!(quiet > 0.1 && loud > quiet && loud <= 1.0);
    }

    #[test]
    fn normalize_boosts_quiet_speech_to_target() {
        let mut c = quiet_speech(0.05);
        normalize(&mut c, 0.9);
        assert!((peak(&c) - 0.9).abs() < 0.01, "{}", peak(&c));
    }

    #[test]
    fn normalize_caps_gain_at_30db() {
        let mut c = quiet_speech(0.001);
        let before = peak(&c);
        normalize(&mut c, 0.9);
        let gain = peak(&c) / before;
        assert!((gain - MAX_GAIN).abs() < 0.1, "{gain}");
    }

    #[test]
    fn normalize_never_clips_and_scales_down_loud_audio() {
        let mut c = sine(300.0, 1.0, 16000, 200);
        normalize(&mut c, 0.9);
        assert!((peak(&c) - 0.9).abs() < 1e-4);
        assert!(c.samples.iter().all(|s| s.abs() <= 1.0));
    }

    #[test]
    fn normalize_leaves_silence_and_noise_alone() {
        let mut s = AudioClip {
            samples: vec![0.0; 1600],
            sample_rate: 16000,
        };
        normalize(&mut s, 0.9);
        assert!(s.samples.iter().all(|x| *x == 0.0));

        let mut n = noise(db(-55.0), 16000, 1000);
        let before = n.clone();
        normalize(&mut n, 0.9);
        assert_eq!(n, before);
    }

    #[test]
    fn trim_keeps_speech_with_pad() {
        // 1 s silence, 500 ms tone, 1 s silence.
        let mut samples = vec![0.0; 16000];
        samples.extend(sine(300.0, 0.3, 16000, 500).samples);
        samples.extend(vec![0.0; 16000]);
        let t = trim_silence(&AudioClip {
            samples,
            sample_rate: 16000,
        });
        assert_eq!(t.sample_rate, 16000);
        let ms = t.duration_ms();
        assert!((880..=940).contains(&ms), "{ms}");
        // Pad is (close to) 200 ms of silence before the tone.
        let lead = t.samples.iter().position(|s| s.abs() > 1e-3).unwrap();
        assert!((3000..=3400).contains(&lead), "{lead}");
    }

    #[test]
    fn trim_with_background_noise() {
        let mut c = noise(db(-55.0), 16000, 3000);
        for (i, s) in c.samples[16000..24000].iter_mut().enumerate() {
            *s += (i as f32 * 250.0 * TAU / 16000.0).sin() * 0.2;
        }
        let ms = trim_silence(&c).duration_ms();
        assert!((880..=940).contains(&ms), "{ms}");
    }

    #[test]
    fn trim_keeps_continuous_signal_and_empties_silence() {
        let tone = sine(220.0, 0.5, 16000, 1000);
        assert_eq!(trim_silence(&tone), tone);
        let s = AudioClip {
            samples: vec![0.0; 16000],
            sample_rate: 16000,
        };
        assert!(trim_silence(&s).samples.is_empty());
        assert!(trim_silence(&noise(db(-55.0), 16000, 1000))
            .samples
            .is_empty());
    }

    #[test]
    fn silence_detection() {
        let digital = AudioClip {
            samples: vec![0.0; 16000],
            sample_rate: 16000,
        };
        assert!(is_silent(&digital));
        assert!(is_silent(&AudioClip::default()));
        assert!(is_silent(&noise(db(-55.0), 16000, 1000)));
        assert!(is_silent(&noise(db(-40.0), 16000, 1000)), "steady hiss");

        // The pipeline test's "speech": 220 Hz at 0.5.
        assert!(!is_silent(&sine(220.0, 0.5, 16000, 1000)));
        assert!(!is_silent(&quiet_speech(db(-30.0))), "quiet speech, raw");
        // A lone click does not make a clip speech.
        let mut click = digital.clone();
        click.samples[8000] = 0.9;
        assert!(is_silent(&click));
    }

    #[test]
    fn whisper_mode_chain() {
        // Very quiet speech becomes transcribable; an empty room stays silent.
        let mut speech = quiet_speech(db(-45.0));
        normalize(&mut speech, 0.9);
        assert!(!is_silent(&trim_silence(&speech)));

        let mut room = noise(db(-55.0), 16000, 1500);
        normalize(&mut room, 0.9);
        assert!(is_silent(&room));
        assert!(trim_silence(&room).samples.is_empty());
    }

    #[test]
    fn wav_header_and_samples() {
        let c = AudioClip {
            samples: vec![0.0, 1.0, -1.0, 0.5, 2.0],
            sample_rate: 16000,
        };
        let w = encode_wav(&c);
        let u32_at = |i: usize| u32::from_le_bytes(w[i..i + 4].try_into().unwrap());
        let u16_at = |i: usize| u16::from_le_bytes(w[i..i + 2].try_into().unwrap());
        let i16_at = |i: usize| i16::from_le_bytes(w[i..i + 2].try_into().unwrap());
        assert_eq!(w.len(), 44 + 10);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(u32_at(4), 36 + 10);
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(u32_at(16), 16);
        assert_eq!(u16_at(20), 1, "PCM");
        assert_eq!(u16_at(22), 1, "mono");
        assert_eq!(u32_at(24), 16000);
        assert_eq!(u32_at(28), 32000);
        assert_eq!(u16_at(32), 2);
        assert_eq!(u16_at(34), 16);
        assert_eq!(&w[36..40], b"data");
        assert_eq!(u32_at(40), 10);
        assert_eq!(
            [i16_at(44), i16_at(46), i16_at(48), i16_at(50), i16_at(52)],
            [0, 32767, -32767, 16384, 32767]
        );
    }
}
