//! Microphone capture, level metering, silence trimming, WAV encoding and UI sounds.

use std::{
    io::Cursor,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{anyhow, Context, Result};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    SampleFormat, SizedSample,
};
use parking_lot::Mutex;

use crate::ear::{Ear, Hearing};

pub const TARGET_RATE: u32 = 16_000;

/// Raw mono audio as captured from the device.
pub struct Captured {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    /// When the first of the samples was heard. Nobody knows that of a file.
    pub began: Option<Instant>,
}

impl Captured {
    pub fn duration_secs(&self) -> f32 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.samples.len() as f32 / self.sample_rate as f32
        }
    }
}

struct Active {
    stop_tx: mpsc::Sender<()>,
    thread: thread::JoinHandle<Result<Captured>>,
}

/// Records from an input device on a dedicated thread (cpal streams are not `Send`).
pub struct Recorder {
    active: Mutex<Option<Active>>,
    /// Latest RMS level (f32 bits), polled by the UI.
    pub level: Arc<AtomicU32>,
    /// The same in more detail, for the strip.
    pub ear: Arc<Ear>,
    /// What has been recorded so far, for whoever wants to read along.
    so_far: Arc<Mutex<Option<SoFar>>>,
}

/// A recording that goes on.
#[derive(Clone)]
struct SoFar {
    samples: Arc<Mutex<Vec<f32>>>,
    rate: u32,
    clock: Arc<Clock>,
}

/// Tells when a recording began, by when its sound arrives. That may be late, but never early: the
/// earliest it can have begun is right.
#[derive(Default)]
pub struct Clock(Mutex<Option<(Instant, usize)>>);

impl Clock {
    /// So many more samples have just arrived.
    pub fn tick(&self, samples: usize, rate: u32) {
        let now = Instant::now();
        let mut known = self.0.lock();
        let all = known.map_or(0, |(_, n)| n) + samples;
        let begins = now.checked_sub(Duration::from_secs_f64(all as f64 / f64::from(rate.max(1)))).unwrap_or(now);
        *known = Some((known.map_or(begins, |(b, _)| b.min(begins)), all));
    }

    pub fn began(&self) -> Option<Instant> {
        self.0.lock().map(|(began, _)| began)
    }
}

/// Where a recording tells how loud it is.
#[derive(Clone)]
struct Meter {
    level: Arc<AtomicU32>,
    ear: Arc<Ear>,
}

impl Meter {
    fn rest(&self) {
        self.level.store(0f32.to_bits(), Ordering::Relaxed);
        self.ear.rest();
    }
}

impl Recorder {
    pub fn new() -> Self {
        Self { active: Mutex::new(None), level: Arc::default(), ear: Arc::default(), so_far: Arc::default() }
    }

    fn meter(&self) -> Meter {
        Meter { level: self.level.clone(), ear: self.ear.clone() }
    }

    /// What was recorded from that sample on.
    pub fn since(&self, from: usize) -> Option<Captured> {
        let SoFar { samples, rate, clock } = self.so_far.lock().clone()?;
        let samples = samples.lock();
        let began = clock.began().map(|b| b + Duration::from_secs_f64(from as f64 / f64::from(rate.max(1))));
        Some(Captured { samples: samples.get(from..).unwrap_or_default().to_vec(), sample_rate: rate, began })
    }

    pub fn is_recording(&self) -> bool {
        self.active.lock().is_some()
    }

    pub fn current_level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    /// Opens the device and starts capturing. Returns once the stream is running.
    pub fn start(&self, device_name: &str) -> Result<()> {
        let mut guard = self.active.lock();
        if guard.is_some() {
            return Ok(());
        }
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<()>>();
        let meter = self.meter();
        meter.rest();
        let device_name = device_name.to_string();
        let so_far = self.so_far.clone();

        // Testing aid: replay a WAV file instead of opening the microphone at all.
        if let Some(path) = test_audio() {
            let thread = thread::Builder::new()
                .name("od-capture".into())
                .spawn(move || replay_thread(&path, meter, &so_far, stop_rx, ready_tx))
                .context("could not spawn the capture thread")?;
            let _ = ready_rx.recv();
            *guard = Some(Active { stop_tx, thread });
            return Ok(());
        }

        let thread = thread::Builder::new()
            .name("od-capture".into())
            .spawn(move || capture_thread(&device_name, meter, &so_far, stop_rx, ready_tx))
            .context("could not spawn the capture thread")?;

        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => {
                *guard = Some(Active { stop_tx, thread });
                Ok(())
            }
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = stop_tx.send(());
                Err(anyhow!("the microphone did not start in time"))
            }
        }
    }

    /// Stops capturing and returns the audio.
    pub fn stop(&self) -> Result<Captured> {
        let active = self.active.lock().take().ok_or_else(|| anyhow!("not recording"))?;
        let _ = active.stop_tx.send(());
        let captured = active.thread.join().map_err(|_| anyhow!("capture thread panicked"))??;
        self.meter().rest();
        Ok(captured)
    }

    /// Stops capturing and throws the audio away.
    pub fn cancel(&self) {
        if let Some(active) = self.active.lock().take() {
            let _ = active.stop_tx.send(());
            let _ = active.thread.join();
        }
        self.meter().rest();
    }
}

/// `OPENDICTATE_TEST_AUDIO`: a WAV file used instead of the microphone (for testing the pipeline).
pub fn test_audio() -> Option<String> {
    std::env::var("OPENDICTATE_TEST_AUDIO").ok().filter(|p| !p.is_empty())
}

/// Plays back a WAV file's levels in real time, as if it were being recorded.
fn replay_thread(path: &str, meter: Meter, so_far: &Mutex<Option<SoFar>>, stop_rx: mpsc::Receiver<()>, ready_tx: mpsc::Sender<Result<()>>) -> Result<Captured> {
    let captured = std::fs::read(path).map_err(anyhow::Error::from).and_then(|b| decode_wav(&b));
    let _ = ready_tx.send(Ok(()));
    let captured = captured?;
    let (all, rate) = (&captured.samples, captured.sample_rate);
    let mut hearing = Hearing::new(meter.ear.clone(), rate);
    let heard = Arc::new(Mutex::new(Vec::new()));
    let clock = Arc::new(Clock::default());
    clock.tick(0, rate);
    *so_far.lock() = Some(SoFar { samples: heard.clone(), rate, clock: clock.clone() });
    let began = Instant::now();
    let mut done = 0;
    while let Err(mpsc::RecvTimeoutError::Timeout) = stop_rx.recv_timeout(Duration::from_millis(10)) {
        let due = (began.elapsed().as_secs_f64() * f64::from(rate)) as usize;
        // After the end there is nothing but silence.
        let mut part = all[done.min(all.len())..due.min(all.len())].to_vec();
        part.resize(due - done, 0.0);
        done = due;
        hearing.push(&part);
        heard.lock().extend_from_slice(&part);
        let rms = (part.iter().map(|v| v * v).sum::<f32>() / part.len().max(1) as f32).sqrt();
        meter.level.store(rms.to_bits(), Ordering::Relaxed);
    }
    *so_far.lock() = None;
    Ok(Captured { began: clock.began(), ..captured })
}

/// Prefix for PipeWire/PulseAudio sources, recorded through the `pulse` ALSA device.
#[cfg(target_os = "linux")]
const PULSE_PREFIX: &str = "pulse:";

pub fn find_input_device(name: &str) -> Result<cpal::Device> {
    let host = cpal::default_host();
    #[cfg(target_os = "linux")]
    let wanted = if let Some(source) = name.strip_prefix(PULSE_PREFIX) {
        // libpulse picks the source from PULSE_SOURCE when the ALSA `pulse` device opens.
        std::env::set_var("PULSE_SOURCE", source);
        "pulse".to_string()
    } else {
        std::env::remove_var("PULSE_SOURCE");
        name.to_string()
    };
    #[cfg(not(target_os = "linux"))]
    let wanted = name.to_string();
    if !wanted.is_empty() {
        if let Ok(devices) = host.input_devices() {
            for d in devices {
                if d.name().map(|n| n == wanted).unwrap_or(false) {
                    return Ok(d);
                }
            }
        }
        log::warn!("input device '{name}' not found, falling back to the default device");
    }
    host.default_input_device().ok_or_else(|| anyhow!("no microphone found"))
}

/// A microphone, or something else that is being recorded. Dropping it ends that.
pub struct Listening(cpal::Stream);

impl Drop for Listening {
    fn drop(&mut self) {
        // On a Mac, cpal never lets go of a device that was chosen by its name: it would stay on.
        if cfg!(target_os = "macos") {
            let _ = self.0.pause();
        }
    }
}

/// Opens `device` for recording. `deliver` gets every buffer as mono samples; it runs on the audio
/// thread, so it must not take long. `failed` is called when the device stops working.
pub fn open_stream(
    device: &cpal::Device,
    config: cpal::SupportedStreamConfig,
    deliver: impl FnMut(&[f32]) + Send + 'static,
    failed: impl FnMut() + Send + 'static,
) -> Result<Listening> {
    let format = config.sample_format();
    let config: cpal::StreamConfig = config.into();
    log::info!("recording from '{}' ({} Hz, {} ch, {format:?})", device.name().unwrap_or_default(), config.sample_rate.0, config.channels);
    let stream = match format {
        SampleFormat::F32 => build_stream::<f32>(device, &config, deliver, failed),
        SampleFormat::I16 => build_stream::<i16>(device, &config, deliver, failed),
        SampleFormat::U16 => build_stream::<u16>(device, &config, deliver, failed),
        SampleFormat::I32 => build_stream::<i32>(device, &config, deliver, failed),
        SampleFormat::I8 => build_stream::<i8>(device, &config, deliver, failed),
        SampleFormat::U8 => build_stream::<u8>(device, &config, deliver, failed),
        SampleFormat::F64 => build_stream::<f64>(device, &config, deliver, failed),
        other => Err(anyhow!("unsupported sample format {other:?}")),
    }?;
    stream.play().context("could not start the audio stream")?;
    Ok(Listening(stream))
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut deliver: impl FnMut(&[f32]) + Send + 'static,
    mut failed: impl FnMut() + Send + 'static,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: cpal::FromSample<T>,
{
    let channels = usize::from(config.channels.max(1));
    let mut mono: Vec<f32> = Vec::with_capacity(8192);
    Ok(device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            mono.clear();
            mono.extend(
                data.chunks(channels)
                    .map(|frame| frame.iter().map(|s| <f32 as cpal::FromSample<T>>::from_sample_(*s)).sum::<f32>() / frame.len() as f32),
            );
            deliver(&mono);
        },
        move |err| {
            log::error!("audio stream error: {err}");
            failed();
        },
        None,
    )?)
}

fn capture_thread(
    device_name: &str,
    meter: Meter,
    so_far: &Mutex<Option<SoFar>>,
    stop_rx: mpsc::Receiver<()>,
    ready_tx: mpsc::Sender<Result<()>>,
) -> Result<Captured> {
    let setup = || -> Result<(Listening, SoFar)> {
        let device = find_input_device(device_name)?;
        let config = device.default_input_config().context("the microphone has no usable configuration")?;
        let sample_rate = config.sample_rate().0;
        let buffer = Arc::new(Mutex::new(Vec::<f32>::with_capacity(sample_rate as usize * 30)));
        let window = (sample_rate / 30).max(1) as usize;
        let (mut sum, mut count) = (0f32, 0usize);
        let clock = Arc::new(Clock::default());
        let (into, ticks) = (buffer.clone(), clock.clone());
        let mut hearing = Hearing::new(meter.ear.clone(), sample_rate);
        let deliver = move |mono: &[f32]| {
            into.lock().extend_from_slice(mono);
            ticks.tick(mono.len(), sample_rate);
            hearing.push(mono);
            for v in mono {
                sum += v * v;
                count += 1;
                if count >= window {
                    meter.level.store((sum / count as f32).sqrt().to_bits(), Ordering::Relaxed);
                    (sum, count) = (0.0, 0);
                }
            }
        };
        let stream = open_stream(&device, config, deliver, || {})?;
        Ok((stream, SoFar { samples: buffer, rate: sample_rate, clock }))
    };

    let (stream, recording) = match setup() {
        Ok((stream, recording)) => {
            *so_far.lock() = Some(recording.clone());
            let _ = ready_tx.send(Ok(()));
            (stream, recording)
        }
        Err(e) => {
            let _ = ready_tx.send(Err(anyhow!("{e:#}")));
            return Err(e);
        }
    };

    // Block until asked to stop (or the engine goes away).
    let _ = stop_rx.recv();
    drop(stream);
    *so_far.lock() = None;
    let samples = std::mem::take(&mut *recording.samples.lock());
    Ok(Captured { samples, sample_rate: recording.rate, began: recording.clock.began() })
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct InputDevice {
    pub id: String,
    pub label: String,
}

/// Lists microphones. On Linux with PipeWire/PulseAudio these are the real sources (not ALSA
/// plugin names); elsewhere the audio host's input devices.
pub fn list_input_devices() -> Vec<InputDevice> {
    #[cfg(target_os = "linux")]
    {
        if let Some(sources) = pulse_sources() {
            if !sources.is_empty() {
                return sources;
            }
        }
    }
    let host = cpal::default_host();
    let mut out: Vec<InputDevice> = Vec::new();
    if let Ok(devices) = host.input_devices() {
        for d in devices {
            let Ok(n) = d.name() else { continue };
            #[cfg(target_os = "linux")]
            {
                // Hide ALSA plugin pseudo-devices nobody wants to pick.
                let useful = n == "pipewire" || n == "pulse" || ["sysdefault", "hw:", "plughw:", "front:"].iter().any(|p| n.starts_with(p));
                if !useful {
                    continue;
                }
            }
            if n != "default" && !out.iter().any(|x| x.id == n) {
                out.push(InputDevice { label: n.clone(), id: n });
            }
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn pulse_sources() -> Option<Vec<InputDevice>> {
    let output = crate::outside::command("pactl").args(["-f", "json", "list", "sources"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let list: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).ok()?;
    Some(
        list.iter()
            .filter(|s| {
                s.get("monitor_source").and_then(|m| m.as_str()).map(|m| m.is_empty()).unwrap_or(true)
                    && s.pointer("/properties/device.class").and_then(|c| c.as_str()) != Some("monitor")
            })
            .filter_map(|s| {
                let name = s.get("name")?.as_str()?;
                let label = s.get("description").and_then(|d| d.as_str()).unwrap_or(name);
                Some(InputDevice { id: format!("{PULSE_PREFIX}{name}"), label: label.to_string() })
            })
            .collect(),
    )
}

/// Converts a stream of audio to 16 kHz with a windowed-sinc low-pass, block by block.
pub struct Resampler {
    rate: u32,
    /// Input samples per output sample.
    step: f64,
    /// Filter values for [`PHASES`] positions between two input samples.
    table: Vec<f32>,
    half: usize,
    /// Input that is still needed, beginning at input position `base`.
    held: Vec<f32>,
    base: i64,
    produced: u64,
}

const PHASES: usize = 128;

impl Resampler {
    pub fn new(rate: u32) -> Self {
        let rate = rate.max(1);
        let step = f64::from(rate) / f64::from(TARGET_RATE);
        // Cut off just below the lower of the two Nyquist frequencies (in cycles per input sample).
        let cutoff = 0.5 / step.max(1.0) * 0.92;
        let half = (12.0 * step.max(1.0)).ceil() as usize;
        let taps = 2 * half;
        let mut table = vec![0f32; (PHASES + 1) * taps];
        for phase in 0..=PHASES {
            let row = &mut table[phase * taps..(phase + 1) * taps];
            for (i, tap) in row.iter_mut().enumerate() {
                let x = i as f64 - half as f64 + 1.0 - phase as f64 / PHASES as f64;
                let angle = std::f64::consts::TAU * cutoff * x;
                let sinc = if x.abs() < 1e-9 { 1.0 } else { angle.sin() / angle };
                let window = 0.5 + 0.5 * (std::f64::consts::PI * (x / half as f64).clamp(-1.0, 1.0)).cos();
                *tap = (sinc * window) as f32;
            }
            let sum: f32 = row.iter().sum();
            row.iter_mut().for_each(|t| *t /= sum);
        }
        Self { rate, step, table, half, held: vec![0.0; half], base: -(half as i64), produced: 0 }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Takes the next samples in and appends what can be computed so far to `out`.
    pub fn push(&mut self, samples: &[f32], out: &mut Vec<f32>) {
        if self.rate == TARGET_RATE {
            out.extend_from_slice(samples);
            return;
        }
        self.held.extend_from_slice(samples);
        let taps = 2 * self.half;
        loop {
            let position = self.produced as f64 * self.step;
            let whole = position.floor() as i64;
            let first = (whole - self.half as i64 + 1 - self.base) as usize;
            if first + taps > self.held.len() {
                // Forget what no later sample needs.
                let done = first.min(self.held.len());
                self.held.drain(..done);
                self.base += done as i64;
                return;
            }
            let phase = ((position - whole as f64) * PHASES as f64).round() as usize;
            let filter = &self.table[phase * taps..(phase + 1) * taps];
            out.push(self.held[first..first + taps].iter().zip(filter).map(|(s, f)| s * f).sum());
            self.produced += 1;
        }
    }
}

/// Resamples a whole recording to 16 kHz.
pub fn resample_to_16k(samples: &[f32], rate: u32) -> Vec<f32> {
    if rate == TARGET_RATE || samples.is_empty() {
        return samples.to_vec();
    }
    let len = (samples.len() as u64 * u64::from(TARGET_RATE) / u64::from(rate.max(1))) as usize;
    let mut resampler = Resampler::new(rate);
    let mut out = Vec::with_capacity(len + 1);
    resampler.push(samples, &mut out);
    resampler.push(&vec![0.0; resampler.half + 1], &mut out);
    out.resize(len, 0.0);
    out
}

/// Result of analysing a 16 kHz recording.
pub struct Analysis {
    pub has_speech: bool,
    pub start: usize,
    pub end: usize,
}

/// Finds the region containing speech using frame energy relative to the noise floor.
pub fn analyse(samples: &[f32]) -> Analysis {
    const FRAME: usize = 320; // 20 ms at 16 kHz
    if samples.len() < FRAME * 5 {
        return Analysis { has_speech: false, start: 0, end: samples.len() };
    }
    let rms: Vec<f32> = samples
        .chunks(FRAME)
        .map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    let mut sorted = rms.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let floor = sorted[sorted.len() / 7];
    let peak = *sorted.last().unwrap_or(&0.0);
    let threshold = (floor * 3.0).max(0.0025);
    let loud: Vec<usize> = rms.iter().enumerate().filter(|(_, v)| **v > threshold).map(|(i, _)| i).collect();
    // Require ~100 ms of energy above the floor before we call it speech.
    if peak < 0.002 || loud.len() < 5 {
        return Analysis { has_speech: false, start: 0, end: samples.len() };
    }
    let pad = 15; // 300 ms
    let first = loud[0].saturating_sub(pad);
    let last = (loud[loud.len() - 1] + pad + 1).min(rms.len());
    Analysis { has_speech: true, start: first * FRAME, end: (last * FRAME).min(samples.len()) }
}

/// Encodes mono f32 samples as 16-bit PCM WAV, normalising quiet recordings.
pub fn encode_wav(samples: &[f32], rate: u32) -> Result<Vec<u8>> {
    let peak = samples.iter().fold(0f32, |m, v| m.max(v.abs()));
    // Gentle normalisation: bring the peak to ~-1 dBFS, at most 8x gain.
    let gain = if peak > 0.0 { (0.89 / peak).clamp(1.0, 8.0) } else { 1.0 };
    let spec = hound::WavSpec { channels: 1, sample_rate: rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut cursor = Cursor::new(Vec::with_capacity(samples.len() * 2 + 44));
    {
        let mut w = hound::WavWriter::new(&mut cursor, spec)?;
        for s in samples {
            let v = (s * gain).clamp(-1.0, 1.0);
            w.write_sample((v * i16::MAX as f32) as i16)?;
        }
        w.finalize()?;
    }
    Ok(cursor.into_inner())
}

/// Decodes a WAV file into mono f32 samples (used for tests and the debug audio override).
pub fn decode_wav(bytes: &[u8]) -> Result<Captured> {
    let mut reader = hound::WavReader::new(Cursor::new(bytes))?;
    let spec = reader.spec();
    let ch = spec.channels.max(1) as usize;
    let raw: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().filter_map(Result::ok).collect(),
        hound::SampleFormat::Int => {
            let max = (1i64 << (spec.bits_per_sample - 1)) as f32;
            reader.samples::<i32>().filter_map(Result::ok).map(|v| v as f32 / max).collect()
        }
    };
    let samples = raw.chunks(ch).map(|f| f.iter().sum::<f32>() / f.len() as f32).collect();
    Ok(Captured { samples, sample_rate: spec.sample_rate, began: None })
}

// ---------------------------------------------------------------------------------------------
// UI sounds
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub enum Sound {
    Start,
    CommandStart,
    Stop,
    Done,
    Error,
    Cancel,
}

/// (frequency Hz, duration ms, gap after ms)
fn notes(sound: Sound) -> &'static [(f32, u32, u32)] {
    match sound {
        Sound::Start => &[(784.0, 70, 10), (1175.0, 110, 0)],
        Sound::CommandStart => &[(659.0, 60, 10), (880.0, 60, 10), (1319.0, 110, 0)],
        Sound::Stop => &[(1047.0, 60, 10), (784.0, 90, 0)],
        Sound::Done => &[(1319.0, 60, 0)],
        Sound::Error => &[(311.0, 120, 50), (233.0, 180, 0)],
        Sound::Cancel => &[(587.0, 70, 10), (440.0, 90, 0)],
    }
}

fn synth(sound: Sound, rate: u32, volume: f32) -> Vec<f32> {
    let mut out = Vec::new();
    for &(freq, ms, gap) in notes(sound) {
        let n = (rate as f32 * ms as f32 / 1000.0) as usize;
        let attack = (rate as f32 * 0.006) as usize;
        for i in 0..n {
            let t = i as f32 / rate as f32;
            let env_a = (i as f32 / attack.max(1) as f32).min(1.0);
            let env_d = (-(i as f32) / n as f32 * 4.0).exp();
            // Soft bell: fundamental plus a quiet octave partial.
            let v = (2.0 * std::f32::consts::PI * freq * t).sin() * 0.8
                + (2.0 * std::f32::consts::PI * freq * 2.0 * t).sin() * 0.12 * env_d;
            out.push(v * env_a * env_d * volume * 0.35);
        }
        out.extend(std::iter::repeat_n(0.0, (rate as f32 * gap as f32 / 1000.0) as usize));
    }
    // Short fade tail so the device doesn't click.
    out.extend(std::iter::repeat_n(0.0, (rate as f32 * 0.03) as usize));
    out
}

/// The sound as a 16-bit WAV file at full volume (macOS plays these through NSSound).
#[cfg(target_os = "macos")]
pub fn sound_wav(sound: Sound) -> Result<Vec<u8>> {
    const RATE: u32 = 44_100;
    let samples = synth(sound, RATE, 1.0);
    let spec = hound::WavSpec { channels: 1, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut cursor = Cursor::new(Vec::with_capacity(samples.len() * 2 + 44));
    {
        let mut w = hound::WavWriter::new(&mut cursor, spec)?;
        for s in samples {
            w.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
        }
        w.finalize()?;
    }
    Ok(cursor.into_inner())
}

/// macOS: why recording can't start, if the microphone permission is missing. Shows the
/// permission prompt the first time.
#[cfg(target_os = "macos")]
pub fn microphone_permission_problem() -> Option<String> {
    use crate::macos::permissions;
    if test_audio().is_some() {
        return None;
    }
    match permissions::microphone_status() {
        "granted" => None,
        "undetermined" => {
            permissions::request_microphone();
            Some("Allow OpenDictate to use the microphone, then try again.".into())
        }
        _ => Some("OpenDictate can’t use the microphone. Allow it in System Settings → Privacy & Security → Microphone.".into()),
    }
}

/// Plays a UI sound without blocking.
pub fn play(sound: Sound, volume: f32) {
    if volume <= 0.0 {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        crate::macos::sound::play(sound, volume);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = thread::Builder::new().name("od-sound".into()).spawn(move || {
        if let Err(e) = play_blocking(sound, volume) {
            log::debug!("could not play sound: {e:#}");
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn play_blocking(sound: Sound, volume: f32) -> Result<()> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or_else(|| anyhow!("no output device"))?;
    let config = device.default_output_config()?;
    let rate = config.sample_rate().0;
    let channels = config.channels() as usize;
    let format = config.sample_format();
    let samples = Arc::new(synth(sound, rate, volume.clamp(0.0, 1.0)));
    let total = samples.len();
    let pos = Arc::new(AtomicU32::new(0));
    let stream_config: cpal::StreamConfig = config.into();

    macro_rules! out_stream {
        ($t:ty) => {{
            let samples = samples.clone();
            let pos = pos.clone();
            device.build_output_stream(
                &stream_config,
                move |data: &mut [$t], _: &cpal::OutputCallbackInfo| {
                    for frame in data.chunks_mut(channels) {
                        let p = pos.fetch_add(1, Ordering::Relaxed) as usize;
                        let v = samples.get(p).copied().unwrap_or(0.0);
                        for s in frame.iter_mut() {
                            *s = <$t as cpal::FromSample<f32>>::from_sample_(v);
                        }
                    }
                },
                |e| log::debug!("sound stream error: {e}"),
                None,
            )?
        }};
    }
    let stream = match format {
        SampleFormat::F32 => out_stream!(f32),
        SampleFormat::I16 => out_stream!(i16),
        SampleFormat::U16 => out_stream!(u16),
        SampleFormat::I32 => out_stream!(i32),
        other => return Err(anyhow!("unsupported output format {other:?}")),
    };
    stream.play()?;
    let ms = (total as f32 / rate as f32 * 1000.0) as u64 + 80;
    thread::sleep(Duration::from_millis(ms));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_halves_length() {
        let s: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.01).sin()).collect();
        let r = resample_to_16k(&s, 48_000);
        assert_eq!(r.len(), 16_000);
    }

    #[test]
    fn resampling_keeps_speech_and_drops_what_does_not_fit() {
        for rate in [48_000u32, 44_100, 24_000, 8_000, 96_000] {
            let tone = |hz: f32| -> Vec<f32> { (0..rate).map(|i| (i as f32 / rate as f32 * hz * std::f32::consts::TAU).sin()).collect() };
            let level = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
            let speech = resample_to_16k(&tone(1000.0), rate);
            assert_eq!(speech.len(), 16_000);
            assert!((level(&speech[500..15_500]) - 0.707).abs() < 0.02, "{rate}");
            // In time with the original.
            let same: f32 = (500..15_500).map(|i| (speech[i] - (i as f32 / 16.0 * std::f32::consts::TAU).sin()).abs()).fold(0.0, f32::max);
            assert!(same < 0.03, "{rate}: {same}");
            if rate > 24_000 {
                // Would fold back to 6 kHz.
                assert!(level(&resample_to_16k(&tone(10_000.0), rate)[500..15_500]) < 0.01, "{rate}");
            }
        }
    }

    #[test]
    fn resampling_in_blocks_changes_nothing() {
        let input: Vec<f32> = (0..44_100).map(|i| (i as f32 * 0.03).sin() * (i as f32 * 0.0007).cos()).collect();
        let mut whole = Vec::new();
        Resampler::new(44_100).push(&input, &mut whole);
        let (mut parts, mut resampler) = (Vec::new(), Resampler::new(44_100));
        for block in input.chunks(441) {
            resampler.push(block, &mut parts);
        }
        assert_eq!(whole, parts);
    }

    #[test]
    fn silence_has_no_speech() {
        let s = vec![0.0005f32; 16_000];
        assert!(!analyse(&s).has_speech);
    }

    #[test]
    fn tone_is_detected_and_trimmed() {
        let mut s = vec![0.0f32; 16_000];
        s.extend((0..16_000).map(|i| (i as f32 * 0.1).sin() * 0.3));
        s.extend(vec![0.0f32; 16_000]);
        let a = analyse(&s);
        assert!(a.has_speech);
        assert!(a.start > 8_000 && a.start < 16_000);
        assert!(a.end > 32_000 && a.end < 40_000);
    }

    #[test]
    fn wav_roundtrip() {
        let s: Vec<f32> = (0..1600).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let wav = encode_wav(&s, 16_000).unwrap();
        let back = decode_wav(&wav).unwrap();
        assert_eq!(back.sample_rate, 16_000);
        assert_eq!(back.samples.len(), 1600);
    }
}
