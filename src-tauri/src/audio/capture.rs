//! Microphone capture.
//!
//! The CPAL callback only downmixes into a pre-allocated lock-free ring
//! buffer; it never allocates, locks, logs or does I/O. A pump thread drains
//! the ring every 10 ms, resamples to 16 kHz mono for the recogniser and
//! computes the level envelope for the waveform (30 Hz). Overflows and device
//! loss are reported, never swallowed.

use super::levels::{rms, Envelope};
use super::resample::Resampler;
use crate::core::session::ErrorKind;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const TARGET_RATE: u32 = 16_000;
const LEVEL_HZ: f32 = 30.0;

/// Receives everything produced by a capture. Called from the pump thread.
pub trait AudioSink: Send + 'static {
    /// First real samples arrived: capture is live.
    fn ready(&self);
    /// 16 kHz mono samples, in order.
    fn samples(&self, samples: Vec<f32>);
    fn level(&self, level: f32);
    fn error(&self, kind: ErrorKind);
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

pub fn list_inputs() -> Vec<InputDevice> {
    let host = cpal::default_host();
    let default_id = host.default_input_device().and_then(|d| d.id().ok()).map(|i| i.to_string());
    let Ok(devices) = host.input_devices() else {
        return Vec::new();
    };
    devices
        .filter_map(|d| {
            let id = d.id().ok()?.to_string();
            let name = d.description().map(|x| x.name().to_string()).unwrap_or_else(|_| d.to_string());
            Some(InputDevice { is_default: Some(&id) == default_id.as_ref(), id, name })
        })
        .collect()
}

fn pick_device(id: Option<&str>) -> Result<cpal::Device, ErrorKind> {
    let host = cpal::default_host();
    if let Some(id) = id {
        if let Ok(devs) = host.input_devices() {
            for d in devs {
                if d.id().map(|i| i.to_string()).ok().as_deref() == Some(id) {
                    return Ok(d);
                }
            }
        }
        log::warn!("selected input device not found, using default");
    }
    host.default_input_device().ok_or(ErrorKind::MicUnavailable)
}

struct Shared {
    stop: AtomicBool,
    overflowed: AtomicU64,
    failed: AtomicBool,
    lost: AtomicBool,
}

pub struct Capture {
    // Field order matters: the stream must stop before the pump is joined.
    stream: Option<cpal::Stream>,
    shared: Arc<Shared>,
    pump: Option<JoinHandle<()>>,
}

impl Capture {
    pub fn start(device_id: Option<&str>, sink: impl AudioSink) -> Result<Capture, ErrorKind> {
        let device = pick_device(device_id)?;
        let config = device.default_input_config().map_err(|e| {
            log::warn!("input config: {e}");
            ErrorKind::MicUnavailable
        })?;
        let channels = config.channels() as usize;
        let in_rate = config.sample_rate();
        let format = config.sample_format();
        let stream_config: cpal::StreamConfig = config.into();

        // Two seconds of headroom: the pump drains every 10 ms.
        let (mut producer, mut consumer) = rtrb::RingBuffer::<f32>::new(in_rate as usize * 2);
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            overflowed: AtomicU64::new(0),
            failed: AtomicBool::new(false),
            lost: AtomicBool::new(false),
        });

        let cb_shared = shared.clone();
        let mut push = move |mono: f32| {
            if producer.push(mono).is_err() {
                cb_shared.overflowed.fetch_add(1, Ordering::Relaxed);
            }
        };
        let err_shared = shared.clone();
        let on_error = move |err: cpal::Error| match err.kind() {
            cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::Xrun => {}
            cpal::ErrorKind::DeviceNotAvailable => err_shared.lost.store(true, Ordering::Release),
            _ => err_shared.failed.store(true, Ordering::Release),
        };

        macro_rules! build {
            ($t:ty) => {
                device.build_input_stream::<$t, _, _>(
                    stream_config.clone(),
                    move |data: &[$t], _| {
                        let inv = 1.0 / channels as f32;
                        for frame in data.chunks_exact(channels) {
                            let mut acc = 0f32;
                            for s in frame {
                                acc += <f32 as cpal::FromSample<$t>>::from_sample_(*s);
                            }
                            push(acc * inv);
                        }
                    },
                    on_error,
                    None,
                )
            };
        }
        let stream = match format {
            cpal::SampleFormat::F32 => build!(f32),
            cpal::SampleFormat::I16 => build!(i16),
            cpal::SampleFormat::I32 => build!(i32),
            cpal::SampleFormat::U16 => build!(u16),
            cpal::SampleFormat::I8 => build!(i8),
            cpal::SampleFormat::U8 => build!(u8),
            cpal::SampleFormat::F64 => build!(f64),
            other => {
                log::warn!("unsupported sample format {other:?}");
                return Err(ErrorKind::MicUnavailable);
            }
        }
        .map_err(|e| {
            log::warn!("build input stream: {e}");
            if e.kind() == cpal::ErrorKind::PermissionDenied {
                ErrorKind::MicPermission
            } else {
                ErrorKind::MicUnavailable
            }
        })?;
        stream.play().map_err(|e| {
            log::warn!("start input stream: {e}");
            ErrorKind::MicUnavailable
        })?;

        let pump_shared = shared.clone();
        let pump = std::thread::Builder::new()
            .name("hush-audio-pump".into())
            .spawn(move || {
                let mut resampler = Resampler::new(in_rate, TARGET_RATE);
                let mut envelope = Envelope::new(0.035, 0.160);
                let level_period = Duration::from_secs_f32(1.0 / LEVEL_HZ);
                let mut last_level = Instant::now();
                let mut level_block: Vec<f32> = Vec::with_capacity(in_rate as usize / 10);
                let mut out: Vec<f32> = Vec::with_capacity(TARGET_RATE as usize / 5);
                let mut raw: Vec<f32> = Vec::with_capacity(in_rate as usize / 10);
                let mut announced = false;
                let mut reported_overflow = 0u64;
                let mut reported_error = false;
                loop {
                    let stopping = pump_shared.stop.load(Ordering::Acquire);
                    raw.clear();
                    let n = consumer.slots();
                    if n > 0 {
                        if let Ok(chunk) = consumer.read_chunk(n) {
                            let (a, b) = chunk.as_slices();
                            raw.extend_from_slice(a);
                            raw.extend_from_slice(b);
                            chunk.commit_all();
                        }
                    }
                    if !raw.is_empty() {
                        if !announced {
                            announced = true;
                            sink.ready();
                        }
                        level_block.extend_from_slice(&raw);
                        resampler.process(&raw, &mut out);
                    }
                    if stopping {
                        resampler.flush(&mut out);
                    }
                    if out.len() >= TARGET_RATE as usize / 10 || (stopping && !out.is_empty()) {
                        sink.samples(std::mem::take(&mut out));
                        out.reserve(TARGET_RATE as usize / 5);
                    }
                    if last_level.elapsed() >= level_period && !stopping {
                        let dt = last_level.elapsed().as_secs_f32();
                        last_level = Instant::now();
                        let v = envelope.update(rms(&level_block), dt);
                        level_block.clear();
                        sink.level(v);
                    }
                    let overflow = pump_shared.overflowed.load(Ordering::Relaxed);
                    if overflow > reported_overflow {
                        reported_overflow = overflow;
                        log::warn!("audio ring overflow ({overflow} samples dropped)");
                        sink.error(ErrorKind::Overflow);
                    }
                    if !reported_error {
                        if pump_shared.lost.load(Ordering::Acquire) {
                            reported_error = true;
                            sink.error(ErrorKind::MicLost);
                        } else if pump_shared.failed.load(Ordering::Acquire) {
                            reported_error = true;
                            sink.error(ErrorKind::MicLost);
                        }
                    }
                    if stopping {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            })
            .map_err(|_| ErrorKind::MicUnavailable)?;

        Ok(Capture { stream: Some(stream), shared, pump: Some(pump) })
    }

    /// Stop the device, then drain and flush everything already captured.
    /// When this returns, every sample has been handed to the sink.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if let Some(stream) = self.stream.take() {
            let _ = stream.pause();
            drop(stream);
        }
        self.shared.stop.store(true, Ordering::Release);
        if let Some(p) = self.pump.take() {
            let _ = p.join();
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.shutdown();
    }
}
