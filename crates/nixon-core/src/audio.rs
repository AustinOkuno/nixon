//! Pure audio helpers (no device access): format conversion, levels for the pill
//! waveform, whisper-mode gain, silence trimming and WAV encoding.
//! OWNER: audio agent. Contract fixed; implementation TODO.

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

/// Average interleaved channels to mono.
pub fn downmix(interleaved: &[f32], channels: u16) -> Vec<f32> {
    let _ = channels;
    interleaved.to_vec()
}

/// Resample to 16 kHz for Whisper.
pub fn resample_to_16k(clip: &AudioClip) -> AudioClip {
    clip.clone()
}

/// RMS level 0..1 of a chunk, for the live waveform.
pub fn level(chunk: &[f32]) -> f32 {
    let _ = chunk;
    0.0
}

/// Whisper mode: boost quiet speech to a target peak without clipping.
pub fn normalize(clip: &mut AudioClip, target_peak: f32) {
    let _ = (clip, target_peak);
}

/// Trim leading/trailing silence (keeps a short pad).
pub fn trim_silence(clip: &AudioClip) -> AudioClip {
    clip.clone()
}

/// True when there is no speech worth transcribing (prevents Whisper hallucinations on silence).
pub fn is_silent(clip: &AudioClip) -> bool {
    clip.samples.is_empty()
}

/// 16-bit PCM WAV bytes (for cloud STT and optional audio retention).
pub fn encode_wav(clip: &AudioClip) -> Vec<u8> {
    let _ = clip;
    Vec::new()
}
