//! Runs speech models on this computer, for OpenDictate, which starts it and tells it what to do.
//! A program of its own: whatever happens to a model, or to the driver of a graphics chip, must
//! not happen to a meeting that is being recorded. And when it ends, all the memory is free again.

// On Windows a console would open otherwise.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[path = "../local/protocol.rs"]
#[allow(dead_code)]
mod protocol;

use std::{
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    time::Instant,
};

use protocol::{Answer, Ask, Chip, Part, Reply, Request, Text, Turn, Why, GENTLE, MARK, NO_GPU};
use transcribe_cpp::{
    Backend, BackendMask, CancelToken, Device, DeviceType, DiarizeOptions, DiarizeSession, DiarizeSessionOptions, Error, Model, ModelOptions, Role,
    RunOptions, Session, SessionOptions, TimestampKind, Transcript,
};

/// What is being worked on, and whether it is still wanted.
#[derive(Default)]
struct Wanted {
    current: u64,
    /// Everything up to this one has been given up.
    forgotten: u64,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if has("-V") || has("--version") {
        println!("opendictate-engine {} (transcribe.cpp {})", env!("CARGO_PKG_VERSION"), transcribe_cpp::version());
        return;
    }
    let (gpu, gentle) = (!has(NO_GPU), has(GENTLE));
    if gentle {
        step_back();
    }

    let (cancel, wanted) = (CancelToken::new(), Arc::new(Mutex::new(Wanted::default())));
    let (work, jobs) = mpsc::channel();
    {
        let (cancel, wanted) = (cancel.clone(), wanted.clone());
        std::thread::spawn(move || {
            let _ = listen(&mut io::stdin().lock(), &work, &cancel, &wanted);
            // Whoever wanted something is gone.
            leave();
        });
    }

    let started = if gpu {
        transcribe_cpp::init_backends_default()
    } else {
        transcribe_cpp::init_backends_with(None::<&Path>, BackendMask::for_backend(Backend::Cpu))
    };
    let mut engine = Engine { gpu, threads: threads(gentle), cancel, open: vec![] };
    for (request, sound) in jobs {
        {
            let mut w = wanted.lock().unwrap_or_else(|e| e.into_inner());
            if request.id <= w.forgotten {
                continue;
            }
            w.current = request.id;
            engine.cancel.reset();
        }
        let reply = match &started {
            Ok(()) => engine.answer(&request.ask, &sound).unwrap_or_else(|e| failed(e, gpu)),
            Err(e) => Reply::Failed { why: Why::Other, text: e.to_string() },
        };
        say(&Answer { id: request.id, reply });
    }
    leave();
}

/// Ends the program at once. On an ordinary exit the library tidies up, and stumbles over a model
/// that is still open (on a Mac that is a crash, with a report) or still at work.
fn leave() -> ! {
    #[cfg(unix)]
    // SAFETY: takes no pointers, and nothing happens afterwards.
    unsafe {
        extern "C" {
            fn _exit(status: i32) -> !;
        }
        _exit(0)
    }
    #[cfg(windows)]
    // SAFETY: the handle of this process itself is always valid.
    unsafe {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn TerminateProcess(process: isize, status: u32) -> i32;
        }
        TerminateProcess(GetCurrentProcess(), 0);
    }
    #[cfg(not(unix))]
    std::process::exit(0)
}

/// Reads requests until there won't be any more.
fn listen(input: &mut impl BufRead, work: &mpsc::Sender<(Request, Vec<f32>)>, cancel: &CancelToken, wanted: &Mutex<Wanted>) -> io::Result<()> {
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let request: Request = serde_json::from_str(&line)?;
        if let Ask::Forget { request } = request.ask {
            let mut w = wanted.lock().unwrap_or_else(|e| e.into_inner());
            w.forgotten = w.forgotten.max(request);
            if w.current <= w.forgotten {
                cancel.cancel();
            }
            continue;
        }
        let mut bytes = vec![0; request.ask.samples() * 2];
        input.read_exact(&mut bytes)?;
        let sound = bytes.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0).collect();
        if work.send((request, sound)).is_err() {
            return Ok(());
        }
    }
}

fn say(answer: &Answer) {
    let Ok(line) = serde_json::to_string(answer) else { return };
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{MARK}{line}").and_then(|()| out.flush());
}

fn failed(e: Error, gpu: bool) -> Reply {
    let why = match e {
        // The processor may still manage it.
        Error::Backend(_) | Error::OutOfMemory(_) if gpu => Why::Chip,
        Error::ModelFileNotFound(_) | Error::ModelLoad(_) | Error::UnsupportedRole(_) => Why::Model,
        Error::OutOfMemory(_) => Why::Memory,
        Error::Aborted { .. } => Why::Forgotten,
        _ => Why::Other,
    };
    Reply::Failed { why, text: e.to_string() }
}

enum Job {
    Hear(Session),
    Voices(DiarizeSession),
}

struct Open {
    path: PathBuf,
    model: Model,
    job: Job,
}

struct Engine {
    gpu: bool,
    threads: i32,
    cancel: CancelToken,
    /// The one used last comes last.
    open: Vec<Open>,
}

impl Open {
    /// Listens to a few seconds of nothing.
    fn run_quietly(&mut self) -> Result<(), Error> {
        let quiet = vec![0.0; 16_000 * 8];
        match &mut self.job {
            Job::Hear(s) => drop(s.run(&quiet, &RunOptions { timestamps: TimestampKind::None, ..Default::default() })?),
            Job::Voices(s) => drop(s.run(&quiet, &DiarizeOptions::default())?),
        }
        Ok(())
    }
}

/// One that writes and one that tells voices apart, and another one while changing over.
const OPEN_AT_ONCE: usize = 3;

impl Engine {
    fn is_open(&self, path: &Path) -> bool {
        self.open.iter().any(|o| o.path == path)
    }

    fn get(&mut self, path: &Path) -> Result<&mut Open, Error> {
        let open = match self.open.iter().position(|o| o.path == path) {
            Some(i) => self.open.remove(i),
            None => {
                if self.open.len() >= OPEN_AT_ONCE {
                    self.open.remove(0);
                }
                match self.load(path) {
                    // Those that aren't needed at the moment take up room.
                    Err(Error::Backend(_) | Error::OutOfMemory(_)) if !self.open.is_empty() => {
                        self.open.clear();
                        self.load(path)?
                    }
                    done => done?,
                }
            }
        };
        self.open.push(open);
        Ok(self.open.last_mut().expect("it was just put there"))
    }

    fn load(&self, path: &Path) -> Result<Open, Error> {
        let backend = if self.gpu { Backend::Auto } else { Backend::Cpu };
        let model = Model::load_with(path, &ModelOptions { backend, ..Default::default() })?;
        let job = if model.roles().contains(Role::Diarize) {
            let mut s = model.diarize_session_with(&DiarizeSessionOptions { n_threads: self.threads })?;
            s.set_cancel_token(&self.cancel);
            Job::Voices(s)
        } else {
            let mut s = model.session_with(&SessionOptions { n_threads: self.threads, ..Default::default() })?;
            s.set_cancel_token(&self.cancel);
            Job::Hear(s)
        };
        Ok(Open { path: path.into(), model, job })
    }

    fn answer(&mut self, ask: &Ask, sound: &[f32]) -> Result<Reply, Error> {
        match ask {
            Ask::Forget { .. } => Err(Error::InvalidArgument("nothing to do".into())),
            Ask::Look => {
                let all = transcribe_cpp::devices();
                let first = |kind| all.iter().find(|d| d.device_type == kind);
                let best = first(DeviceType::Gpu).or_else(|| first(DeviceType::Igpu)).or_else(|| first(DeviceType::Cpu));
                Ok(Reply::Chip(best.map(chip).unwrap_or_default()))
            }
            Ask::Open { model, measure } => {
                let ready = self.is_open(model);
                let open = self.get(model)?;
                if !ready {
                    // The first run prepares the graphics chip, which takes longer than anything
                    // else.
                    open.run_quietly()?;
                }
                let started = Instant::now();
                if *measure {
                    open.run_quietly()?;
                }
                let secs = measure.then(|| started.elapsed().as_secs_f32());
                Ok(Reply::Open { chip: open.model.device().map(|d| chip(&d)).unwrap_or_default(), secs })
            }
            Ask::Hear { model, language, terms, times, .. } => {
                let open = self.get(model)?;
                let can = open.model.capabilities()?;
                let language = match language.as_deref().map(|l| named(l, &can.languages)) {
                    Some(None) => return Ok(Reply::Failed { why: Why::Language, text: "the model doesn't know this language".into() }),
                    Some(known) => known,
                    None => None,
                };
                // It listens to 30 seconds at a time. When it doesn't have to say when things were
                // said, it goes on with the next 30 seconds whatever it has understood of these.
                let whisper = open.model.arch() == "whisper";
                let Job::Hear(session) = &mut open.job else { return Err(Error::ModelLoad("this model doesn't write".into())) };
                let options = RunOptions {
                    timestamps: if *times || whisper { can.max_timestamp_kind } else { TimestampKind::None },
                    language,
                    vocabulary: if open.model.supports(transcribe_cpp::Feature::Vocabulary) { terms.clone() } else { vec![] },
                    ..Default::default()
                };
                let (heard, cut_off) = match session.run(sound, &options) {
                    // What it had written until it lost the thread is worth having.
                    Err(Error::OutputRepetition { partial: Some(t), .. } | Error::OutputTruncated { partial: Some(t), .. }) => (*t, true),
                    done => (done?, false),
                };
                Ok(Reply::Heard(Text { cut_off, ..text(heard, whisper) }))
            }
            Ask::Voices { model, .. } => {
                let Job::Voices(session) = &mut self.get(model)?.job else { return Err(Error::ModelLoad("this model doesn't tell voices apart".into())) };
                let turns = session.run(sound, &DiarizeOptions::default())?;
                let turns = turns.iter().map(|t| Turn { start: secs(t.t0_ms), end: secs(t.t1_ms), voice: t.speaker_id.max(0) as u32 });
                Ok(Reply::Voices(turns.collect()))
            }
        }
    }
}

fn chip(device: &Device) -> Chip {
    // Some are padded with spaces.
    let name = device.description.split_whitespace().collect::<Vec<_>>().join(" ");
    Chip { name, strong: device.device_type == DeviceType::Gpu }
}

fn secs(ms: i64) -> f32 {
    ms as f32 / 1000.0
}

/// `joined`: the text is that of the parts, one after the other. As a whole, that of Whisper repeats
/// what it has listened to twice.
fn text(t: Transcript, joined: bool) -> Text {
    let part = |t0: i64, t1: i64, text: &str| Part { start: secs(t0), end: secs(t1), text: text.trim().into() };
    let timed = t.timestamp_kind != TimestampKind::None;
    let parts = t.segments.iter().filter(|_| timed).map(|s| part(s.t0_ms, s.t1_ms, &s.text));
    let parts: Vec<Part> = parts.filter(|p| !p.text.is_empty()).collect();
    let words = t.words.iter().map(|w| part(w.t0_ms, w.t1_ms, &w.text));
    Text {
        text: if joined && timed { Text::joined(&parts) } else { t.text.trim().into() },
        parts,
        words: words.filter(|p| !p.text.is_empty()).collect(),
        language: t.language.filter(|l| !l.is_empty()),
        cut_off: false,
    }
}

/// What a model calls a language, if it knows it.
fn named(language: &str, known: &[String]) -> Option<String> {
    let other = match language {
        "nb" => "no",
        "no" => "nb",
        "he" => "iw",
        "fil" => "tl",
        "jv" => "jw",
        l => l,
    };
    let is = |k: &&String, l: &str| k.eq_ignore_ascii_case(l) || k.split(['-', '_']).next().is_some_and(|k| k.eq_ignore_ascii_case(l));
    known.iter().find(|k| is(k, language)).or_else(|| known.iter().find(|k| is(k, other))).cloned()
}

/// 0 is up to the engine: all the fast cores there are.
fn threads(gentle: bool) -> i32 {
    if !gentle {
        return 0;
    }
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    (cores / 3).clamp(2, 6) as i32
}

/// Lets everything else on the computer go first.
fn step_back() {
    #[cfg(unix)]
    // SAFETY: takes no pointers, and may fail without any harm.
    unsafe {
        extern "C" {
            fn nice(by: i32) -> i32;
        }
        nice(10);
    }
    #[cfg(windows)]
    // SAFETY: the handle of this process itself is always valid.
    unsafe {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn SetPriorityClass(process: isize, class: u32) -> i32;
        }
        const BELOW_NORMAL: u32 = 0x4000;
        SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_model_s_name_for_a_language() {
        let known: Vec<String> = ["en", "no", "tl", "pt-BR"].map(String::from).to_vec();
        assert_eq!(named("en", &known).as_deref(), Some("en"));
        assert_eq!(named("nb", &known).as_deref(), Some("no"));
        assert_eq!(named("fil", &known).as_deref(), Some("tl"));
        assert_eq!(named("pt", &known).as_deref(), Some("pt-BR"));
        assert_eq!(named("tr", &known), None);
    }

    #[test]
    fn reads_requests_and_their_sound() {
        let (work, jobs) = mpsc::channel();
        let (cancel, wanted) = (CancelToken::new(), Mutex::new(Wanted { current: 1, forgotten: 0 }));
        let mut input = Vec::new();
        let hear = Request { id: 2, ask: Ask::Hear { model: "m".into(), samples: 2, language: None, terms: vec![], times: true } };
        input.extend(format!("{}\n", serde_json::to_string(&hear).unwrap()).bytes());
        input.extend([0, 64, 0, 192]);
        input.extend(format!("{}\n", serde_json::to_string(&Request { id: 3, ask: Ask::Forget { request: 1 } }).unwrap()).bytes());
        listen(&mut input.as_slice(), &work, &cancel, &wanted).unwrap();
        let (request, sound) = jobs.try_recv().unwrap();
        assert_eq!((request, sound), (hear, vec![0.5, -0.5]));
        assert!(jobs.try_recv().is_err() && cancel.is_cancelled());
    }
}
