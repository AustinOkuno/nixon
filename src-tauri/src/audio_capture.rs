//! Microphone capture with cpal.
//!
//! Privacy choice: the input stream is opened at hotkey-down and closed at stop/cancel, so
//! the mic (and the OS "mic in use" indicator) is never live while Nixon is idle. Opening a
//! stream costs tens of milliseconds on WASAPI/ALSA, which is acceptable because capture
//! starts right after the hotkey is pressed and the first syllable rarely comes sooner;
//! everything else at start (device lookup, config) is kept minimal.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use nixon_core::audio::{self, AudioClip};

/// Called ~30 times a second with the current level (0..1) while recording.
pub type LevelSink = Arc<dyn Fn(f32) + Send + Sync>;

const LEVEL_INTERVAL: Duration = Duration::from_millis(33);

struct Active {
    stream: cpal::Stream,
    buf: Arc<Mutex<Vec<f32>>>,
    sample_rate: u32,
    running: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Recorder {
    active: Mutex<Option<Active>>,
}

impl Recorder {
    /// Open the mic (preferred device by name, else the default) and start buffering.
    pub fn start(&self, device_name: Option<&str>, on_level: LevelSink) -> Result<(), String> {
        self.cancel();
        let host = cpal::default_host();
        let device = device_name
            .and_then(|name| host.input_devices().ok()?.find(|d| d.to_string() == name))
            .or_else(|| host.default_input_device())
            .ok_or("No microphone found")?;
        let supported = device
            .default_input_config()
            .map_err(|e| format!("Microphone config: {e}"))?;
        let config = supported.config();
        let channels = config.channels;
        let buf = Arc::new(Mutex::new(Vec::with_capacity(
            config.sample_rate as usize * 30,
        )));
        let level_bits = Arc::new(AtomicU32::new(0));
        let sink = Sink {
            buf: buf.clone(),
            level: level_bits.clone(),
            channels,
        };
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, sink),
            SampleFormat::I16 => build::<i16>(&device, config, sink),
            SampleFormat::U16 => build::<u16>(&device, config, sink),
            SampleFormat::I32 => build::<i32>(&device, config, sink),
            SampleFormat::U32 => build::<u32>(&device, config, sink),
            SampleFormat::I8 => build::<i8>(&device, config, sink),
            SampleFormat::U8 => build::<u8>(&device, config, sink),
            SampleFormat::F64 => build::<f64>(&device, config, sink),
            SampleFormat::I24 => build::<cpal::I24>(&device, config, sink),
            other => Err(format!("Unsupported microphone sample format {other:?}")),
        }?;
        stream
            .play()
            .map_err(|e| format!("Could not start the microphone: {e}"))?;

        let running = Arc::new(AtomicBool::new(true));
        let r = running.clone();
        std::thread::Builder::new()
            .name("nixon-level".into())
            .spawn(move || {
                while r.load(Ordering::Relaxed) {
                    on_level(f32::from_bits(level_bits.load(Ordering::Relaxed)));
                    std::thread::sleep(LEVEL_INTERVAL);
                }
            })
            .map_err(|e| e.to_string())?;

        *self.active.lock().unwrap() = Some(Active {
            stream,
            buf,
            sample_rate: config.sample_rate,
            running,
        });
        Ok(())
    }

    /// Close the mic and return what was recorded (mono, device rate).
    pub fn stop(&self) -> Option<AudioClip> {
        let a = self.active.lock().unwrap().take()?;
        a.running.store(false, Ordering::Relaxed);
        drop(a.stream);
        let samples = std::mem::take(&mut *a.buf.lock().unwrap());
        Some(AudioClip {
            samples,
            sample_rate: a.sample_rate,
        })
    }

    /// Close the mic and drop the recording.
    pub fn cancel(&self) {
        let _ = self.stop();
    }
}

struct Sink {
    buf: Arc<Mutex<Vec<f32>>>,
    level: Arc<AtomicU32>,
    channels: u16,
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    sink: Sink,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _| {
                let mono = to_mono_f32(data, sink.channels);
                sink.level
                    .store(audio::level(&mono).to_bits(), Ordering::Relaxed);
                if let Ok(mut b) = sink.buf.lock() {
                    b.extend_from_slice(&mono);
                }
            },
            |e| log::error!("microphone stream error: {e}"),
            None,
        )
        .map_err(|e| format!("Could not open the microphone: {e}"))
}

/// Any sample type, interleaved → f32 mono.
pub fn to_mono_f32<T>(data: &[T], channels: u16) -> Vec<f32>
where
    T: Sample,
    f32: FromSample<T>,
{
    let f: Vec<f32> = data.iter().map(|s| f32::from_sample(*s)).collect();
    if channels <= 1 {
        f
    } else {
        audio::downmix(&f, channels)
    }
}

/// Input device names for the settings dropdown.
pub fn list_microphones() -> Vec<String> {
    cpal::default_host()
        .input_devices()
        .map(|it| it.map(|d| d.to_string()).collect())
        .unwrap_or_default()
}

pub fn has_microphone() -> bool {
    cpal::default_host().default_input_device().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_integer_formats_to_f32() {
        let m = to_mono_f32(&[i16::MAX, 0, i16::MIN], 1);
        assert!((m[0] - 1.0).abs() < 1e-3);
        assert_eq!(m[1], 0.0);
        assert!((m[2] + 1.0).abs() < 1e-3);
        let u = to_mono_f32(&[u16::MAX / 2 + 1], 1);
        assert!(u[0].abs() < 1e-3, "u16 midpoint is silence");
    }

    #[test]
    fn recorder_stop_without_start_is_none() {
        let r = Recorder::default();
        assert!(r.stop().is_none());
        r.cancel();
    }
}
