//! Speech models that run on this computer: nothing that is said leaves it, and there is nothing
//! to sign up for.
//!
//! A program of its own runs them ([`engine`]). There are two of it when both are needed: one for
//! dictations, which nobody wants to wait for, and one for meetings, which have time. They share
//! the memory a model takes.

mod again;
pub mod catalogue;
pub mod commands;
mod download;
mod engine;
#[allow(dead_code)]
pub mod protocol;
mod voices;

use std::{
    collections::HashMap,
    fs, io,
    ops::Range,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, OnceLock,
    },
    time::{Duration, Instant},
};

use anyhow::{anyhow, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use self::{
    catalogue::{Kind, Model, MODELS, VOICES},
    download::GivenUp,
    engine::{Engine, Unable},
    protocol::{Chip, Text, Why},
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
/// The model that tells voices apart knows eight at a time. So many of them may be old ones: there
/// has to be room for somebody new.
pub const PEOPLE: usize = 6;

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
}

/// A model that is wanted, until it is here. This outlasts OpenDictate.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Wish {
    /// What it will be used for as soon as it can be.
    tasks: Vec<Task>,
    /// The user has stopped the download, or it can't be finished. It doesn't go on by itself.
    stopped: bool,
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
    wishes: Mutex<HashMap<String, Wish>>,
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

/// The rough text of a few seconds, for somebody who is still speaking. Nothing is listened to twice, and whoever stops
/// waiting for it stops it.
pub async fn glance(model: &str, samples: &[f32], language: Option<&str>, terms: &[String]) -> Result<String> {
    let local = local()?;
    let model = local.usable(model, language)?;
    let terms = if model.terms { terms } else { &[] };
    let sound = to_i16(samples);
    // Whoever only reads along gives up early. Whether something is wrong with the engine is for the real text to find out.
    let text = tokio::time::timeout(Duration::from_secs(20), local.quick.hear(local.path(model), &sound, language, terms, false, Duration::from_secs(120)));
    let text = text.await.map_err(|_| anyhow!("{} can’t keep up", model.id))?;
    Ok(text.map_err(|e| plainly(model, e))?.text)
}

/// The model that can keep up with somebody who speaks: `own`, the one that writes dictations, if it is quick enough.
/// Otherwise another one that is here.
pub fn quickest(own: Option<&str>, language: Option<&str>) -> Option<String> {
    /// Seconds it may take for eight seconds of sound.
    const ENOUGH: f32 = 1.4;
    let local = local().ok()?;
    let all = local.overview().models;
    let secs = |id: &str| all.iter().find(|m| m.id == id && m.state == State::Here).map(|m| m.secs);
    if let Some(own) = own {
        // It is open anyway. Where nobody has measured it, trying it tells.
        return secs(own).filter(|s| s.is_none_or(|s| s <= ENOUGH)).map(|_| own.into());
    }
    let mut fits: Vec<(f32, &str)> = all
        .iter()
        .filter(|m| m.kind == Kind::Speech && m.state == State::Here && local.usable(m.id, language).is_ok())
        .filter_map(|m| Some((m.secs.filter(|s| *s <= ENOUGH)?, m.id)))
        .collect();
    // A better one is worth a moment.
    fits.sort_by(|a, b| (a.0 > 0.7).cmp(&(b.0 > 0.7)).then(b.0.total_cmp(&a.0)));
    fits.first().map(|(_, id)| id.to_string())
}

/// Gets a model for dictation ready, while the user is still speaking.
pub async fn warm_up(model: &str) {
    let Ok(local) = local() else { return };
    let Ok(model) = local.usable(model, None) else { return };
    if let Err(e) = local.quick.open(local.path(model), false).await {
        log::warn!("{} could not be made ready: {e:#}", model.id);
    }
}

/// A model is being downloaded or tried out.
pub fn at_work() -> bool {
    LOCAL.get().is_some_and(|local| !local.jobs.lock().is_empty())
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
        let wishes = crate::files::read_json(&dir.join(WISHES)).unwrap_or_default();
        Arc::new(Self {
            dir,
            http,
            quick,
            patient,
            jobs: Mutex::default(),
            wishes: Mutex::new(wishes),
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
            return settled(format!("There is no model called '{id}' for this computer. Choose another one in OpenDictate."));
        };
        if !self.is_here(id) {
            if let Some(job) = self.jobs.lock().get(id) {
                let percent = job.done.load(Ordering::Relaxed) * 100 / model.size;
                return Err(Unreachable::not_yet(format!("{} is still being downloaded: {percent} %.", model.name)).into());
            }
            return settled(format!("{} isn’t on this computer. Download it where you choose the model.", model.name));
        }
        if language.is_some_and(|l| !model.knows(l)) {
            return settled(format!("{} doesn’t know the language you speak. Choose another model in OpenDictate.", model.name));
        }
        Ok(model)
    }

    async fn dictate(&self, model: &str, wav: &[u8], language: Option<&str>, terms: &[String]) -> Result<String> {
        let model = self.usable(model, language)?;
        let samples = samples(wav)?;
        let patience = Duration::from_secs(60 + samples.len() as u64 / RATE * 4);
        let how = How { language, terms, times: false, patience };
        Ok(self.listen(&self.quick, model, &samples, how).await?.text)
    }

    /// Has a model write down `samples`. Now and then models lose the thread, or pass over
    /// something that was said: that is listened to again, on its own.
    async fn listen(&self, engine: &Arc<Engine>, model: &Model, samples: &[f32], how: How<'_>) -> Result<Text> {
        /// Seconds. What is shorter isn't cut in two any more.
        const SHORT: f32 = 16.0;
        let hear = |r: Range<usize>, quiet: f32, patience: Duration| {
            let around = vec![0; speech::samples(quiet)];
            let sound = [&around, to_i16(&samples[r]).as_slice(), &around].concat();
            async move {
                let terms = if model.terms { how.terms } else { &[] };
                engine.hear(self.path(model), &sound, how.language, terms, how.times, patience).await.map_err(|e| plainly(model, e))
            }
        };
        let started = Instant::now();
        let mut text = Text::default();
        let mut ahead: Vec<Range<usize>> = std::iter::once(0..samples.len()).collect();
        while let Some(r) = ahead.pop() {
            let heard = hear(r.clone(), 0.0, how.patience).await?;
            if heard.cut_off && r.len() > speech::samples(SHORT) {
                log::info!("{} lost the thread within {} s, which are cut in two", model.id, r.len() / RATE as usize);
                let [first, second] = halves(samples, r);
                ahead.extend([second, first]);
            } else {
                again::append(&mut text, heard, speech::secs(r.start));
            }
        }
        // The same once more would most likely end the same way, so it is cut in two. All of it may
        // take as long as before, and as long again to make sure.
        let most = samples.len() / speech::samples(30.0) + 1;
        let short = again::too_short(samples, &text).into_iter().take(most).map(|r| halves(samples, r).to_vec());
        let missing = again::passed_over(samples, &text).into_iter().take(most).map(|r| vec![r]);
        let patience = how.patience.min(started.elapsed() * 4 + Duration::from_secs(20));
        for pieces in missing.chain(short).collect::<Vec<_>>() {
            let all = pieces[0].start..pieces[pieces.len() - 1].end;
            let hear_all = |quiet: f32| {
                let (hear, pieces) = (&hear, &pieces);
                async move {
                    let mut all = Text::default();
                    for r in pieces {
                        again::append(&mut all, hear(r.clone(), quiet, patience).await?, speech::secs(r.start - pieces[0].start));
                    }
                    anyhow::Ok(all)
                }
            };
            let found = async {
                let mut more = hear_all(0.0).await?;
                if again::add(&text, more.clone(), &all).is_none() {
                    return Ok(None);
                }
                // With some silence around it, it isn't quite the same for the model.
                again::agree(&mut more, &hear_all(0.5).await?);
                anyhow::Ok(again::add(&text, more, &all))
            };
            match found.await {
                Ok(new) => {
                    let what = if new.is_some() { "It is written down now" } else { "There was nothing" };
                    log::info!("{} seems to have passed over something within {:.1} s. {what}", model.id, speech::secs(all.len()));
                    text = new.unwrap_or(text);
                }
                // What there is is worth having, and it has taken long enough.
                Err(e) => {
                    log::warn!("what {} passed over could not be written down: {e:#}", model.id);
                    break;
                }
            }
        }
        Ok(text)
    }

    async fn hear(&self, request: &Request<'_>) -> Result<Heard> {
        let model = self.usable(request.model, request.language)?;
        let samples = samples(&request.wav)?;
        // The computer may be slower than people speak.
        let patience = Duration::from_secs(180 + request.secs as u64 * 8);
        let how = How { language: request.language, terms: request.terms, times: true, patience };
        let text = self.listen(&self.patient, model, &samples, how).await?;
        let turns = match Model::find(VOICES).filter(|v| request.speakers && self.is_here(v.id)) {
            Some(voices) if !text.text.is_empty() => {
                let turns = self.patient.voices(self.path(voices), &with_hiss(to_i16(&samples)), patience).await;
                // Better without names than not at all.
                turns.inspect_err(|e| log::warn!("voices can't be told apart: {e:#}")).unwrap_or_default()
            }
            _ => vec![],
        };
        let found: Vec<_> = speech::find(&samples).into_iter().map(|r| speech::secs(r.start)..speech::secs(r.end)).collect();
        let (spoken, words) = voices::attribute(&text, &turns, &found);
        Ok(Heard { spoken, words, language: text.language, text: text.text, cost: 0.0 })
    }

    pub fn overview(&self) -> Overview {
        let (jobs, wishes, problems, speeds, chip) = (self.jobs.lock(), self.wishes.lock(), self.problems.lock(), self.speeds.lock(), self.chip.lock().clone());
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
                tasks: job.and(wishes.get(m.id)).map(|w| w.tasks.clone()).unwrap_or_default(),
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
            let here = !jobs.contains_key(id) && self.is_here(id);
            let mut wish = Wish::default();
            self.wish(|wishes| {
                // Only the last choice counts.
                wishes.values_mut().for_each(|w| w.tasks.retain(|t| !tasks.contains(t)));
                wish = wishes.remove(id).unwrap_or_default();
                wish.tasks.extend(tasks);
                wish.stopped = false;
                if !here {
                    wishes.insert(id.into(), wish.clone());
                }
            });
            if here {
                drop(jobs);
                (self.tell)(News::Ready(model, wish.tasks));
                return Ok(());
            }
            if let Some(job) = jobs.get_mut(id) {
                // It may have been stopped, and not have noticed yet.
                job.stop.store(false, Ordering::Relaxed);
                drop(jobs);
                (self.tell)(News::Changed);
                return Ok(());
            }
            let job = Job { done: Arc::new(AtomicU64::new(self.arrived(model))), stop: Arc::default(), trying: false };
            jobs.insert(model.id, job);
        }
        self.problems.lock().remove(model.id);
        (self.tell)(News::Changed);
        let this = self.clone();
        tauri::async_runtime::spawn(async move { this.bring(model).await });
        Ok(())
    }

    /// Changes what is wanted, and notes it for the next time.
    fn wish(&self, change: impl FnOnce(&mut HashMap<String, Wish>)) {
        let mut wishes = self.wishes.lock();
        let before = wishes.clone();
        change(&mut wishes);
        if *wishes != before {
            let note = self.dir.join(WISHES);
            if let Err(e) = crate::files::write_json(&note, &*wishes) {
                log::warn!("which models are wanted could not be noted: {e}");
                // What isn't true any more is worse than nothing: a model would take over again.
                let _ = fs::remove_file(note);
            }
        }
    }

    async fn bring(self: Arc<Self>, model: &'static Model) {
        let Some((done, stop)) = self.jobs.lock().get(model.id).map(|j| (j.done.clone(), j.stop.clone())) else { return };
        let brought = loop {
            let brought = self.get(model, &done, &stop).await;
            let mut jobs = self.jobs.lock();
            // Stopped, and wanted again before it had ended.
            if matches!(brought, Ok(false)) && !stop.load(Ordering::Relaxed) && jobs.contains_key(model.id) {
                continue;
            }
            jobs.remove(model.id);
            break brought;
        };
        match brought {
            Ok(true) => {
                let mut tasks = vec![];
                self.wish(|w| tasks = w.remove(model.id).unwrap_or_default().tasks);
                (self.tell)(News::Ready(model, tasks));
            }
            Ok(false) => log::info!("the download of {} was stopped", model.id),
            Err(e) => self.failed(model, &e),
        }
        (self.tell)(News::Changed);
    }

    fn failed(&self, model: &'static Model, e: &anyhow::Error) {
        log::error!("{} can't be used: {e:#}", model.id);
        self.problems.lock().insert(model.id, format!("{e:#}"));
        self.wish(|wishes| {
            if self.is_here(model.id) {
                // What doesn't run here isn't used by itself.
                wishes.remove(model.id);
            } else if let Some(w) = wishes.get_mut(model.id) {
                // A download goes on the next time, unless it would end the same way.
                w.stopped |= e.is::<GivenUp>();
            }
        });
    }

    /// Downloads a model and tries it out. `false` if that was stopped.
    async fn get(&self, model: &'static Model, done: &AtomicU64, stop: &AtomicBool) -> Result<bool> {
        let told = Mutex::new((Instant::now(), 0));
        let progress = |n: u64| {
            done.store(n, Ordering::Relaxed);
            // Often enough for something that moves, and not more often than the window can draw.
            let mut last = told.lock();
            if last.0.elapsed() > Duration::from_millis(250) && last.1 != n {
                *last = (Instant::now(), n);
                drop(last);
                (self.tell)(News::Changed);
            }
        };
        let url = model.url();
        let want = download::Wanted { url: &url, size: model.size, sha256: model.sha256, room: &|| crate::files::room(&self.dir) };
        log::info!("downloading {}", model.id);
        if !self.is_here(model.id) && !download::fetch(&self.http, want, &self.path(model), stop, progress).await? {
            return Ok(false);
        }
        if let Some(job) = self.jobs.lock().get_mut(model.id) {
            job.trying = true;
        }
        (self.tell)(News::Changed);
        self.try_out(model).await?;
        // Meanwhile it may have been deleted.
        Ok(!stop.load(Ordering::Relaxed) && self.is_here(model.id))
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
        self.wish(|w| w.get_mut(id).into_iter().for_each(|w| w.stopped = true));
    }

    /// Something else was chosen for a task in the meantime.
    pub fn forget(&self, task: Task) {
        self.wish(|w| w.values_mut().for_each(|w| w.tasks.retain(|t| *t != task)));
        (self.tell)(News::Changed);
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
        let path = self.path(model);
        self.quick.let_go(&path).await;
        self.patient.let_go(&path).await;
        self.problems.lock().remove(model.id);
        self.wish(|w| drop(w.remove(model.id)));
        for path in [download::unfinished(&path), path] {
            match fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        (self.tell)(News::Changed);
        Ok(())
    }

    /// Goes on with the models that were on their way when OpenDictate was closed, or are needed
    /// and not completely here.
    pub fn resume(self: &Arc<Self>, settings: &Settings) {
        let wishes = self.wishes.lock().clone();
        for (id, _) in wishes.iter().filter(|(_, w)| !w.stopped) {
            if let Err(e) = self.fetch(id, &[]) {
                log::warn!("{e:#}");
                self.wish(|w| drop(w.remove(id)));
            }
        }
        let used = |m: &ModelRef| (m.provider == PROVIDER).then(|| Model::find(&m.model)).flatten();
        let speech = [used(&settings.dictation.stt), used(&settings.meetings.stt)];
        let voices = speech[1].and(Model::find(VOICES));
        for model in speech.into_iter().chain([voices]).flatten() {
            if !self.is_here(model.id) && self.arrived(model) > 0 && !wishes.contains_key(model.id) {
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
/// Which ones are still to come.
const WISHES: &str = "wanted.json";

/// Cuts a stretch in two, where nobody speaks for the longest time.
fn halves(samples: &[f32], r: Range<usize>) -> [Range<usize>; 2] {
    let middle = r.start + r.len() / 3..r.end - r.len() / 3;
    let cut = middle.start + speech::cut(&[&samples[middle]]);
    [r.start..cut, cut..r.end]
}

/// What a model is to listen for, and for how long somebody waits for it.
#[derive(Clone, Copy)]
struct How<'a> {
    language: Option<&'a str>,
    /// Names and terms, for the models that can listen for them.
    terms: &'a [String],
    times: bool,
    patience: Duration,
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
        Why::Model => format!("{name} can’t be opened. Delete it where you choose the model, and download it again."),
        Why::Language => format!("{name} doesn’t know the language you speak. Choose another model in OpenDictate."),
        Why::Memory | Why::Chip => format!("There isn’t enough memory for {name}. Choose a smaller model in OpenDictate."),
        Why::Forgotten | Why::Other => return anyhow!("{name} couldn’t write this down: {unable}"),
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

    #[tokio::test]
    async fn listens_again_to_what_was_passed_over() {
        let part = |start: f32, end: f32, text: &str| protocol::Part { start, end, text: text.into() };
        let text = |parts: &[protocol::Part]| Text { text: Text::joined(parts), parts: parts.to_vec(), ..Default::default() };
        let first = text(&[part(0.0, 5.0, "We begin with the list."), part(15.0, 20.0, "That is all for today.")]);
        let passed = |s: &str| text(&[part(0.5, 9.0, s)]);
        let sentence = "The timer comes first, and then the release, as we said last week.";
        let sound = audio::encode_wav(&speech::tests::voice(20.0, 0.2, 140.0), audio::TARGET_RATE).unwrap();
        let said = |hears: Vec<Text>| {
            let (sound, kind) = (&sound, format!("hears:{}", serde_json::to_string(&hears).unwrap()));
            async move {
                let (local, _) = place(&[TURBO], &kind);
                let said = local.dictate(TURBO, sound, None, &[]).await.unwrap();
                done(&local);
                said
            }
        };
        let twice = said(vec![first.clone(), passed(sentence), passed("… the timer comes first and then the release as he said last week")]).await;
        assert_eq!(twice, format!("We begin with the list. {sentence} That is all for today."));
        // Something else every time, nothing at all, or it can't be heard: the rest stays.
        let once = vec![first.clone(), passed(sentence)];
        for hears in [[once.clone(), vec![passed("Thank you all so much for being here with us.")]].concat(), vec![first.clone(), Text::default()], once, vec![first.clone()]] {
            assert_eq!(said(hears).await, first.text);
        }
    }

    /// Real dictations, with the real engine and a real model:
    ///
    /// ```sh
    /// OD_MODELS=~/Library/Application\ Support/…/models OD_MODEL=whisper-small OD_WAVS=dir OD_LANGUAGE=tr \
    ///   cargo test --lib writes_down_real_dictations -- --ignored --nocapture
    /// ```
    #[tokio::test]
    #[ignore = "needs a model"]
    async fn writes_down_real_dictations() {
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} has to be set"));
        crate::testing::speak_up();
        rehearse(var("OD_MODELS").into());
        let language = std::env::var("OD_LANGUAGE").ok();
        let mut all: Vec<_> = fs::read_dir(var("OD_WAVS")).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
        all.sort();
        for path in all {
            let started = std::time::Instant::now();
            let text = dictate(&var("OD_MODEL"), &fs::read(&path).unwrap(), language.as_deref(), &[]).await.unwrap();
            println!("{} ({:.1} s): {text}", path.file_stem().unwrap().to_string_lossy(), started.elapsed().as_secs_f32());
        }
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
        assert!(settings && text.contains("isn’t on this computer"), "{text}");
        let (settings, _, text) = error(local.dictate("parakeet-ultra", &wav(), Some("tr"), &[]).await.unwrap_err());
        assert!(settings && text.contains("doesn’t know the language"), "{text}");
        // On its way: worth waiting for.
        let job = Job { done: Arc::new(AtomicU64::new(Model::find(TURBO).unwrap().size / 2)), stop: Arc::default(), trying: false };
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
        local.jobs.lock().insert("whisper-small", Job { done: Arc::default(), stop: Arc::default(), trying: false });
        local.fetch("whisper-small", &[Task::Dictation, Task::Meetings]).unwrap();
        ready.lock().clear();
        let tasks = || local.overview().models.into_iter().find(|m| m.id == "whisper-small").unwrap().tasks;
        assert_eq!(tasks(), [Task::Dictation, Task::Meetings]);
        local.fetch(TURBO, &[Task::Dictation]).unwrap();
        assert_eq!((tasks(), ready.lock().clone()), (vec![Task::Meetings], vec![(TURBO, vec![Task::Dictation])]));
        local.forget(Task::Meetings);
        assert!(tasks().is_empty());
        done(&local);
    }

    #[tokio::test]
    async fn goes_on_with_what_was_wanted() {
        let (local, _) = place(&[], "fine");
        let job = |stop: &Arc<AtomicBool>| Job { done: Arc::default(), stop: stop.clone(), trying: false };
        let stops: [Arc<AtomicBool>; 2] = Default::default();
        local.jobs.lock().extend([(TURBO, job(&stops[0])), ("whisper-small", job(&stops[1]))]);
        local.fetch(TURBO, &[Task::Dictation]).unwrap();
        local.fetch("whisper-small", &[]).unwrap();
        // Pressed twice: it goes on, and what it was meant for stays.
        local.stop(TURBO);
        assert!(stops[0].load(Ordering::Relaxed));
        local.fetch(TURBO, &[]).unwrap();
        assert!(!stops[0].load(Ordering::Relaxed));
        local.stop("whisper-small");
        // OpenDictate was closed, and in the meantime the first one is all there.
        let turbo = Model::find(TURBO).unwrap();
        fs::File::create(local.path(turbo)).unwrap().set_len(turbo.size).unwrap();
        let ready = Arc::new(Mutex::new(vec![]));
        let news = ready.clone();
        let engine = engine::tests::pretend("fine");
        let next = Local::new(local.dir.clone(), crate::providers::client(), engine.clone(), engine, move |n| {
            if let News::Ready(m, tasks) = n {
                news.lock().push((m.id, tasks));
            }
        });
        next.resume(&Settings::default());
        assert_eq!(*ready.lock(), [(TURBO, vec![Task::Dictation])]);
        // The other one was stopped.
        assert!(next.jobs.lock().is_empty() && next.wishes.lock()["whisper-small"].stopped);
        done(&local);
    }

    #[tokio::test]
    async fn gives_up_what_can_t_be_finished() {
        let (local, _) = place(&[], "fine");
        let (small, turbo) = (Model::find("whisper-small").unwrap(), Model::find(TURBO).unwrap());
        for m in [small, turbo] {
            local.wish(|w| drop(w.insert(m.id.into(), Wish { tasks: vec![Task::Dictation], stopped: false })));
        }
        local.failed(small, &GivenUp("There isn’t enough room on the disk.".into()).into());
        local.failed(turbo, &anyhow!("huggingface.co can’t be reached."));
        let stopped = |l: &Local| [small, turbo].map(|m| l.wishes.lock()[m.id].stopped);
        assert_eq!(stopped(&local), [true, false]);
        let engine = engine::tests::pretend("fine");
        let next = Local::new(local.dir.clone(), crate::providers::client(), engine.clone(), engine, |_| {});
        assert_eq!(stopped(&next), [true, false]);
        // Whoever wants it all the same can have it, for what it was meant for.
        next.jobs.lock().insert(small.id, Job { done: Arc::default(), stop: Arc::default(), trying: false });
        next.fetch(small.id, &[]).unwrap();
        assert_eq!(next.wishes.lock()[small.id], Wish { tasks: vec![Task::Dictation], stopped: false });
        // A note that can't be written must not say something else than what is true.
        fs::create_dir(next.dir.join("wanted.json.tmp")).unwrap();
        next.forget(Task::Dictation);
        assert!(!next.dir.join(WISHES).exists());
        done(&local);
    }

    #[tokio::test]
    async fn a_model_deleted_while_it_is_tried_out_is_gone() {
        let (local, ready) = place(&[TURBO], "fine");
        let (stop, model) = (Arc::new(AtomicBool::new(false)), Model::find(TURBO).unwrap());
        assert!(local.get(model, &AtomicU64::new(0), &stop).await.unwrap());
        stop.store(true, Ordering::Relaxed);
        assert!(!local.get(model, &AtomicU64::new(0), &stop).await.unwrap());
        local.jobs.lock().insert(TURBO, Job { done: Arc::default(), stop, trying: true });
        local.clone().bring(model).await;
        assert!(ready.lock().is_empty() && local.jobs.lock().is_empty());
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
