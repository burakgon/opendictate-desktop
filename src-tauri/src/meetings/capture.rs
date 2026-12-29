//! Recording a meeting: the microphone and what the computer plays, as two files that cover the
//! same time.
//!
//! Devices come and go during an hour-long meeting: headphones get connected, a Bluetooth headset
//! runs out of battery, the clocks of two sound cards drift apart. So the wall clock is in charge.
//! Every track is padded or trimmed to it, and a source that stops delivering is opened again.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{anyhow, Context, Result};
use cpal::traits::DeviceTrait;
#[cfg(not(target_os = "linux"))]
use cpal::traits::HostTrait;
use parking_lot::Mutex;

use super::speech::{samples, RATE};
use crate::{
    audio::{self, Resampler},
    files,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Track {
    Mic,
    System,
}

impl Track {
    pub fn path(self, dir: &Path) -> PathBuf {
        dir.join(match self {
            Track::Mic => "mic.pcm",
            Track::System => "system.pcm",
        })
    }

    /// Reads a stretch of a recording, which may still be going on.
    pub fn read(self, dir: &Path, range: std::ops::Range<u64>) -> Result<Vec<f32>> {
        let mut file = File::open(self.path(dir))?;
        file.seek(SeekFrom::Start(range.start * 2))?;
        let mut bytes = Vec::new();
        file.take((range.end - range.start) * 2).read_to_end(&mut bytes)?;
        Ok(bytes.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0).collect())
    }

    /// Samples on disk; 0 without a recording.
    pub fn len(self, dir: &Path) -> u64 {
        std::fs::metadata(self.path(dir)).map_or(0, |m| m.len() / 2)
    }
}

/// Where a source leaves its samples until the recording thread collects them.
#[derive(Default)]
struct Inbox {
    samples: Mutex<Vec<f32>>,
    /// When the last of them was heard. Whoever wants both keeps `samples` locked meanwhile.
    heard: Mutex<Option<Instant>>,
    rate: AtomicU32,
    failed: AtomicBool,
    /// It matters to the hundredth of a second when something was played. In a meeting it doesn't.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    prompt: bool,
}

impl Inbox {
    /// For a source that doesn't tell when it heard something: just now.
    fn deliver(self: &Arc<Self>) -> impl FnMut(&[f32]) + Send + 'static {
        let mut deliver = self.deliver_from();
        move |mono| deliver(mono, Instant::now())
    }

    fn deliver_from(self: &Arc<Self>) -> impl FnMut(&[f32], Instant) + Send + 'static {
        let inbox = self.clone();
        move |mono, heard| {
            let mut samples = inbox.samples.lock();
            samples.extend_from_slice(mono);
            *inbox.heard.lock() = Some(heard);
        }
    }
}

/// Something that is being recorded; dropping it stops it.
#[allow(dead_code)] // held for their Drop
enum Source {
    Stream(audio::Listening),
    #[cfg(target_os = "macos")]
    Tap(crate::macos::system_audio::Tap),
    #[cfg(target_os = "linux")]
    Process(Process),
    Replay(Replay),
}

/// Plays a WAV file in real time, for tests.
struct Replay(Arc<AtomicBool>);

impl Drop for Replay {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// `skip` seconds have already been played.
fn replay(path: String, inbox: &Arc<Inbox>, skip: f64) -> Result<Source> {
    let audio = audio::decode_wav(&std::fs::read(&path)?)?;
    inbox.rate.store(audio.sample_rate, Ordering::Relaxed);
    let stop = Arc::new(AtomicBool::new(false));
    let (stopped, mut deliver) = (stop.clone(), inbox.deliver());
    thread::spawn(move || {
        let (started, rate) = (Instant::now(), f64::from(audio.sample_rate));
        let first = (skip * rate) as usize;
        let mut sent = first;
        while !stopped.load(Ordering::Relaxed) && sent < audio.samples.len() {
            thread::sleep(Duration::from_millis(20));
            let due = (first + (started.elapsed().as_secs_f64() * rate) as usize).min(audio.samples.len());
            deliver(&audio.samples[sent.min(due)..due]);
            sent = due;
        }
    });
    Ok(Source::Replay(Replay(stop)))
}

/// A recording program that writes 16-bit samples to its standard output.
#[cfg(target_os = "linux")]
struct Process(std::process::Child);

#[cfg(target_os = "linux")]
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Where the computer's sound comes out, as `pactl info` tells it.
#[cfg(any(target_os = "linux", test))]
fn sink_in(info: &str) -> Option<String> {
    info.lines().find_map(|l| l.trim().strip_prefix("Default Sink:")).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// The same, looked up every few seconds.
#[cfg(target_os = "linux")]
pub fn default_sink() -> String {
    static LAST: Mutex<Option<(Instant, String)>> = Mutex::new(None);
    let mut last = LAST.lock();
    if let Some((_, sink)) = last.as_ref().filter(|(when, _)| when.elapsed() < Duration::from_secs(4)) {
        return sink.clone();
    }
    let info = crate::outside::command("pactl").arg("info").env("LC_ALL", "C").output();
    let sink = info.ok().and_then(|o| sink_in(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default();
    *last = Some((Instant::now(), sink.clone()));
    sink
}

#[cfg(target_os = "linux")]
fn monitor(inbox: &Arc<Inbox>) -> Result<Source> {
    use std::process::Stdio;
    // By its name: a recording doesn't follow when another output becomes the default.
    let sink = default_sink();
    let source = if sink.is_empty() { "@DEFAULT_MONITOR@".to_string() } else { format!("{sink}.monitor") };
    let (name, latency, bytes) = if inbox.prompt { ("Dictation", 20, 640) } else { ("Meeting", 60, 3200) };
    let mut child = crate::outside::command("parec")
        .args(["-d", &source, "--raw", "--format=s16le", "--rate=16000", "--channels=1", &format!("--latency-msec={latency}")])
        .args(["--client-name=OpenDictate", &format!("--stream-name={name}")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Recording the computer’s sound needs `parec` (package pulseaudio-utils)")?;
    let mut out = child.stdout.take().ok_or_else(|| anyhow!("no output from parec"))?;
    inbox.rate.store(RATE as u32, Ordering::Relaxed);
    let (failed, mut deliver) = (inbox.clone(), inbox.deliver());
    thread::spawn(move || {
        let mut buf = vec![0u8; bytes];
        while out.read_exact(&mut buf).is_ok() {
            let mono: Vec<f32> = buf.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0).collect();
            deliver(&mono);
        }
        failed.failed.store(true, Ordering::Relaxed);
    });
    Ok(Source::Process(Process(child)))
}

fn stream(device: &cpal::Device, config: cpal::SupportedStreamConfig, inbox: &Arc<Inbox>) -> Result<Source> {
    inbox.rate.store(config.sample_rate().0, Ordering::Relaxed);
    let failed = inbox.clone();
    Ok(Source::Stream(audio::open_stream(device, config, inbox.deliver(), move || failed.failed.store(true, Ordering::Relaxed))?))
}

/// `OPENDICTATE_TEST_SYSTEM_AUDIO`: a WAV file used instead of what the computer plays.
fn test_system_audio() -> Option<String> {
    std::env::var("OPENDICTATE_TEST_SYSTEM_AUDIO").ok().filter(|p| !p.is_empty())
}

/// A file is played instead of listening to a device.
pub fn replaying(track: Track) -> bool {
    match track {
        Track::Mic => audio::test_audio(),
        Track::System => test_system_audio(),
    }
    .is_some()
}

/// The program that records the computer's sound is installed.
#[cfg(target_os = "linux")]
pub fn can_monitor() -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|dir| dir.join("parec").is_file()))
}

fn open(track: Track, microphone: &str, inbox: &Arc<Inbox>, elapsed: f64) -> Result<Source> {
    match track {
        Track::Mic => {
            if let Some(path) = audio::test_audio() {
                return replay(path, inbox, elapsed);
            }
            let device = audio::find_input_device(microphone)?;
            let config = device.default_input_config().context("the microphone has no usable configuration")?;
            stream(&device, config, inbox)
        }
        Track::System => {
            if let Some(path) = test_system_audio() {
                return replay(path, inbox, elapsed);
            }
            #[cfg(target_os = "macos")]
            {
                let tap = crate::macos::system_audio::Tap::start(inbox.deliver_from())?;
                inbox.rate.store(tap.rate, Ordering::Relaxed);
                Ok(Source::Tap(tap))
            }
            #[cfg(target_os = "linux")]
            {
                monitor(inbox)
            }
            #[cfg(target_os = "windows")]
            {
                // WASAPI records an output device when it is opened for input ("loopback").
                let device = cpal::default_host().default_output_device().ok_or_else(|| anyhow!("no speakers or headphones found"))?;
                let config = device.default_output_config().context("the output device has no usable configuration")?;
                stream(&device, config, inbox)
            }
        }
    }
}

/// What the source of a track depends on; when it changes, the source is opened again.
fn device_now(track: Track, microphone: &str) -> String {
    match track {
        _ if replaying(track) => String::new(),
        // PulseAudio and PipeWire move it to a new default microphone themselves.
        #[cfg(target_os = "linux")]
        Track::Mic => {
            let _ = microphone;
            String::new()
        }
        #[cfg(target_os = "linux")]
        Track::System => default_sink(),
        #[cfg(not(target_os = "linux"))]
        Track::Mic => {
            let host = cpal::default_host();
            let named = |d: &cpal::Device| d.name().is_ok_and(|n| n == microphone);
            // The chosen microphone, whenever it is there.
            let chosen = if microphone.is_empty() { None } else { host.input_devices().ok().and_then(|mut l| l.find(named)) };
            let Some(device) = chosen.or_else(|| host.default_input_device()) else { return String::new() };
            let rate = device.default_input_config().map_or(0, |c| c.sample_rate().0);
            format!("{} at {rate} Hz", device.name().unwrap_or_default())
        }
        #[cfg(target_os = "macos")]
        Track::System => crate::macos::system_audio::output_device(),
        #[cfg(target_os = "windows")]
        Track::System => cpal::default_host().default_output_device().and_then(|d| d.name().ok()).unwrap_or_default(),
    }
}

/// Hears what the computer plays, for somebody who isn't recording a meeting. Dropping it ends that.
pub struct Ears {
    _source: Source,
    inbox: Arc<Inbox>,
    device: String,
}

impl Ears {
    /// `elapsed`: how many seconds of a test have been played already.
    pub fn open(elapsed: f64) -> Result<Self> {
        let inbox = Arc::new(Inbox { prompt: true, ..Default::default() });
        let device = device_now(Track::System, "");
        Ok(Self { _source: open(Track::System, "", &inbox, elapsed)?, inbox, device })
    }

    /// What has come since the last time, how many samples of it make a second, and when the last of them was played.
    pub fn take(&self) -> Option<(Vec<f32>, u32, Instant)> {
        let mut samples = self.inbox.samples.lock();
        let heard = (*self.inbox.heard.lock())?;
        (!samples.is_empty()).then(|| (std::mem::take(&mut *samples), self.inbox.rate.load(Ordering::Relaxed), heard))
    }

    /// It has stopped working, or the sound comes out of something else now.
    pub fn stale(&self) -> bool {
        self.inbox.failed.load(Ordering::Relaxed) || device_now(Track::System, "") != self.device
    }
}

/// How long a source may deliver nothing before it is opened again, and whether something is
/// wrong with it then. Windows sends nothing while nothing plays.
fn stall_limit(track: Track) -> (Duration, bool) {
    match track {
        Track::System if cfg!(target_os = "windows") => (Duration::from_secs(30), false),
        _ => (Duration::from_secs(4), true),
    }
}

/// When it may be a mistake that the computer has been silent from the start.
const SILENT: f64 = 150.0;
const NOTHING_HEARD: &str = if cfg!(target_os = "macos") {
    "Nothing has been heard from the computer yet."
} else {
    "Nothing has been heard from the computer yet. Is the call using other speakers than the computer’s default ones?"
};

struct Channel {
    track: Track,
    file: File,
    inbox: Arc<Inbox>,
    source: Option<Source>,
    device: String,
    resampler: Resampler,
    /// 16 kHz samples that are not in the file yet.
    queue: Vec<f32>,
    /// The next samples have to find their place on the clock first.
    align: bool,
    heard: Instant,
    retry: Instant,
    /// Since when there was nothing but zeros.
    zeros: Option<Instant>,
    /// There was something else at least once.
    sounded: bool,
}

/// The part of a track that may still change because of late samples.
const SETTLE: f32 = 0.7;
/// Missing this much means the source stopped for a moment.
const GAP: f32 = 0.6;
/// Being ahead of the clock by this much means the sound card is fast.
const AHEAD: f32 = 0.25;
/// The recording never takes this long for one round, unless the computer was asleep.
const ASLEEP: Duration = Duration::from_secs(20);

impl Channel {
    fn new(track: Track, dir: &Path) -> Result<Self> {
        let now = Instant::now();
        Ok(Self {
            track,
            file: files::private(&track.path(dir))?,
            inbox: Arc::default(),
            source: None,
            device: String::new(),
            resampler: Resampler::new(RATE as u32),
            queue: vec![],
            align: true,
            heard: now,
            retry: now,
            zeros: None,
            sounded: false,
        })
    }

    fn open(&mut self, microphone: &str, elapsed: f64) -> Result<()> {
        self.source = None;
        // Samples of the old source must not mix with the new one's.
        self.inbox = Arc::default();
        self.device = device_now(self.track, microphone);
        self.align = true;
        self.heard = Instant::now();
        self.source = Some(open(self.track, microphone, &self.inbox, elapsed)?);
        Ok(())
    }

    /// Collects what arrived; `written` samples are on disk, and it is `now` on the clock.
    /// Returns the loudness.
    fn collect(&mut self, written: u64, now: u64, muted: bool) -> f32 {
        let raw = std::mem::take(&mut *self.inbox.samples.lock());
        let mut level = 0.0;
        if !raw.is_empty() {
            self.heard = Instant::now();
            if raw.iter().any(|v| *v != 0.0) {
                (self.zeros, self.sounded) = (None, true);
            } else {
                self.zeros.get_or_insert(self.heard);
            }
            let rate = self.inbox.rate.load(Ordering::Relaxed);
            if self.resampler.rate() != rate {
                self.resampler = Resampler::new(rate);
            }
            let mut fresh = Vec::with_capacity(raw.len());
            self.resampler.push(&raw, &mut fresh);
            if muted {
                fresh.fill(0.0);
            }
            level = (fresh.iter().map(|v| v * v).sum::<f32>() / fresh.len().max(1) as f32).sqrt();
            if std::mem::take(&mut self.align) {
                self.place(&mut fresh, written, now);
            }
            self.queue.append(&mut fresh);
        }
        let position = written + self.queue.len() as u64;
        if position + samples(GAP) as u64 <= now {
            let upto = now - samples(GAP / 3.0) as u64;
            self.queue.resize((upto - written) as usize, 0.0);
            self.align = true;
        } else if position > now + samples(AHEAD) as u64 {
            self.queue.truncate((now - written) as usize);
        }
        level
    }

    /// Lets `fresh` samples, which just arrived, begin where they belong on the clock.
    fn place(&mut self, fresh: &mut Vec<f32>, written: u64, now: u64) {
        let begins = now.saturating_sub(fresh.len() as u64);
        let position = written + self.queue.len() as u64;
        if begins >= position {
            self.queue.resize((begins - written) as usize, 0.0);
        } else {
            let late = ((position - begins) as usize).min(fresh.len());
            fresh.drain(..late);
        }
    }

    /// Moves the first `count` samples to the file, with silence for what is missing.
    fn write(&mut self, count: usize) -> Result<()> {
        if self.queue.len() < count {
            self.queue.resize(count, 0.0);
        }
        let bytes: Vec<u8> = self.queue.drain(..count).flat_map(|v| ((v.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes()).collect();
        self.file.write_all(&bytes).context("The recording could not be saved. Is the disk full?")
    }
}

enum Order {
    Pause(bool),
    Stop,
}

/// What everyone else may know about a running recording.
#[derive(Default)]
pub struct Live {
    /// Samples on disk, the same for every track.
    pub written: AtomicU64,
    pub paused: AtomicBool,
    /// The user doesn't want to be recorded right now.
    pub muted: AtomicBool,
    /// The user is dictating into another app.
    pub dictating: AtomicBool,
    /// Others take part through the computer. Without them it doesn't matter that it is silent.
    pub call: AtomicBool,
    levels: [AtomicU32; 2],
    /// What is wrong with a source, if something is.
    problem: Mutex<Option<String>>,
}

impl Live {
    pub fn level(&self, track: Track) -> f32 {
        f32::from_bits(self.levels[track as usize].load(Ordering::Relaxed))
    }

    pub fn problem(&self) -> Option<String> {
        self.problem.lock().clone()
    }
}

/// A running recording.
pub struct Recording {
    orders: mpsc::Sender<Order>,
    thread: thread::JoinHandle<Result<()>>,
    pub live: Arc<Live>,
}

impl Recording {
    /// Opens the devices and starts writing to `dir`. `ended` is called when the recording ends
    /// by itself, because it can't be written any more.
    pub fn start(dir: &Path, tracks: &[Track], microphone: &str, ended: impl FnOnce(anyhow::Error) + Send + 'static) -> Result<Self> {
        let live = Arc::new(Live::default());
        let (orders, inbox) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let (dir, tracks, microphone, shared) = (dir.to_path_buf(), tracks.to_vec(), microphone.to_string(), live.clone());
        let thread = thread::Builder::new().name("od-meeting".into()).spawn(move || {
            let begun = Instant::now();
            let setup = || -> Result<Vec<Channel>> {
                let (mut channels, mut open, mut problem) = (Vec::new(), 0, None);
                for track in tracks {
                    let mut channel = Channel::new(track, &dir)?;
                    match channel.open(&microphone, 0.0) {
                        Ok(()) => open += 1,
                        Err(e) => {
                            log::warn!("{track:?}: {e:#}");
                            problem = Some(e);
                        }
                    }
                    channels.push(channel);
                }
                // One side of a call is better than nothing: the other is tried again and again.
                match problem {
                    Some(e) if open == 0 => Err(e),
                    _ => Ok(channels),
                }
            };
            let channels = match setup() {
                Ok(c) => c,
                Err(e) => {
                    let _ = ready.send(Err(e));
                    return Ok(());
                }
            };
            let _ = ready.send(Ok(()));
            let result = record(channels, &microphone, &shared, &inbox, begun);
            if let Err(e) = result {
                log::error!("the recording ended: {e:#}");
                ended(e);
            }
            Ok(())
        })?;
        match started.recv_timeout(Duration::from_secs(12)) {
            Ok(Ok(())) => Ok(Self { orders, thread, live }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(anyhow!("the recording did not start in time")),
        }
    }

    pub fn pause(&self, paused: bool) {
        self.live.paused.store(paused, Ordering::Relaxed);
        let _ = self.orders.send(Order::Pause(paused));
    }

    /// Ends the recording and returns its length in samples.
    pub fn stop(self) -> u64 {
        let _ = self.orders.send(Order::Stop);
        let _ = self.thread.join();
        self.live.written.load(Ordering::Relaxed)
    }
}

/// `begun`: when the first device was about to be opened. That may take a moment, in which the
/// others are listening already.
fn record(mut channels: Vec<Channel>, microphone: &str, live: &Live, orders: &mpsc::Receiver<Order>, begun: Instant) -> Result<()> {
    let _awake = crate::platform::keep_awake("Recording a meeting");
    let (mut running, mut elapsed, mut last) = (true, Duration::ZERO, begun);
    let mut written = 0u64;
    let mut checked = Instant::now();
    loop {
        let order = orders.recv_timeout(Duration::from_millis(80));
        let step = std::mem::replace(&mut last, Instant::now()).elapsed();
        // When the computer was asleep, nothing was recorded and nothing is missing.
        if running && step < ASLEEP {
            elapsed += step;
        }
        let now = (elapsed.as_secs_f64() * RATE as f64) as u64;
        let ending = !matches!(order, Err(mpsc::RecvTimeoutError::Timeout) | Ok(Order::Pause(false)));

        if running {
            for c in &mut channels {
                let muted = c.track == Track::Mic && (live.muted.load(Ordering::Relaxed) || live.dictating.load(Ordering::Relaxed));
                let level = c.collect(written, now, muted);
                if level > 0.0 || c.heard.elapsed() > Duration::from_millis(300) {
                    live.levels[c.track as usize].store(level.to_bits(), Ordering::Relaxed);
                }
            }
            let upto = if ending { now } else { now.saturating_sub(samples(SETTLE) as u64) };
            if upto > written {
                for c in &mut channels {
                    c.write((upto - written) as usize)?;
                }
                written = upto;
                live.written.store(written, Ordering::Relaxed);
            }
        }

        match order {
            Ok(Order::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            Ok(Order::Pause(true)) if running => {
                running = false;
                for c in &mut channels {
                    c.source = None;
                    c.queue.clear();
                }
                live.levels.iter().for_each(|l| l.store(0, Ordering::Relaxed));
            }
            Ok(Order::Pause(false)) if !running => {
                running = true;
                for c in &mut channels {
                    if let Err(e) = c.open(microphone, elapsed.as_secs_f64()) {
                        log::warn!("{:?}: {e:#}", c.track);
                    }
                }
            }
            _ => {}
        }

        if running && checked.elapsed() > Duration::from_secs(1) {
            checked = Instant::now();
            let mut problem = None;
            for c in &mut channels {
                supervise(c, microphone, elapsed.as_secs_f64(), live.call.load(Ordering::Relaxed), &mut problem);
            }
            *live.problem.lock() = problem;
        }
    }
}

/// Opens a source again when it stopped working or its device was replaced. What is wrong with the
/// computer's sound only matters during a call.
fn supervise(c: &mut Channel, microphone: &str, elapsed: f64, call: bool, problem: &mut Option<String>) {
    let (limit, wrong) = stall_limit(c.track);
    let stalled = c.heard.elapsed() > limit;
    let broken = c.source.is_none() || c.inbox.failed.load(Ordering::Relaxed) || stalled;
    let moved = !broken && device_now(c.track, microphone) != c.device;
    if (broken || moved) && c.retry.elapsed() > Duration::from_secs(3) {
        c.retry = Instant::now();
        log::info!("{:?}: opening the device again ({})", c.track, if moved { "it changed" } else { "it stopped" });
        if let Err(e) = c.open(microphone, elapsed) {
            log::warn!("{:?}: {e:#}", c.track);
        }
    }
    let lost = c.source.is_none() || stalled && wrong;
    match c.track {
        Track::Mic if lost => *problem = Some("There is no microphone. Connect one, and it will be recorded too.".into()),
        Track::Mic if c.zeros.is_some_and(|z| z.elapsed() > Duration::from_secs(8)) => {
            *problem = Some("No sound from the microphone. Is it muted?".into());
        }
        Track::System if lost && call => {
            problem.get_or_insert("The computer’s sound can’t be recorded right now.".into());
        }
        Track::System if !c.sounded && elapsed > SILENT && call => {
            problem.get_or_insert(NOTHING_HEARD.into());
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(dir: &Path) -> Channel {
        std::fs::create_dir_all(dir).unwrap();
        Channel::new(Track::Mic, dir).unwrap()
    }

    fn folder(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("od-capture-{name}-{}", std::process::id()))
    }

    fn arrive(c: &Channel, secs: f32, value: f32) {
        c.inbox.rate.store(16_000, Ordering::Relaxed);
        c.inbox.samples.lock().extend(vec![value; samples(secs)]);
    }

    #[test]
    fn keeps_time_through_gaps() {
        let dir = folder("gaps");
        let mut c = channel(&dir);
        let at = |s: f32| samples(s) as u64;
        // The first sound arrives half a second late.
        arrive(&c, 0.1, 0.5);
        c.collect(0, at(0.6), false);
        assert_eq!(c.queue.len(), samples(0.6));
        assert_eq!((c.queue[samples(0.4)], c.queue[samples(0.55)]), (0.0, 0.5));
        // Then nothing for two seconds: silence, and the next sound is in its right place.
        c.collect(0, at(2.6), false);
        assert_eq!(c.queue.len(), samples(2.4));
        arrive(&c, 0.2, 0.7);
        c.collect(0, at(3.0), false);
        assert_eq!(c.queue.len(), samples(3.0));
        assert_eq!((c.queue[samples(2.7)], c.queue[samples(2.9)]), (0.0, 0.7));
        // A fast sound card is held back.
        arrive(&c, 0.5, 0.7);
        c.collect(0, at(3.1), false);
        assert_eq!(c.queue.len(), samples(3.1));
        // What is written can be read back.
        c.write(samples(3.0)).unwrap();
        assert_eq!(Track::Mic.len(&dir), at(3.0));
        let back = Track::Mic.read(&dir, at(2.85)..at(2.95)).unwrap();
        assert!(back.len() == samples(0.1) && back.iter().all(|v| (v - 0.7).abs() < 0.001));
        assert!(Track::System.read(&dir, 0..1).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn keeps_what_is_said_while_the_devices_open() {
        let dir = folder("opening");
        let mic = channel(&dir);
        // The microphone was there after a moment, the computer's sound a second later.
        arrive(&mic, 1.0, 0.5);
        let begun = Instant::now().checked_sub(Duration::from_millis(1200)).unwrap();
        let (orders, inbox) = mpsc::channel();
        orders.send(Order::Stop).unwrap();
        let live = Live::default();
        record(vec![mic, Channel::new(Track::System, &dir).unwrap()], "", &live, &inbox, begun).unwrap();
        let end = live.written.load(Ordering::Relaxed);
        assert!(end >= samples(1.2) as u64 && Track::System.len(&dir) == end);
        let back = Track::Mic.read(&dir, 0..end).unwrap();
        let (silence, said) = back.split_at(back.len() - samples(1.0));
        assert!(silence.iter().all(|v| *v == 0.0) && said.iter().all(|v| (v - 0.5).abs() < 0.001));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn finds_the_output() {
        let info = "Server Name: PulseAudio (on PipeWire 1.2.7)\nDefault Sample Specification: float32le 2ch 48000Hz\nDefault Sink: alsa_output.usb-Jabra-00.analog-stereo\nDefault Source: alsa_input.pci\n";
        assert_eq!(sink_in(info).as_deref(), Some("alsa_output.usb-Jabra-00.analog-stereo"));
        assert_eq!(sink_in("Default Sink:\nCookie: 1"), None);
    }

    #[test]
    fn notices_when_the_computer_is_never_heard() {
        let dir = folder("silent");
        std::fs::create_dir_all(&dir).unwrap();
        let mut c = Channel::new(Track::System, &dir).unwrap();
        // As if it were running.
        c.source = Some(Source::Replay(Replay(Arc::default())));
        c.device = device_now(Track::System, "");
        let problem_in = |c: &mut Channel, elapsed: f64, call: bool| {
            let mut problem = None;
            supervise(c, "", elapsed, call, &mut problem);
            problem
        };
        let problem = |c: &mut Channel, elapsed: f64| problem_in(c, elapsed, true);
        arrive(&c, 0.5, 0.0);
        c.collect(0, samples(0.5) as u64, false);
        assert_eq!(problem(&mut c, 60.0), None);
        assert_eq!(problem(&mut c, 200.0).as_deref(), Some(NOTHING_HEARD));
        // Around a table nobody expects it to be heard.
        assert_eq!(problem_in(&mut c, 200.0, false), None);
        arrive(&c, 0.5, 0.1);
        c.collect(0, samples(1.0) as u64, false);
        assert_eq!(problem(&mut c, 200.0), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn mutes() {
        let dir = folder("mute");
        let mut c = channel(&dir);
        arrive(&c, 0.5, 0.5);
        assert_eq!(c.collect(0, samples(0.5) as u64, true), 0.0);
        assert!(c.queue.iter().all(|v| *v == 0.0));
        let _ = std::fs::remove_dir_all(dir);
    }
}
