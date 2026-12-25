//! Speech models that run on this computer: nothing that is said leaves it, and there is nothing
//! to sign up for.
//!
//! A program of its own runs them ([`engine`]). There are two of it when both are needed: one for
//! dictations, which nobody wants to wait for, and one for meetings, which have time. They share
//! the memory a model takes.

pub mod catalogue;
pub mod commands;
mod download;
mod engine;
#[allow(dead_code)]
mod protocol;
mod voices;

use std::{
    collections::HashMap,
    fs, io,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, OnceLock,
    },
    time::Duration,
};

use anyhow::{anyhow, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use self::{
    catalogue::{Kind, Model, MODELS, VOICES},
    engine::{Engine, Unable},
    protocol::{Chip, Why},
};
use crate::{
    audio,
    meetings::{
        speech,
        stt::{Abilities, Heard, Request},
    },
    providers::{Refused, Unreachable},
    settings::{ModelRef, Settings},
};

/// The provider that isn't one.
pub const PROVIDER: &str = "local";

/// What a speech model is chosen for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Task {
    Dictation,
    Meetings,
}

impl Task {
    pub fn of(self, settings: &mut Settings) -> &mut ModelRef {
        match self {
            Task::Dictation => &mut settings.dictation.stt,
            Task::Meetings => &mut settings.meetings.stt,
        }
    }
}

/// What happens to the models, for the rest of OpenDictate.
pub enum News {
    /// Something is different from before.
    Changed,
    /// A model can be used now, and was meant for these.
    Ready(&'static Model, Vec<Task>),
}

/// How long a model takes, on what.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Speed {
    chip: String,
    secs: f32,
}

/// A model on its way here.
struct Job {
    done: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    /// It is here and is being tried out.
    trying: bool,
    /// What it will be used for as soon as it can be.
    tasks: Vec<Task>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Perhaps some of it.
    Missing,
    Coming,
    /// All there, and being tried out.
    Trying,
    Here,
}

/// A model, for the window.
#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub id: &'static str,
    pub kind: Kind,
    pub name: &'static str,
    pub by: &'static str,
    pub licence: &'static str,
    pub languages: Vec<&'static str>,
    pub size: u64,
    pub state: State,
    /// How much of it has arrived.
    pub done: u64,
    /// What it is going to be used for.
    pub tasks: Vec<Task>,
    /// How long it takes to write down a few seconds.
    pub secs: Option<f32>,
    /// Why it couldn't be downloaded.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Overview {
    pub models: Vec<Entry>,
    /// What models run on, once that is known.
    pub chip: Option<Chip>,
}

pub struct Local {
    dir: PathBuf,
    http: reqwest::Client,
    quick: Arc<Engine>,
    patient: Arc<Engine>,
    jobs: Mutex<HashMap<&'static str, Job>>,
    problems: Mutex<HashMap<&'static str, String>>,
    speeds: Mutex<HashMap<String, Speed>>,
    chip: Mutex<Option<Chip>>,
    tell: Box<dyn Fn(News) + Send + Sync>,
}

static LOCAL: OnceLock<Arc<Local>> = OnceLock::new();

fn local() -> Result<&'static Arc<Local>> {
    LOCAL.get().ok_or_else(|| anyhow!("OpenDictate is only just starting. Try again."))
}

/// Writes down a dictation.
pub async fn dictate(model: &str, wav: &[u8], language: Option<&str>, terms: &[String]) -> Result<String> {
    local()?.dictate(model, wav, language, terms).await
}

/// Writes down a piece of a meeting: who says what, and when.
pub async fn hear(request: &Request<'_>) -> Result<Heard> {
    local()?.hear(request).await
}

pub fn abilities(model: &str) -> Abilities {
    let terms = Model::find(model).is_some_and(|m| m.terms);
    Abilities { speakers: local().is_ok_and(|l| l.is_here(VOICES)), times: true, terms }
}

/// Gets a model for dictation ready, while the user is still speaking.
pub async fn warm_up(model: &str) {
    let Ok(local) = local() else { return };
    let Ok(model) = local.usable(model, None) else { return };
    if let Err(e) = local.quick.open(local.path(model), false).await {
        log::warn!("{} could not be made ready: {e:#}", model.id);
    }
}

/// Ends what runs models, so that an update can replace it.
#[cfg(target_os = "windows")]
pub async fn close() {
    let Ok(local) = local() else { return };
    // Something long may be going on. It is ended with OpenDictate then, a moment later.
    let _ = tokio::time::timeout(Duration::from_secs(2), async { tokio::join!(local.quick.close(), local.patient.close()) }).await;
}

impl Local {
    /// Models are kept in `dir`, and run by `program`.
    fn new(dir: PathBuf, http: reqwest::Client, quick: Arc<Engine>, patient: Arc<Engine>, tell: impl Fn(News) + Send + Sync + 'static) -> Arc<Self> {
        let speeds = crate::files::read_json(&dir.join(SPEEDS)).unwrap_or_default();
        Arc::new(Self {
            dir,
            http,
            quick,
            patient,
            jobs: Mutex::default(),
            problems: Mutex::default(),
            speeds: Mutex::new(speeds),
            chip: Mutex::default(),
            tell: Box::new(tell),
        })
    }

    fn path(&self, model: &Model) -> PathBuf {
        self.dir.join(model.file)
    }

    /// Whether a model has been downloaded, all of it.
    fn is_here(&self, id: &str) -> bool {
        Model::find(id).is_some_and(|m| fs::metadata(self.path(m)).is_ok_and(|f| f.len() == m.size))
    }

    /// How much of a model has arrived.
    fn arrived(&self, model: &Model) -> u64 {
        fs::metadata(download::unfinished(&self.path(model))).map_or(0, |f| f.len().min(model.size))
    }

    /// The model with this name, if it can be used for `language`.
    fn usable(&self, id: &str, language: Option<&str>) -> Result<&'static Model> {
        let settled = |text: String| Err(Refused::until_settled(text).into());
        let Some(model) = Model::find(id).filter(|m| m.kind == Kind::Speech) else {
            return settled(format!("There is no model called '{id}' for this computer. Choose another one in the settings, under Models."));
        };
        if !self.is_here(id) {
            if let Some(job) = self.jobs.lock().get(id) {
                let percent = job.done.load(Ordering::Relaxed) * 100 / model.size;
                return Err(Unreachable::not_yet(format!("{} is still being downloaded: {percent} %.", model.name)).into());
            }
            return settled(format!("{} isn't on this computer. Download it in the settings, under Models.", model.name));
        }
        if language.is_some_and(|l| !model.knows(l)) {
            return settled(format!("{} doesn't know the language you speak. Choose another model in the settings, under Models.", model.name));
        }
        Ok(model)
    }

    async fn dictate(&self, model: &str, wav: &[u8], language: Option<&str>, terms: &[String]) -> Result<String> {
        let model = self.usable(model, language)?;
        let sound = to_i16(&samples(wav)?);
        let patience = Duration::from_secs(60 + sound.len() as u64 / RATE * 4);
        let heard = self.quick.hear(self.path(model), &sound, language, known(model, terms), false, patience).await;
        heard.map(|h| h.text).map_err(|e| plainly(model, e))
    }

    async fn hear(&self, request: &Request<'_>) -> Result<Heard> {
        let model = self.usable(request.model, request.language)?;
        let samples = samples(&request.wav)?;
        let sound = to_i16(&samples);
        // The computer may be slower than people speak.
        let patience = Duration::from_secs(180 + request.secs as u64 * 8);
        let text = self.patient.hear(self.path(model), &sound, request.language, known(model, request.terms), true, patience);
        let text = text.await.map_err(|e| plainly(model, e))?;
        let turns = match Model::find(VOICES).filter(|v| request.speakers && self.is_here(v.id)) {
            Some(voices) if !text.text.is_empty() => {
                let turns = self.patient.voices(self.path(voices), &with_hiss(sound), patience).await;
                // Better without names than not at all.
                turns.inspect_err(|e| log::warn!("voices can't be told apart: {e:#}")).unwrap_or_default()
            }
            _ => vec![],
        };
        let found: Vec<_> = speech::find(&samples).into_iter().map(|r| speech::secs(r.start)..speech::secs(r.end)).collect();
        Ok(Heard { spoken: voices::attribute(&text, &turns, &found), words: !text.words.is_empty(), language: text.language, text: text.text, cost: 0.0 })
    }

    pub fn overview(&self) -> Overview {
        let (jobs, problems, speeds, chip) = (self.jobs.lock(), self.problems.lock(), self.speeds.lock(), self.chip.lock().clone());
        let entry = |m: &'static Model| {
            let job = jobs.get(m.id);
            let state = match job {
                Some(j) if j.trying => State::Trying,
                Some(_) => State::Coming,
                None if self.is_here(m.id) => State::Here,
                None => State::Missing,
            };
            let done = match (state, job) {
                (State::Here | State::Trying, _) => m.size,
                (_, Some(j)) => j.done.load(Ordering::Relaxed),
                (_, None) => self.arrived(m),
            };
            // Measured with the graphics chip that was there at the time.
            let speed = speeds.get(m.id).filter(|s| chip.as_ref().is_none_or(|c| c.name == s.chip));
            Entry {
                id: m.id,
                kind: m.kind,
                name: m.name,
                by: m.by,
                licence: m.licence,
                languages: m.languages.split_whitespace().collect(),
                size: m.size,
                state,
                done,
                tasks: job.map(|j| j.tasks.clone()).unwrap_or_default(),
                secs: speed.filter(|_| state == State::Here).map(|s| s.secs),
                problem: problems.get(m.id).cloned(),
            }
        };
        Overview { models: MODELS.iter().map(entry).collect(), chip }
    }

    /// Finds out what models run on, which takes a moment the first time.
    pub async fn look(self: &Arc<Self>) {
        if self.chip.lock().is_some() {
            return;
        }
        match self.quick.look().await {
            Ok(chip) => {
                *self.chip.lock() = Some(chip);
                (self.tell)(News::Changed);
            }
            Err(e) => log::warn!("what models run on is unknown: {e:#}"),
        }
    }

    /// Downloads a model, if it isn't here yet, and has it used for `tasks` as soon as it can be.
    pub fn fetch(self: &Arc<Self>, id: &str, tasks: &[Task]) -> Result<()> {
        let model = Model::find(id).ok_or_else(|| anyhow!("There is no model called '{id}'."))?;
        if tasks.contains(&Task::Meetings) && model.kind == Kind::Speech {
            // Who says what is half of what a transcript is good for.
            self.fetch(VOICES, &[])?;
        }
        {
            let mut jobs = self.jobs.lock();
            // Only the last choice counts.
            for job in jobs.values_mut() {
                job.tasks.retain(|t| !tasks.contains(t));
            }
            if let Some(job) = jobs.get_mut(id) {
                job.tasks.extend(tasks);
                drop(jobs);
                (self.tell)(News::Changed);
                return Ok(());
            }
            if self.is_here(id) {
                drop(jobs);
                (self.tell)(News::Ready(model, tasks.to_vec()));
                return Ok(());
            }
            let job = Job { done: Arc::new(AtomicU64::new(self.arrived(model))), stop: Arc::default(), trying: false, tasks: tasks.to_vec() };
            jobs.insert(model.id, job);
        }
        self.problems.lock().remove(model.id);
        (self.tell)(News::Changed);
        let this = self.clone();
        tauri::async_runtime::spawn(async move { this.bring(model).await });
        Ok(())
    }

    async fn bring(self: Arc<Self>, model: &'static Model) {
        let Some((done, stop)) = self.jobs.lock().get(model.id).map(|j| (j.done.clone(), j.stop.clone())) else { return };
        let told = Mutex::new((std::time::Instant::now(), 0));
        let progress = |n: u64| {
            done.store(n, Ordering::Relaxed);
            // Often enough for something that moves, and not more often than the window can draw.
            let mut last = told.lock();
            if last.0.elapsed() > Duration::from_millis(250) && last.1 != n {
                *last = (std::time::Instant::now(), n);
                drop(last);
                (self.tell)(News::Changed);
            }
        };
        let url = model.url();
        let want = download::Wanted { url: &url, size: model.size, sha256: model.sha256 };
        log::info!("downloading {}", model.id);
        let arrived = download::fetch(&self.http, want, &self.path(model), &stop, progress).await;
        let tried = match arrived {
            Ok(true) => {
                if let Some(job) = self.jobs.lock().get_mut(model.id) {
                    job.trying = true;
                }
                (self.tell)(News::Changed);
                self.try_out(model).await.map(|()| true)
            }
            other => other,
        };
        let tasks = self.jobs.lock().remove(model.id).map(|j| j.tasks).unwrap_or_default();
        match tried {
            Ok(true) => (self.tell)(News::Ready(model, tasks)),
            Ok(false) => log::info!("the download of {} was stopped", model.id),
            Err(e) => {
                log::error!("{} can't be used: {e:#}", model.id);
                self.problems.lock().insert(model.id, format!("{e:#}"));
            }
        }
        (self.tell)(News::Changed);
    }

    /// Runs a new model once, so that the first real use doesn't have to wait for everything that
    /// only happens once, and to see how quick it is here.
    async fn try_out(&self, model: &'static Model) -> Result<()> {
        let engine = if model.kind == Kind::Voices { &self.patient } else { &self.quick };
        let (chip, secs) = engine.open(self.path(model), true).await.map_err(|e| plainly(model, e))?;
        log::info!("{} takes {:.2} s on {}", model.id, secs.unwrap_or_default(), chip.name);
        if let Some(secs) = secs.filter(|_| model.kind == Kind::Speech) {
            let mut speeds = self.speeds.lock();
            speeds.insert(model.id.into(), Speed { chip: chip.name.clone(), secs });
            if let Err(e) = crate::files::write_json(&self.dir.join(SPEEDS), &*speeds) {
                log::warn!("how quick {} is could not be noted: {e}", model.id);
            }
        }
        *self.chip.lock() = Some(chip);
        Ok(())
    }

    /// Stops a download. What has arrived stays, in case it goes on later.
    pub fn stop(&self, id: &str) {
        if let Some(job) = self.jobs.lock().get(id) {
            job.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Something else was chosen for a task in the meantime.
    pub fn forget(&self, task: Task) {
        self.jobs.lock().values_mut().for_each(|j| j.tasks.retain(|t| *t != task));
    }

    /// Deletes a model, or what has arrived of it.
    pub async fn delete(&self, id: &str) -> Result<()> {
        let model = Model::find(id).ok_or_else(|| anyhow!("There is no model called '{id}'."))?;
        self.stop(id);
        // The download notices with the next bytes that arrive.
        for _ in 0..600 {
            if !self.jobs.lock().contains_key(id) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // Whoever has the file open keeps it alive, and on Windows it can't even be deleted.
        self.quick.close().await;
        self.patient.close().await;
        self.problems.lock().remove(model.id);
        let path = self.path(model);
        for path in [download::unfinished(&path), path] {
            match fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        (self.tell)(News::Changed);
        Ok(())
    }

    /// Goes on with the models that are needed and weren't here completely when OpenDictate was
    /// closed.
    pub fn resume(self: &Arc<Self>, settings: &Settings) {
        let used = |m: &ModelRef| (m.provider == PROVIDER).then(|| Model::find(&m.model)).flatten();
        let speech = [used(&settings.dictation.stt), used(&settings.meetings.stt)];
        let voices = speech[1].and(Model::find(VOICES));
        for model in speech.into_iter().chain([voices]).flatten() {
            if !self.is_here(model.id) && self.arrived(model) > 0 {
                let _ = self.fetch(model.id, &[]);
            }
        }
    }
}

/// The models in `dir` and the real engine, for a rehearsal (see `meetings/rehearsal.rs`).
#[cfg(test)]
pub fn rehearse(dir: PathBuf) {
    let engine = std::env::current_exe().unwrap().parent().unwrap().with_file_name(format!("opendictate-engine{}", std::env::consts::EXE_SUFFIX));
    let start = |gentle| Engine::new(engine.clone(), vec![], gentle);
    let _ = LOCAL.set(Local::new(dir, crate::providers::client(), start(false), start(true), |_| {}));
}

const RATE: u64 = audio::TARGET_RATE as u64;
/// How long the models took here, next to them.
const SPEEDS: &str = "speeds.json";

fn known<'a>(model: &Model, terms: &'a [String]) -> &'a [String] {
    if model.terms { terms } else { &[] }
}

fn samples(wav: &[u8]) -> Result<Vec<f32>> {
    let sound = audio::decode_wav(wav)?;
    Ok(audio::resample_to_16k(&sound.samples, sound.sample_rate))
}

fn to_i16(samples: &[f32]) -> Vec<i16> {
    samples.iter().map(|s| (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16).collect()
}

/// Adds a hiss too faint to hear. In perfect silence, which no room has but a call does between
/// two sentences, the model that tells voices apart takes everybody for the same person.
fn with_hiss(mut sound: Vec<i16>) -> Vec<i16> {
    let mut seed = 1u32;
    for s in &mut sound {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *s = s.saturating_add((seed >> 16) as i16 / 400);
    }
    sound
}

/// What the engine says, in words that help.
fn plainly(model: &Model, e: anyhow::Error) -> anyhow::Error {
    let Some(unable) = e.downcast_ref::<Unable>() else { return e };
    log::warn!("{}: {unable} ({:?})", model.id, unable.why);
    let name = model.name;
    let text = match unable.why {
        Why::Model => format!("{name} can't be opened. Delete it in the settings, under Models, and download it again."),
        Why::Language => format!("{name} doesn't know the language you speak. Choose another model in the settings, under Models."),
        Why::Memory => format!("There isn't enough memory for {name}. Choose a smaller model in the settings, under Models."),
        Why::Forgotten | Why::Other => return anyhow!("{name} couldn't write this down: {unable}"),
    };
    Refused::until_settled(text).into()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;
    use crate::providers::offline;

    /// The models that became ready, and for what.
    type Ready = Arc<Mutex<Vec<(&'static str, Vec<Task>)>>>;

    /// A place with these models, all of them empty, and what happens there.
    fn place(models: &[&str], kind: &str) -> (Arc<Local>, Ready) {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("od-local-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&dir).unwrap();
        for id in models {
            let m = Model::find(id).unwrap();
            // As long as the real one, without taking up any room.
            fs::File::create(dir.join(m.file)).unwrap().set_len(m.size).unwrap();
        }
        let ready = Arc::new(Mutex::new(vec![]));
        let news = ready.clone();
        let tell = move |n| {
            if let News::Ready(m, tasks) = n {
                news.lock().push((m.id, tasks));
            }
        };
        let engine = engine::tests::pretend(kind);
        (Local::new(dir, crate::providers::client(), engine.clone(), engine, tell), ready)
    }

    fn done(local: &Local) {
        fs::remove_dir_all(&local.dir).unwrap();
    }

    fn wav() -> Vec<u8> {
        audio::encode_wav(&[0.0, 0.9, -0.9, 0.0], audio::TARGET_RATE).unwrap()
    }

    const TURBO: &str = "whisper-large-v3-turbo";

    #[tokio::test]
    async fn writes_down_a_dictation() {
        let (local, _) = place(&[TURBO, "cohere-transcribe-2-nano"], "fine");
        let terms = ["Ada".to_string()];
        let text = local.dictate(TURBO, &wav(), Some("tr"), &terms).await.unwrap();
        assert!(text.ends_with(r#"2 Some("tr") ["Ada"] 0"#), "{text}");
        // This one can't listen for anything in particular.
        let text = local.dictate("cohere-transcribe-2-nano", &wav(), None, &terms).await.unwrap();
        assert!(text.ends_with("2 None [] 0"), "{text}");
        done(&local);
    }

    #[tokio::test]
    async fn tells_voices_apart_when_it_can() {
        let (local, _) = place(&[TURBO, VOICES], "fine");
        let request = Request { model: TURBO, wav: Arc::new(wav()), secs: 1.0, language: None, terms: &[], speakers: true };
        let heard = local.hear(&request).await.unwrap();
        assert_eq!(heard.spoken[0].voice.as_deref(), Some("1"));
        let heard = local.hear(&Request { speakers: false, ..request }).await.unwrap();
        assert_eq!((heard.spoken.len(), heard.spoken[0].voice.as_deref()), (1, None));
        done(&local);
    }

    #[test]
    fn hisses_faintly() {
        let hiss = with_hiss(vec![0; 16_000]);
        let loud = (hiss.iter().map(|s| f32::from(*s).powi(2)).sum::<f32>() / 16_000.0).sqrt();
        assert!((40.0..55.0).contains(&loud), "{loud}");
        assert_eq!(with_hiss(vec![i16::MAX; 100]).iter().max(), Some(&i16::MAX));
    }

    #[tokio::test]
    async fn says_what_is_missing() {
        let (local, _) = place(&["parakeet-ultra"], "fine");
        let error = |e: anyhow::Error| (e.downcast_ref::<Refused>().is_some_and(Refused::needs_settings), offline(&e), e.to_string());
        let (settings, _, text) = error(local.dictate(TURBO, &wav(), None, &[]).await.unwrap_err());
        assert!(settings && text.contains("isn't on this computer"), "{text}");
        let (settings, _, text) = error(local.dictate("parakeet-ultra", &wav(), Some("tr"), &[]).await.unwrap_err());
        assert!(settings && text.contains("doesn't know the language"), "{text}");
        // On its way: worth waiting for.
        let job = Job { done: Arc::new(AtomicU64::new(Model::find(TURBO).unwrap().size / 2)), stop: Arc::default(), trying: false, tasks: vec![] };
        local.jobs.lock().insert(TURBO, job);
        let (settings, waits, text) = error(local.dictate(TURBO, &wav(), None, &[]).await.unwrap_err());
        assert!(!settings && waits && text.contains("50 %"), "{text}");
        done(&local);
    }

    #[tokio::test]
    async fn uses_what_is_here_at_once() {
        let (local, ready) = place(&[TURBO, VOICES], "fine");
        local.fetch(TURBO, &[Task::Dictation, Task::Meetings]).unwrap();
        assert_eq!(*ready.lock(), [(VOICES, vec![]), (TURBO, vec![Task::Dictation, Task::Meetings])]);
        assert!(local.fetch("whisper-9000", &[]).is_err());
        done(&local);
    }

    #[tokio::test]
    async fn only_the_last_choice_counts() {
        let (local, ready) = place(&[TURBO, VOICES], "fine");
        let job = Job { done: Arc::default(), stop: Arc::default(), trying: false, tasks: vec![Task::Dictation, Task::Meetings] };
        local.jobs.lock().insert("whisper-small", job);
        local.fetch(TURBO, &[Task::Dictation]).unwrap();
        assert_eq!(local.jobs.lock()["whisper-small"].tasks, [Task::Meetings]);
        assert_eq!(*ready.lock(), [(TURBO, vec![Task::Dictation])]);
        local.forget(Task::Meetings);
        assert!(local.jobs.lock()["whisper-small"].tasks.is_empty());
        done(&local);
    }

    #[tokio::test]
    async fn notes_how_quick_a_model_is() {
        let (local, _) = place(&[TURBO], "fine");
        local.try_out(Model::find(TURBO).unwrap()).await.unwrap();
        let entry = |l: &Local| l.overview().models.into_iter().find(|m| m.id == TURBO).unwrap();
        assert_eq!((entry(&local).state, entry(&local).secs), (State::Here, Some(0.5)));
        assert_eq!(local.overview().chip.map(|c| c.name).as_deref(), Some("a stand-in"));
        // Also the next time, unless it runs on something else by then.
        let engine = engine::tests::pretend("fine");
        let next = Local::new(local.dir.clone(), crate::providers::client(), engine.clone(), engine, |_| {});
        assert_eq!(entry(&next).secs, Some(0.5));
        *next.chip.lock() = Some(Chip::default());
        assert_eq!(entry(&next).secs, None);
        done(&local);
    }

    #[tokio::test]
    async fn deletes_a_model() {
        let (local, _) = place(&[TURBO], "fine");
        fs::write(download::unfinished(&local.path(Model::find("whisper-small").unwrap())), b"some of it").unwrap();
        let state = |id: &str| local.overview().models.into_iter().find(|m| m.id == id).map(|m| (m.state, m.done)).unwrap();
        assert_eq!(state("whisper-small"), (State::Missing, 10));
        assert_eq!(state(TURBO).0, State::Here);
        local.delete(TURBO).await.unwrap();
        local.delete("whisper-small").await.unwrap();
        assert_eq!((state(TURBO), state("whisper-small")), ((State::Missing, 0), (State::Missing, 0)));
        done(&local);
    }
}
