//! The program that runs speech models (`src/bin/opendictate-engine.rs`): started when there is
//! something for it to do, and ended when there hasn't been for a while.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use anyhow::{anyhow, bail, Context, Result};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
    sync::{mpsc, Mutex},
};

use super::protocol::{Answer, Ask, Chip, Reply, Request, Text, Turn, Why, GENTLE, MARK, NO_GPU};

/// How long a model stays in memory after it was used. Getting it ready again takes a second or
/// two, which begins with the next recording.
const REST: Duration = Duration::from_secs(20 * 60);

pub struct Engine {
    program: PathBuf,
    /// Arguments that come before all others.
    first: Vec<String>,
    gentle: bool,
    running: Mutex<Option<Running>>,
    /// The files it may have open.
    models: parking_lot::Mutex<Vec<PathBuf>>,
    chip: parking_lot::Mutex<Trust>,
    /// Counts the requests, to know whether there have been any since.
    asked: AtomicU64,
    rest: Duration,
}

/// Whether models run on the graphics chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trust {
    Full,
    /// It has let us down. After a rest it gets another chance.
    NotNow,
    /// It hung, and nobody should have to wait for that twice.
    Never,
}

struct Running {
    /// Ends when this is dropped.
    child: Child,
    to: mpsc::UnboundedSender<Vec<u8>>,
    from: mpsc::UnboundedReceiver<Answer>,
    next: u64,
}

/// There is no answer.
#[derive(Debug, PartialEq, Eq)]
enum Lost {
    Died,
    TooSlow,
    /// It doesn't work on the graphics chip.
    Chip(String),
}

/// The model refused, and trying again won't help.
#[derive(Debug)]
pub struct Unable {
    pub why: Why,
    pub text: String,
}

impl std::fmt::Display for Unable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Unable {}

impl Engine {
    /// `gentle` lets everything else on the computer go first.
    pub fn new(program: PathBuf, first: Vec<String>, gentle: bool) -> Arc<Self> {
        Arc::new(Self {
            program,
            first,
            gentle,
            running: Mutex::new(None),
            models: parking_lot::Mutex::default(),
            chip: parking_lot::Mutex::new(Trust::Full),
            asked: AtomicU64::new(0),
            rest: REST,
        })
    }

    /// What there is to run models on.
    pub async fn look(self: &Arc<Self>) -> Result<Chip> {
        match self.ask(Ask::Look, &[], Duration::from_secs(60)).await? {
            Reply::Chip(chip) => Ok(chip),
            other => unexpected(&other),
        }
    }

    /// Gets a model ready. Says what it runs on and, if that is wanted, how long it takes to
    /// write down a few seconds.
    pub async fn open(self: &Arc<Self>, model: PathBuf, measure: bool) -> Result<(Chip, Option<f32>)> {
        match self.ask(Ask::Open { model, measure }, &[], Duration::from_secs(240)).await? {
            Reply::Open { chip, secs } => Ok((chip, secs)),
            other => unexpected(&other),
        }
    }

    pub async fn hear(self: &Arc<Self>, model: PathBuf, sound: &[i16], language: Option<&str>, terms: &[String], times: bool, patience: Duration) -> Result<Text> {
        let ask = Ask::Hear { model, samples: sound.len(), language: language.map(str::to_string), terms: terms.to_vec(), times };
        match self.ask(ask, sound, patience).await? {
            Reply::Heard(text) => Ok(text),
            other => unexpected(&other),
        }
    }

    pub async fn voices(self: &Arc<Self>, model: PathBuf, sound: &[i16], patience: Duration) -> Result<Vec<Turn>> {
        match self.ask(Ask::Voices { model, samples: sound.len() }, sound, patience).await? {
            Reply::Voices(turns) => Ok(turns),
            other => unexpected(&other),
        }
    }

    /// Has it close the file of a model that is to be deleted. On Windows that is only possible
    /// when it is really gone.
    pub async fn let_go(&self, model: &Path) {
        let open = self.models.lock().iter().any(|m| m == model);
        if open {
            self.close().await;
        }
    }

    /// Ends it once it is done with what it is doing.
    pub async fn close(&self) {
        let Some(mut running) = self.running.lock().await.take() else { return };
        if tokio::time::timeout(Duration::from_secs(5), running.child.kill()).await.is_err() {
            log::warn!("the engine doesn't end");
        }
    }

    /// One request at a time. Whoever stops waiting for the answer also stops the work.
    async fn ask(self: &Arc<Self>, ask: Ask, sound: &[i16], patience: Duration) -> Result<Reply> {
        let mut place = self.running.lock().await;
        let _rest = Rest { engine: self, turn: self.asked.fetch_add(1, Ordering::Relaxed) + 1 };
        let mut again = true;
        let reply = loop {
            let gpu = *self.chip.lock() == Trust::Full;
            let running = match place.as_mut() {
                Some(r) => r,
                None => place.insert(self.start(gpu)?),
            };
            self.note(ask.model());
            let lost = match running.ask(&ask, sound, patience).await {
                Ok(Reply::Failed { why: Why::Chip, text }) => Lost::Chip(text),
                Ok(reply) => break reply,
                Err(lost) => lost,
            };
            *place = None;
            match lost {
                // Something that has nothing to do with it may have ended it.
                Lost::Died if again => {
                    again = false;
                    log::warn!("the engine died, and is started again");
                }
                Lost::Died | Lost::Chip(_) if gpu => {
                    log::warn!("the engine doesn't work on the graphics chip ({lost:?}), and does without for now");
                    *self.chip.lock() = Trust::NotNow;
                }
                Lost::TooSlow => {
                    if gpu {
                        log::warn!("the engine hung on the graphics chip, and does without from now on");
                        *self.chip.lock() = Trust::Never;
                    }
                    bail!("The model on this computer took too long. Choose a smaller one.")
                }
                _ => bail!("The model on this computer stopped working. Try again, or choose another one."),
            }
        };
        match reply {
            Reply::Failed { why, text } => Err(Unable { why, text }.into()),
            reply => Ok(reply),
        }
    }

    /// Remembers what it opens.
    fn note(&self, model: Option<&PathBuf>) {
        let mut models = self.models.lock();
        if let Some(new) = model.filter(|m| !models.contains(m)) {
            models.push(new.clone());
        }
    }

    fn start(&self, gpu: bool) -> Result<Running> {
        self.models.lock().clear();
        // It has its own libraries, and wants the drivers of the computer.
        let mut command = Command::from(crate::outside::command(&self.program));
        command.args(&self.first);
        if !gpu {
            command.arg(NO_GPU);
        }
        if self.gentle {
            command.arg(GENTLE);
        }
        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        let mut child = command.spawn().with_context(|| format!("{} can't be started", self.program.display())).map_err(|e| {
            log::error!("{e:#}");
            anyhow!("The part of OpenDictate that runs models on this computer is missing. Install OpenDictate again.")
        })?;
        let (Some(mut stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
            bail!("the engine has no pipes");
        };
        let (to, mut outbox) = mpsc::unbounded_channel::<Vec<u8>>();
        tokio::spawn(async move {
            while let Some(bytes) = outbox.recv().await {
                if stdin.write_all(&bytes).await.and(stdin.flush().await).is_err() {
                    return;
                }
            }
        });
        let (inbox, from) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let Some(line) = line.strip_prefix(MARK) else { continue };
                match serde_json::from_str(line) {
                    Ok(answer) => drop(inbox.send(answer)),
                    Err(e) => log::error!("the engine can't be understood: {e}"),
                }
            }
        });
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                log::debug!("engine: {line}");
            }
        });
        Ok(Running { child, to, from, next: 0 })
    }
}

/// Frees the memory if nothing else is asked for a while, also when nobody waited for the answer
/// in the end.
struct Rest<'a> {
    engine: &'a Arc<Engine>,
    turn: u64,
}

impl Drop for Rest<'_> {
    fn drop(&mut self) {
        let (this, turn, rest) = (Arc::downgrade(self.engine), self.turn, self.engine.rest);
        // When OpenDictate ends, the engine does so as well.
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        runtime.spawn(async move {
            tokio::time::sleep(rest).await;
            let Some(this) = this.upgrade() else { return };
            let mut place = this.running.lock().await;
            if this.asked.load(Ordering::Relaxed) == turn && place.take().is_some() {
                log::info!("the engine rests");
                let mut chip = this.chip.lock();
                if *chip == Trust::NotNow {
                    *chip = Trust::Full;
                }
            }
        });
    }
}

fn unexpected<T>(reply: &Reply) -> Result<T> {
    log::error!("the engine answered something else: {reply:?}");
    bail!("The model on this computer gave no answer.")
}

impl Running {
    async fn ask(&mut self, ask: &Ask, sound: &[i16], patience: Duration) -> Result<Reply, Lost> {
        self.next += 1;
        let id = self.next;
        let mut message = line(id, ask);
        message.extend(sound.iter().flat_map(|s| s.to_le_bytes()));
        let mut waiting = Waiting { to: &self.to, id: Some(id) };
        self.to.send(message).map_err(|_| Lost::Died)?;
        let answer = async {
            loop {
                match self.from.recv().await {
                    None => return Err(Lost::Died),
                    Some(answer) if answer.id == id => return Ok(answer.reply),
                    // Something nobody waited for any more.
                    Some(_) => {}
                }
            }
        };
        let reply = tokio::select! {
            biased;
            reply = answer => reply,
            () = awake(patience, Duration::from_secs(1)) => Err(Lost::TooSlow),
        };
        waiting.id = None;
        reply
    }
}

/// Waits until the computer has been awake for that long. On Windows clocks go on while it sleeps,
/// but in all that time no more than one of these steps ends.
async fn awake(mut time: Duration, step: Duration) {
    while !time.is_zero() {
        let step = step.min(time);
        tokio::time::sleep(step).await;
        time -= step;
    }
}

fn line(id: u64, ask: &Ask) -> Vec<u8> {
    let mut line = serde_json::to_vec(&Request { id, ask: ask.clone() }).unwrap_or_default();
    line.push(b'\n');
    line
}

/// Tells the engine when nobody waits for an answer any more.
struct Waiting<'a> {
    to: &'a mpsc::UnboundedSender<Vec<u8>>,
    id: Option<u64>,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if let Some(request) = self.id {
            let _ = self.to.send(line(request, &Ask::Forget { request }));
        }
    }
}

#[cfg(test)]
pub mod tests {
    use std::io::{BufRead, Read, Write};

    use super::*;
    use crate::local::protocol::Part;

    /// This test program itself, as the engine: see [`stand_in`].
    pub fn pretend(kind: &str) -> Arc<Engine> {
        let test = "local::engine::tests::stand_in";
        std::env::set_var("OD_STAND_IN", "1");
        Engine::new(std::env::current_exe().unwrap(), [test, "--exact", "--ignored", "--nocapture", "--", kind].map(String::from).to_vec(), false)
    }

    /// Not a test, but what the engine does, without a model.
    #[test]
    #[ignore = "started by other tests"]
    fn stand_in() {
        if std::env::var_os("OD_STAND_IN").is_none() {
            return;
        }
        let args: Vec<String> = std::env::args().collect();
        let has = |a: &str| args.iter().any(|x| x == a);
        // It dies once, and notes that in this file.
        let unlucky = args.iter().find_map(|a| a.strip_prefix("unlucky:")).map(Path::new);
        // It hears this, one after the other, whatever the sound is.
        let mut hears = args.iter().find_map(|a| a.strip_prefix("hears:")).map(|a| serde_json::from_str::<Vec<Text>>(a).unwrap().into_iter());
        let mut input = std::io::stdin().lock();
        let mut forgotten = 0;
        let mut line = String::new();
        while input.read_line(&mut line).unwrap() > 0 {
            let request: Request = serde_json::from_str(&line).unwrap();
            line.clear();
            let mut sound = vec![0; request.ask.samples() * 2];
            input.read_exact(&mut sound).unwrap();
            let loud = sound.chunks_exact(2).filter(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs() > 1000).count();
            let reply = match request.ask {
                Ask::Forget { request } => {
                    forgotten = request;
                    continue;
                }
                _ if has("fragile") && !has(NO_GPU) => std::process::exit(1),
                Ask::Hear { .. } if has("full") && !has(NO_GPU) => Reply::Failed { why: Why::Chip, text: "no room".into() },
                _ if unlucky.is_some_and(|mark| !mark.exists()) => {
                    std::fs::write(unlucky.unwrap(), "once").unwrap();
                    std::process::exit(1)
                }
                _ if has("broken") => std::process::exit(1),
                Ask::Hear { language, .. } if language.as_deref() == Some("slow") => continue,
                Ask::Hear { .. } if hears.is_some() => match hears.as_mut().and_then(Iterator::next) {
                    Some(text) => Reply::Heard(text),
                    None => Reply::Failed { why: Why::Other, text: "nothing is left".into() },
                },
                Ask::Look => Reply::Chip(Chip { name: "a stand-in".into(), strong: true }),
                Ask::Open { measure, .. } => Reply::Open { chip: Chip { name: "a stand-in".into(), strong: true }, secs: measure.then_some(0.5) },
                Ask::Hear { model, language, terms, .. } => {
                    let text = format!("{} {loud} {language:?} {terms:?} {forgotten}", model.display());
                    Reply::Heard(Text { parts: vec![Part { start: 0.0, end: 1.0, text: text.clone() }], text, ..Default::default() })
                }
                Ask::Voices { .. } => Reply::Voices(vec![Turn { start: 0.0, end: 1.0, voice: 1 }]),
            };
            println!("something else a library has to say");
            println!("{MARK}{}", serde_json::to_string(&Answer { id: request.id, reply }).unwrap());
            std::io::stdout().flush().unwrap();
        }
    }

    const PATIENCE: Duration = crate::testing::PATIENCE;

    #[tokio::test]
    async fn sends_sound_and_gets_text() {
        let engine = pretend("fine");
        let (chip, secs) = engine.open("m".into(), true).await.unwrap();
        assert_eq!((chip, secs), (engine.look().await.unwrap(), Some(0.5)));
        let heard = engine.hear("m".into(), &[0, 5000, -5000], Some("tr"), &["Ada".into()], true, PATIENCE).await.unwrap();
        assert_eq!(heard.text, r#"m 2 Some("tr") ["Ada"] 0"#);
        assert_eq!(engine.voices("v".into(), &[0; 10], PATIENCE).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn goes_on_after_nobody_waited() {
        let engine = pretend("fine");
        engine.open("m".into(), false).await.unwrap();
        let slow = tokio::time::timeout(Duration::from_millis(50), engine.hear("m".into(), &[1; 100], Some("slow"), &[], true, PATIENCE)).await;
        assert!(slow.is_err());
        // It has been told, and does what comes next.
        let heard = engine.hear("m".into(), &[], None, &[], true, PATIENCE).await.unwrap();
        assert!(heard.text.ends_with("[] 2"), "{}", heard.text);
        assert_eq!(*engine.chip.lock(), Trust::Full);
    }

    #[tokio::test]
    async fn does_without_the_graphics_chip_when_it_must() {
        let engine = pretend("fragile");
        let heard = engine.hear("m".into(), &[], None, &[], true, PATIENCE).await.unwrap();
        assert!(heard.text.starts_with("m 0"), "{}", heard.text);
        assert_eq!(*engine.chip.lock(), Trust::NotNow);
        // It says so itself when there isn't enough room.
        let engine = pretend("full");
        assert!(engine.hear("m".into(), &[], None, &[], true, PATIENCE).await.unwrap().text.starts_with("m 0"));
        assert_eq!(*engine.chip.lock(), Trust::NotNow);
        let error = pretend("broken").hear("m".into(), &[], None, &[], true, PATIENCE).await.unwrap_err();
        assert!(error.to_string().contains("stopped working"), "{error}");
    }

    #[tokio::test]
    async fn is_started_again_when_something_ended_it() {
        let mark = std::env::temp_dir().join(format!("od-unlucky-{}", std::process::id()));
        let _ = std::fs::remove_file(&mark);
        let engine = pretend(&format!("unlucky:{}", mark.display()));
        let heard = engine.hear("m".into(), &[], None, &[], true, PATIENCE).await.unwrap();
        assert!(heard.text.starts_with("m 0"), "{}", heard.text);
        // That was no fault of the graphics chip.
        assert!(mark.exists() && *engine.chip.lock() == Trust::Full);
        std::fs::remove_file(&mark).unwrap();
    }

    #[tokio::test]
    async fn rests_when_there_is_nothing_to_do() {
        let resting = |kind| {
            let mut engine = Arc::into_inner(pretend(kind)).unwrap();
            engine.rest = Duration::from_millis(200);
            Arc::new(engine)
        };
        let rested = |engine: Arc<Engine>| async move {
            tokio::time::timeout(PATIENCE, async {
                while engine.running.lock().await.is_some() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            engine
        };
        // Also when nobody waited for the answer in the end.
        let engine = resting("fine");
        engine.open("m".into(), false).await.unwrap();
        let slow = tokio::time::timeout(Duration::from_millis(20), engine.hear("m".into(), &[], Some("slow"), &[], true, PATIENCE)).await;
        assert!(slow.is_err() && engine.running.lock().await.is_some());
        rested(engine).await;
        // Afterwards the graphics chip gets another chance.
        let engine = resting("full");
        engine.hear("m".into(), &[], None, &[], true, PATIENCE).await.unwrap();
        assert_eq!(*rested(engine).await.chip.lock(), Trust::Full);
    }

    #[tokio::test]
    async fn is_gone_when_it_is_closed() {
        let engine = pretend("fine");
        engine.open("m".into(), false).await.unwrap();
        // It has nothing to do with this one.
        engine.let_go(Path::new("n")).await;
        assert!(engine.running.lock().await.is_some());
        engine.let_go(Path::new("m")).await;
        assert!(engine.running.lock().await.is_none());
        // It is started again when there is something to do.
        assert!(engine.look().await.is_ok());
    }

    #[tokio::test]
    async fn gives_up_when_it_takes_too_long() {
        let engine = pretend("fine");
        engine.open("m".into(), false).await.unwrap();
        let error = engine.hear("m".into(), &[], Some("slow"), &[], true, Duration::from_millis(50)).await.unwrap_err();
        assert!(error.to_string().contains("too long"), "{error}");
        assert!(engine.running.lock().await.is_none());
        assert_eq!(*engine.chip.lock(), Trust::Never);
    }

    #[tokio::test]
    async fn is_patient_while_the_computer_sleeps() {
        let waiting = tokio::spawn(awake(Duration::from_millis(400), Duration::from_millis(20)));
        tokio::time::sleep(Duration::from_millis(1)).await;
        // Nothing else happens in here meanwhile, either.
        std::thread::sleep(Duration::from_millis(500));
        tokio::time::sleep(Duration::from_millis(5)).await;
        assert!(!waiting.is_finished());
        tokio::time::timeout(PATIENCE, waiting).await.unwrap().unwrap();
    }

    /// The real one, with a real model, for example the one in a finished package:
    ///
    /// ```sh
    /// OD_ENGINE=target/debug/opendictate-engine OD_MODEL=whisper-tiny.gguf OD_WAV=jfk.wav \
    ///   cargo test --lib hears_real_speech -- --ignored --nocapture
    /// ```
    #[tokio::test]
    #[ignore = "needs a model"]
    async fn hears_real_speech() {
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} has to be set"));
        let wav = crate::audio::decode_wav(&std::fs::read(var("OD_WAV")).unwrap()).unwrap();
        let sound: Vec<i16> = wav.samples.iter().map(|s| (s * 32_767.0) as i16).collect();
        let engine = Engine::new(var("OD_ENGINE").into(), vec![], true);
        println!("best chip: {:?}", engine.look().await.unwrap());
        println!("ready: {:?}", engine.open(var("OD_MODEL").into(), true).await.unwrap());
        let heard = engine.hear(var("OD_MODEL").into(), &sound, Some("en"), &["Ada".into()], true, PATIENCE).await.unwrap();
        println!("{heard:?}");
        println!("on the graphics chip, if there is one: {:?}", engine.chip.lock());
        assert!(heard.text.to_lowercase().contains("ask not what your country can do for you"), "{}", heard.text);
        assert!(heard.parts.last().is_some_and(|p| p.end > 8.0));
        // When OpenDictate is gone the engine goes too, and that is no crash.
        let Running { mut child, to, .. } = engine.running.lock().await.take().unwrap();
        drop(to);
        let status = tokio::time::timeout(PATIENCE, child.wait()).await.unwrap().unwrap();
        assert!(status.success(), "{status}");
    }

    #[tokio::test]
    async fn says_so_when_it_is_missing() {
        let error = Engine::new("/nowhere/opendictate-engine".into(), vec![], false).look().await.unwrap_err();
        assert!(error.to_string().contains("Install OpenDictate again"), "{error}");
    }
}
