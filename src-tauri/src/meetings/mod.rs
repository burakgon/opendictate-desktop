//! Meetings: recording them, writing down who said what, and summing them up.
//!
//! The transcript is written while the meeting is still going on, so the record is there soon
//! after it ends. Everything is on disk at all times: when the network fails, the model is wrong
//! or the computer crashes, the recording is still there and the work goes on from where it was.

#[cfg(target_os = "macos")]
pub mod calls;
pub mod capture;
pub mod commands;
mod echo;
pub mod export;
mod flac;
pub mod import;
#[cfg(test)]
mod rehearsal;
mod sound;
mod speech;
pub mod store;
pub mod stt;
pub mod summary;
#[cfg(test)]
mod tests;
pub mod transcribe;

use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use anyhow::{anyhow, bail, Result};
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use tokio::sync::watch;

use self::{
    capture::{Live, Recording, Track},
    export::Document,
    speech::{samples, secs},
    store::{Asked, Kind, Meeting, State, Store, Trouble},
    summary::{Input, Step, Summary, Template, Writer, Written},
    transcribe::{Line, Scribe, Speaker, Transcript, ME},
};
use crate::{
    chatgpt,
    history::now_ms,
    llm::Llm,
    providers::{Endpoint, Refused, Unreachable},
    settings::Settings,
};

/// What the rest of the app may want to know.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// This meeting is not what it was, or gone.
    Changed(String),
    /// The recording that is running moved on: its length and loudness.
    Tick,
    Started(String),
    /// Paused or muted, or not any more.
    Switched,
    Stopped(String, Why),
    /// The record is there.
    Written(String),
    /// There won't be a record without the user's help.
    Stuck(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Asked,
    /// Nobody has said anything for a long time.
    Quiet,
    TooLong,
    /// The recording can't be written any more.
    Broken,
}

/// The recording that is running.
#[derive(Debug, Clone, Serialize)]
pub struct Now {
    pub id: String,
    pub kind: Kind,
    pub company: bool,
    pub secs: f32,
    pub paused: bool,
    pub muted: bool,
    /// How loud the microphone and the computer are, 0 to 1.
    pub mic: f32,
    pub system: f32,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Doing {
    Transcribing,
    Reading,
    Writing,
    Checking,
}

/// What is being done for a meeting at the moment.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress {
    pub doing: Doing,
    /// 0 to 1, when that can be told.
    pub done: Option<f32>,
    /// Why it isn't getting on.
    pub hitch: Option<Trouble>,
}

/// A meeting as it is shown in a list.
#[derive(Debug, Clone, Serialize)]
pub struct Brief {
    pub id: String,
    pub started: u64,
    pub secs: f32,
    pub kind: Kind,
    pub state: State,
    pub title: String,
    pub people: Vec<String>,
    pub overview: String,
    /// Things somebody still has to do.
    pub open: usize,
    pub trouble: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Person {
    pub id: u32,
    pub label: String,
    /// The label is a name, not a number.
    pub known: bool,
    pub me: bool,
    /// How long they spoke.
    pub secs: f32,
}

/// Everything about one meeting.
#[derive(Debug, Clone, Serialize)]
pub struct View {
    #[serde(flatten)]
    pub meeting: Meeting,
    /// Speakers in it are the ids of `speakers`.
    pub lines: Vec<Line>,
    pub speakers: Vec<Person>,
    /// Seconds that are written down.
    pub written: f32,
    /// The sound is there to be played.
    pub sound: bool,
    pub work: Option<Progress>,
    /// The section titles in the language of the record.
    pub headings: export::Headings,
}

struct Session {
    id: String,
    kind: Kind,
    company: bool,
    recording: Recording,
    /// The length, once it is over.
    end: watch::Sender<Option<u64>>,
}

struct Work {
    number: u64,
    task: tokio::task::AbortHandle,
    progress: Progress,
}

pub struct Meetings {
    pub store: Store,
    settings: Arc<RwLock<Settings>>,
    llm: Llm,
    tell: Box<dyn Fn(News) + Send + Sync>,
    session: Mutex<Option<Session>>,
    /// Starting and stopping take turns.
    turn: tokio::sync::Mutex<()>,
    work: Mutex<HashMap<String, Work>>,
    next: AtomicU64,
}

/// Nobody meets for longer; somebody forgot about it.
const LONGEST: f32 = 8.0 * 3600.0;
/// Recordings shorter than this without a word in them were started by mistake.
const MISTAKE: f32 = 10.0;

impl Meetings {
    pub fn new(root: PathBuf, settings: Arc<RwLock<Settings>>, llm: Llm, tell: impl Fn(News) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            store: Store::load(root),
            settings,
            llm,
            tell: Box::new(tell),
            session: Mutex::default(),
            turn: tokio::sync::Mutex::default(),
            work: Mutex::default(),
            next: AtomicU64::new(1),
        })
    }

    fn settings(&self) -> Settings {
        self.settings.read().clone()
    }

    fn tell(&self, news: News) {
        (self.tell)(news);
    }

    // -----------------------------------------------------------------------------------------
    // Recording
    // -----------------------------------------------------------------------------------------

    pub fn recording(&self) -> bool {
        self.session.lock().is_some()
    }

    pub fn now(&self) -> Option<Now> {
        let session = self.session.lock();
        let s = session.as_ref()?;
        let live = &s.recording.live;
        Some(Now {
            id: s.id.clone(),
            kind: s.kind,
            company: s.company,
            secs: live.written.load(Ordering::Relaxed) as f32 / speech::RATE as f32,
            paused: live.paused.load(Ordering::Relaxed),
            muted: live.muted.load(Ordering::Relaxed),
            mic: loudness(live.level(Track::Mic)),
            system: loudness(live.level(Track::System)),
            problem: live.problem(),
        })
    }

    /// Starts recording and returns the new meeting's id.
    pub async fn start(self: &Arc<Self>, kind: Kind, company: bool) -> Result<String> {
        let _turn = self.turn.lock().await;
        if self.recording() {
            bail!("A meeting is being recorded already.");
        }
        let settings = self.settings();
        let meeting = self.store.add(Meeting { started: now_ms(), kind, company, state: State::Recording, ..Default::default() })?;
        let id = meeting.id;
        if kind == Kind::Computer {
            let me = Speaker { id: ME, me: true, named: true, name: settings.meetings.my_name.trim().into(), ..Default::default() };
            self.store.rewrite(&id, |t| t.speakers.push(me))?;
        }
        let begun = {
            let (dir, microphone) = (self.store.dir(&id), settings.audio.input_device.clone());
            let this = Arc::downgrade(self);
            // Called on the recording's own thread, which `stop` waits for.
            let broke = move |e: anyhow::Error| {
                let Some(this) = this.upgrade() else { return };
                tauri::async_runtime::spawn(async move {
                    if let Some(id) = this.end(Why::Broken, None).await {
                        let trouble = Trouble { text: format!("{e:#}"), fix: None };
                        let _ = this.store.change(&id, |m| m.trouble = Some(trouble));
                    }
                });
            };
            tokio::task::spawn_blocking(move || Recording::start(&dir, kind.tracks(), &microphone, broke)).await?
        };
        let recording = match begun {
            Ok(r) => r,
            Err(e) => {
                let _ = self.store.remove(&id);
                return Err(e);
            }
        };
        log::info!("recording meeting {id} ({kind:?})");
        let (end, over) = watch::channel(None);
        let live = recording.live.clone();
        *self.session.lock() = Some(Session { id: id.clone(), kind, company, recording, end });
        let (this, key) = (self.clone(), id.clone());
        self.employ(&id, Doing::Transcribing, async move { this.accompany(&key, Some(live), over).await });
        self.tick(id.clone());
        self.tell(News::Started(id.clone()));
        Ok(id)
    }

    /// Tells the length and the loudness while the recording runs.
    fn tick(self: &Arc<Self>, id: String) {
        let this = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(80)).await;
                let Some(this) = this.upgrade() else { return };
                if this.session.lock().as_ref().is_none_or(|s| s.id != id) {
                    return;
                }
                this.tell(News::Tick);
            }
        });
    }

    pub fn pause(&self, paused: bool) {
        if let Some(s) = self.session.lock().as_ref() {
            s.recording.pause(paused);
        }
        self.tell(News::Switched);
    }

    /// Leaves the microphone out for a while.
    pub fn mute(&self, muted: bool) {
        if let Some(s) = self.session.lock().as_ref() {
            s.recording.live.muted.store(muted, Ordering::Relaxed);
        }
        self.tell(News::Switched);
    }

    /// What the user dictates into another app is not part of the meeting.
    pub fn dictating(&self, dictating: bool) {
        if let Some(s) = self.session.lock().as_ref() {
            s.recording.live.dictating.store(dictating, Ordering::Relaxed);
        }
    }

    /// Ends the recording. Its record follows on its own.
    pub async fn stop(self: &Arc<Self>) -> Option<String> {
        self.end(Why::Asked, None).await
    }

    async fn end(self: &Arc<Self>, why: Why, length: Option<u64>) -> Option<String> {
        let _turn = self.turn.lock().await;
        let Session { id, recording, end, .. } = self.session.lock().take()?;
        let written = tokio::task::spawn_blocking(move || recording.stop()).await.unwrap_or(0);
        let length = length.map_or(written, |l| l.min(written));
        log::info!("meeting {id} is over after {:.0} s ({why:?})", secs(length as usize));
        let _ = self.store.change(&id, |m| {
            m.secs = secs(length as usize);
            m.state = State::Transcribing;
        });
        let _ = end.send(Some(length));
        self.tell(News::Stopped(id.clone(), why));
        Some(id)
    }

    /// Ends the recording and forgets it.
    pub async fn discard(self: &Arc<Self>) -> Option<String> {
        let id = self.stop().await?;
        let _ = self.delete(&id).await;
        Some(id)
    }

    /// The app is about to quit: whatever has been recorded is worked on when it starts again.
    pub fn close(&self) {
        if let Some(s) = self.session.lock().take() {
            let length = s.recording.stop();
            let _ = self.store.change(&s.id, |m| m.secs = secs(length as usize));
        }
    }

    // -----------------------------------------------------------------------------------------
    // Work
    // -----------------------------------------------------------------------------------------

    /// Runs a job for a meeting, instead of the one it may have.
    fn employ(self: &Arc<Self>, id: &str, doing: Doing, job: impl std::future::Future<Output = ()> + Send + 'static) {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let (this, key) = (self.clone(), id.to_string());
        // The job can't be over before it is on the list, because it needs the lock for that.
        let mut work = self.work.lock();
        let task = tauri::async_runtime::spawn(async move {
            job.await;
            let mut work = this.work.lock();
            if work.get(&key).is_some_and(|w| w.number == number) {
                work.remove(&key);
            }
            drop(work);
            this.tell(News::Changed(key));
        });
        let progress = Progress { doing, done: None, hitch: None };
        if let Some(old) = work.insert(id.into(), Work { number, task: task.inner().abort_handle(), progress }) {
            old.task.abort();
        }
    }

    fn progress(&self, id: &str, change: impl FnOnce(&mut Progress)) {
        let changed = self.work.lock().get_mut(id).is_some_and(|w| {
            let before = w.progress.clone();
            change(&mut w.progress);
            w.progress != before
        });
        if changed {
            self.tell(News::Changed(id.into()));
        }
    }

    /// From the first word to the finished record.
    async fn accompany(self: Arc<Self>, id: &str, live: Option<Arc<Live>>, over: watch::Receiver<Option<u64>>) {
        let result = match self.write_down(id, live, over).await {
            Ok(()) => self.finish(id).await,
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            log::error!("meeting {id}: {e:#}");
            let _ = self.store.change(id, |m| (m.state, m.trouble) = (State::Failed, Some(trouble(&e))));
            self.tell(News::Stuck(id.into()));
        }
    }

    fn scribe(&self, id: &str) -> Result<Scribe> {
        let (settings, meeting) = (self.settings(), self.store.get(id)?);
        let m = &settings.meetings;
        let mut terms = settings.terms();
        let names = self.store.transcript(id).speakers.iter().filter(|s| s.named).map(|s| s.name.clone()).collect::<Vec<_>>();
        for name in std::iter::once(m.my_name.trim().to_string()).chain(names) {
            if !name.is_empty() && !terms.contains(&name) {
                terms.push(name);
            }
        }
        Ok(Scribe {
            http: self.llm.http.clone(),
            endpoint: Arc::new(Endpoint::resolve(&settings.providers, &m.stt.provider)?),
            model: m.stt.model.clone(),
            language: Some(m.language.clone()).filter(|l| !l.is_empty() && l != "auto"),
            terms: Arc::new(terms),
            dir: self.store.dir(id),
            computer: meeting.kind == Kind::Computer,
            company: meeting.company,
        })
    }

    /// Follows the recording and writes down one piece after the other.
    async fn write_down(self: &Arc<Self>, id: &str, live: Option<Arc<Live>>, mut over: watch::Receiver<Option<u64>>) -> Result<()> {
        let mut failures = 0u32;
        loop {
            let end = *over.borrow_and_update();
            let available = end.or_else(|| live.as_ref().map(|l| l.written.load(Ordering::Relaxed))).unwrap_or(0);
            let book = self.store.transcript(id);
            // Everything that can be changed in the settings may be the solution to a problem.
            let step = match self.scribe(id) {
                Ok(scribe) => scribe.step(&book, available, end.is_some()).await,
                Err(e) => Err(e),
            };
            let pause = match step {
                Ok(Some(piece)) => {
                    failures = 0;
                    let done = self.store.rewrite(id, |t| {
                        piece.add_to(t);
                        t.done
                    })?;
                    self.progress(id, |p| {
                        p.hitch = None;
                        p.done = end.map(|e| done as f32 / e.max(1) as f32);
                    });
                    self.tell(News::Changed(id.into()));
                    None
                }
                Ok(None) if end.is_some() => return Ok(()),
                Ok(None) => Some(2.0),
                Err(e) => {
                    failures += 1;
                    let offline = e.downcast_ref::<Unreachable>().is_some();
                    let hopeless = e.downcast_ref::<Refused>().is_some_and(Refused::needs_settings) || failures >= 4;
                    log::warn!("meeting {id}, attempt {failures}: {e:#}");
                    if end.is_some() && hopeless && !offline {
                        return Err(e);
                    }
                    self.progress(id, |p| p.hitch = Some(trouble(&e)));
                    Some((4.0 * f64::from(failures)).min(45.0))
                }
            };
            if end.is_none() {
                self.stop_if_forgotten(id, &self.store.transcript(id), available);
            }
            match pause.map(Duration::from_secs_f64) {
                Some(pause) if end.is_some() => tokio::time::sleep(pause).await,
                // The end of the recording is a reason to look again at once.
                Some(pause) => {
                    if let Ok(Err(_)) = tokio::time::timeout(pause, over.changed()).await {
                        // The app is closing. Next time it goes on from here.
                        std::future::pending::<()>().await;
                    }
                }
                None => {}
            }
        }
    }

    /// Ends a recording nobody needs any more.
    fn stop_if_forgotten(self: &Arc<Self>, id: &str, book: &Transcript, available: u64) {
        let Some((why, length)) = forgotten(book, available, self.settings.read().meetings.quiet_minutes) else { return };
        let (this, id) = (self.clone(), id.to_string());
        tauri::async_runtime::spawn(async move {
            if this.session.lock().as_ref().is_some_and(|s| s.id == id) {
                this.end(why, length).await;
            }
        });
    }

    /// Everything is written down: what remains is to put it in order and sum it up.
    async fn finish(self: &Arc<Self>, id: &str) -> Result<()> {
        self.store.rewrite(id, Transcript::drop_strays)?;
        self.keep_sound(id).await;
        let meeting = self.store.get(id)?;
        if !self.store.transcript(id).lines.is_empty() {
            return self.sum_up(id).await;
        }
        if meeting.secs < MISTAKE && meeting.notes.is_empty() {
            log::info!("meeting {id}: nothing in it");
            return self.store.remove(id);
        }
        self.store.change(id, |m| {
            m.state = State::Ready;
            m.trouble = Some(Trouble { text: "Nobody was heard in this recording.".into(), fix: None });
        })?;
        self.tell(News::Stuck(id.into()));
        Ok(())
    }

    /// Turns the recording into one compact file, or deletes it if that is what the user wants.
    async fn keep_sound(&self, id: &str) {
        let (dir, days) = (self.store.dir(id), self.settings.read().meetings.keep_audio_days);
        let Ok(meeting) = self.store.get(id) else { return };
        let work = move || -> Result<()> {
            if days != Some(0) {
                sound::keep(&dir, meeting.kind.tracks(), samples(meeting.secs) as u64)?;
            }
            sound::drop_tracks(&dir);
            Ok(())
        };
        if let Err(e) = tokio::task::spawn_blocking(work).await.map_err(Into::into).and_then(|r| r) {
            log::error!("meeting {id}: the sound could not be stored: {e:#}");
        }
    }

    pub fn templates(&self) -> Vec<Template> {
        let own = self.settings.read().meetings.templates.clone();
        summary::templates().into_iter().chain(own).collect()
    }

    /// Writes the record. Problems don't make the transcript worthless, so they are only noted.
    async fn sum_up(self: &Arc<Self>, id: &str) -> Result<()> {
        let (settings, transcript) = (self.settings(), self.store.transcript(id));
        let meeting = self.store.change(id, |m| {
            (m.state, m.trouble) = (State::Summarizing, None);
            m.clone()
        })?;
        let m = &settings.meetings;
        let templates = self.templates();
        let wanted = [&meeting.template, &m.template].into_iter().find_map(|id| templates.iter().find(|t| t.id == *id)).unwrap_or(&templates[0]);
        let wishes = [m.instructions.trim(), meeting.wishes.trim()].join("\n");
        let mut terms = settings.terms();
        terms.extend(Some(m.my_name.trim().to_string()).filter(|n| !n.is_empty()));
        let input = Input {
            transcript: &transcript,
            started: meeting.started,
            computer: meeting.kind == Kind::Computer,
            notes: &meeting.notes,
            template_id: &wanted.id,
            template: &wanted.prompt,
            instructions: wishes.trim(),
            language: &m.record_language,
            terms: &terms.join(", "),
        };
        let progress = |step| {
            let doing = match step {
                Step::Reading => Doing::Reading,
                Step::Writing => Doing::Writing,
                Step::Checking => Doing::Checking,
            };
            self.progress(id, |p| *p = Progress { doing, done: None, hitch: None });
        };
        progress(Step::Writing);
        let writer = Writer::new(&self.llm, &settings.providers, &m.llm, m.check);
        let draft = |w| drop(self.accept(id, w, &transcript, true).inspect_err(|e| log::warn!("meeting {id}: {e:#}")));
        match writer.write(&input, progress, draft).await {
            Ok(written) => {
                self.accept(id, written, &transcript, false)?;
                self.tell(News::Written(id.into()));
            }
            Err(e) => {
                log::error!("meeting {id}: no record: {e:#}");
                self.store.change(id, |m| (m.state, m.trouble) = (State::Ready, Some(trouble(&e))))?;
                self.tell(News::Stuck(id.into()));
            }
        }
        Ok(())
    }

    /// Takes over what a model wrote about the transcript as it was in `basis`.
    fn accept(&self, id: &str, mut written: Written, basis: &Transcript, draft: bool) -> Result<()> {
        if !draft {
            self.store.rewrite(id, |t| {
                for (who, name) in &written.names {
                    if let Some(s) = t.speakers.iter_mut().find(|s| s.id == *who && !s.named) {
                        s.name.clone_from(name);
                    }
                }
            })?;
        }
        // Someone may have been given a name in the meantime.
        let now = self.store.transcript(id);
        for (who, label) in basis.labels() {
            let used = written.names.iter().find(|(w, _)| *w == who).map_or(&label, |(_, name)| name).clone();
            let Some(person) = now.person(who).filter(|p| p.named) else { continue };
            written.summary.rename(&used, &person.label());
            written.title = summary::rename_in(&written.title, &used, &person.label());
        }
        self.store.change(id, |m| {
            if let Some(old) = &m.summary {
                written.summary.keep_done(old);
            }
            if !m.titled && !written.title.is_empty() {
                m.title = written.title;
            }
            m.summary = Some(written.summary);
            m.edited = false;
            if !draft {
                m.state = State::Ready;
            }
        })?;
        if !draft {
            self.write_file(id, true);
        }
        self.tell(News::Changed(id.into()));
        Ok(())
    }

    /// Goes on with whatever was interrupted when the app ended. Call once, at the start.
    pub fn recover(self: &Arc<Self>) {
        for m in self.store.all() {
            let (this, id, dir) = (self.clone(), m.id.clone(), self.store.dir(&m.id));
            let length = m.kind.tracks().iter().map(|t| t.len(&dir)).min().unwrap_or(0);
            let written = !matches!(m.state, State::Ready | State::Failed) && !self.store.transcript(&id).lines.is_empty();
            match m.state {
                State::Recording | State::Transcribing if length > 0 => {
                    log::info!("meeting {id}: going on with it");
                    // A recording that ended by itself may be shorter than its files.
                    let length = if m.state == State::Transcribing { length.min(samples(m.secs) as u64) } else { length };
                    self.resume(&id, length);
                }
                State::Recording | State::Transcribing | State::Summarizing if written => {
                    self.employ(&id.clone(), Doing::Writing, async move { drop(this.sum_up(&id).await) });
                }
                State::Recording | State::Transcribing | State::Summarizing => {
                    let _ = self.store.remove(&id);
                }
                State::Ready if length > 0 => {
                    tauri::async_runtime::spawn(async move { this.keep_sound(&id).await });
                }
                State::Ready | State::Failed => {}
            }
        }
        let this = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            while let Some(this) = this.upgrade() {
                this.sweep(now_ms());
                drop(this);
                tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
            }
        });
    }

    /// Writes down a recording that is over.
    fn resume(self: &Arc<Self>, id: &str, length: u64) {
        let _ = self.store.change(id, |m| {
            m.secs = secs(length as usize);
            (m.state, m.trouble) = (State::Transcribing, None);
        });
        let (this, key) = (self.clone(), id.to_string());
        self.employ(id, Doing::Transcribing, async move { this.accompany(&key, None, watch::channel(Some(length)).1).await });
        self.tell(News::Changed(id.into()));
    }

    /// Deletes sounds that have been kept long enough.
    fn sweep(&self, now: u64) {
        let Some(days) = self.settings.read().meetings.keep_audio_days else { return };
        let age = u64::from(days) * 24 * 3600 * 1000;
        for m in self.store.all() {
            if m.state == State::Ready && m.started + (m.secs * 1000.0) as u64 + age < now {
                if let Some(path) = self.store.sound(&m.id) {
                    log::info!("meeting {}: deleting the sound", m.id);
                    let _ = std::fs::remove_file(path);
                    self.tell(News::Changed(m.id));
                }
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // What the user does with a meeting
    // -----------------------------------------------------------------------------------------

    pub fn list(&self) -> Vec<Brief> {
        let brief = |m: Meeting| Brief {
            open: m.summary.as_ref().map_or(0, |s| s.actions.iter().filter(|a| !a.done).count()),
            overview: m.summary.map(|s| s.overview).unwrap_or_default(),
            trouble: m.trouble.is_some(),
            id: m.id,
            started: m.started,
            secs: m.secs,
            kind: m.kind,
            state: m.state,
            title: m.title,
            people: m.people,
        };
        self.store.all().into_iter().map(brief).collect()
    }

    pub fn view(&self, id: &str) -> Result<View> {
        let (meeting, t) = (self.store.get(id)?, self.store.transcript(id));
        let mut spoken: HashMap<u32, f32> = HashMap::new();
        let mut lines = t.lines.clone();
        for l in &mut lines {
            l.speaker = l.speaker.and_then(|s| t.person(s)).map(|p| p.id);
            if let Some(s) = l.speaker {
                *spoken.entry(s).or_default() += l.end - l.start;
            }
        }
        let person = |p: &Speaker| Person { id: p.id, label: p.label(), known: !p.name.is_empty(), me: p.me, secs: spoken.get(&p.id).copied().unwrap_or(0.0) };
        Ok(View {
            lines,
            speakers: t.people().into_iter().map(person).collect(),
            written: t.done as f32 / speech::RATE as f32,
            sound: self.store.sound(id).is_some(),
            work: self.work.lock().get(id).map(|w| w.progress.clone()),
            headings: export::headings(meeting.summary.as_ref().map_or("en", |s| &s.language)),
            meeting,
        })
    }

    pub async fn delete(self: &Arc<Self>, id: &str) -> Result<()> {
        if self.session.lock().as_ref().is_some_and(|s| s.id == id) {
            self.stop().await;
        }
        if let Some(w) = self.work.lock().remove(id) {
            w.task.abort();
        }
        self.store.remove(id)?;
        self.tell(News::Changed(id.into()));
        Ok(())
    }

    pub fn delete_sound(&self, id: &str) -> Result<()> {
        self.store.get(id)?;
        if let Some(path) = self.store.sound(id) {
            std::fs::remove_file(path)?;
        }
        self.tell(News::Changed(id.into()));
        Ok(())
    }

    /// Changes a meeting on behalf of the user.
    fn edit<R>(&self, id: &str, f: impl FnOnce(&mut Meeting) -> R) -> Result<R> {
        let result = self.store.change(id, f)?;
        self.write_file(id, false);
        self.tell(News::Changed(id.into()));
        Ok(result)
    }

    pub fn rename(&self, id: &str, title: &str) -> Result<()> {
        let title = title.trim();
        // Without a title of their own, the next record brings one again.
        self.edit(id, |m| (m.title, m.titled) = (title.into(), !title.is_empty()))
    }

    pub fn set_notes(&self, id: &str, notes: String) -> Result<()> {
        self.edit(id, |m| m.notes = notes)
    }

    pub fn set_done(&self, id: &str, action: usize, done: bool) -> Result<()> {
        self.edit(id, |m| {
            if let Some(a) = m.summary.as_mut().and_then(|s| s.actions.get_mut(action)) {
                a.done = done;
            }
        })
    }

    /// Replaces the record with one the user has changed.
    pub fn set_summary(&self, id: &str, summary: Summary) -> Result<()> {
        if self.store.get(id)?.state == State::Summarizing {
            bail!("The record is being written at the moment.");
        }
        self.edit(id, |m| (m.summary, m.edited) = (Some(summary), true))
    }

    /// Changes who is who, and lets the record follow.
    fn identify(&self, id: &str, f: impl FnOnce(&mut Transcript)) -> Result<()> {
        let before = self.store.transcript(id).labels();
        self.store.rewrite(id, f)?;
        let now = self.store.transcript(id);
        let changed: Vec<(String, String)> = before
            .into_iter()
            .filter_map(|(who, old)| Some((old, now.person(who)?.label())))
            .filter(|(old, new)| old != new)
            .collect();
        self.edit(id, |m| {
            for (old, new) in &changed {
                if let Some(s) = &mut m.summary {
                    s.rename(old, new);
                }
                if !m.titled {
                    m.title = summary::rename_in(&m.title, old, new);
                }
            }
        })
    }

    /// Gives a speaker a name. If it is somebody else's in this meeting, the two are one person.
    pub fn name_speaker(&self, id: &str, speaker: u32, name: &str) -> Result<()> {
        let name = name.trim();
        self.identify(id, |t| {
            let Some(who) = t.person(speaker).map(|p| p.id) else { return };
            let same = |p: &&Speaker| p.id != who && p.label().to_lowercase() == name.to_lowercase();
            let other = t.people().into_iter().find(same).map(|p| p.id);
            match other {
                Some(other) => t.merge(who, other),
                None => {
                    if let Some(s) = t.speakers.iter_mut().find(|s| s.id == who) {
                        (s.name, s.named) = (name.into(), !name.is_empty());
                    }
                }
            }
        })
    }

    /// One of the voices is the user.
    pub fn this_is_me(&self, id: &str, speaker: u32) -> Result<()> {
        let name = self.settings.read().meetings.my_name.trim().to_string();
        self.identify(id, |t| {
            let Some(who) = t.person(speaker).map(|p| p.id) else { return };
            for s in &mut t.speakers {
                s.me = s.id == who;
                if s.me && !name.is_empty() {
                    (s.name, s.named) = (name.clone(), true);
                }
            }
        })
    }

    /// The model heard the wrong person: these lines are someone else's, or a new person's.
    pub fn reassign(&self, id: &str, lines: std::ops::Range<usize>, speaker: Option<u32>) -> Result<()> {
        self.store.rewrite(id, |t| {
            let who = speaker.unwrap_or_else(|| {
                let id = t.next_id();
                t.speakers.push(Speaker { id, ..Default::default() });
                id
            });
            let count = t.lines.len();
            for l in &mut t.lines[lines.start.min(count)..lines.end.min(count)] {
                l.speaker = Some(who);
            }
        })?;
        self.edit(id, |_| ())
    }

    /// Corrects a word wherever it was misheard.
    pub fn replace(&self, id: &str, from: &str, to: &str) -> Result<usize> {
        let (from, to) = (from.trim(), to.trim());
        if from.is_empty() || to.is_empty() {
            bail!("Nothing to replace.");
        }
        let mut count = 0;
        let mut fix = |text: &mut String| {
            let new = summary::rename_in(text, from, to);
            if new != *text {
                count += 1;
                *text = new;
            }
        };
        self.store.rewrite(id, |t| t.lines.iter_mut().for_each(|l| fix(&mut l.text)))?;
        self.edit(id, |m| {
            fix(&mut m.title);
            if let Some(s) = &mut m.summary {
                s.rename(from, to);
            }
        })?;
        Ok(count)
    }

    /// Writes the record again, with another template or other wishes.
    pub fn summarize(self: &Arc<Self>, id: &str, template: Option<String>, wishes: Option<String>) -> Result<()> {
        let m = self.store.get(id)?;
        if matches!(m.state, State::Recording | State::Transcribing) {
            bail!("The meeting isn't written down yet.");
        }
        if m.state == State::Failed {
            return self.retry(id);
        }
        self.store.change(id, |m| {
            if let Some(t) = template {
                m.template = t;
            }
            if let Some(w) = wishes {
                m.wishes = w;
            }
            (m.state, m.trouble) = (State::Summarizing, None);
        })?;
        let (this, key) = (self.clone(), id.to_string());
        self.employ(id, Doing::Writing, async move {
            if let Err(e) = this.sum_up(&key).await {
                log::error!("meeting {key}: {e:#}");
            }
        });
        self.tell(News::Changed(id.into()));
        Ok(())
    }

    /// Tries again after something went wrong.
    pub fn retry(self: &Arc<Self>, id: &str) -> Result<()> {
        let m = self.store.get(id)?;
        let dir = self.store.dir(id);
        let length = m.kind.tracks().iter().map(|t| t.len(&dir)).min().unwrap_or(0);
        if matches!(m.state, State::Failed | State::Transcribing) && length > 0 {
            self.resume(id, length.min(samples(m.secs) as u64));
            return Ok(());
        }
        if self.store.transcript(id).lines.is_empty() {
            bail!("There is nothing left of the recording.");
        }
        if m.state == State::Failed {
            self.store.change(id, |m| m.state = State::Ready)?;
        }
        self.summarize(id, None, None)
    }

    /// Answers a question about a meeting and keeps both.
    pub async fn ask(&self, id: &str, question: &str) -> Result<String> {
        let (settings, meeting, transcript) = (self.settings(), self.store.get(id)?, self.store.transcript(id));
        if transcript.lines.is_empty() {
            bail!("Nothing of this meeting is written down yet.");
        }
        let m = &settings.meetings;
        let record = self.document(&meeting, &transcript, false, |d| d.markdown());
        let input = Input {
            transcript: &transcript,
            started: meeting.started,
            computer: meeting.kind == Kind::Computer,
            notes: &meeting.notes,
            template_id: "",
            template: "",
            instructions: "",
            language: &m.record_language,
            terms: "",
        };
        let before: Vec<(String, String)> = meeting.asked.iter().rev().take(6).rev().map(|a| (a.question.clone(), a.answer.clone())).collect();
        let writer = Writer::new(&self.llm, &settings.providers, &m.llm, false);
        let answer = writer.answer(&input, &record, &before, question).await?;
        self.store.change(id, |m| m.asked.push(Asked { question: question.into(), answer: answer.clone() }))?;
        self.tell(News::Changed(id.into()));
        Ok(answer)
    }

    pub fn forget_answer(&self, id: &str, index: usize) -> Result<()> {
        self.edit(id, |m| {
            if index < m.asked.len() {
                m.asked.remove(index);
            }
        })
    }

    /// Brings in a recording made with something else. `source` writes it as 16 kHz samples to
    /// the function it gets. Takes a while.
    pub fn import(self: &Arc<Self>, title: &str, started: u64, source: impl FnOnce(import::Out) -> Result<()>) -> Result<String> {
        let meeting = Meeting { started, kind: Kind::File, state: State::Transcribing, title: title.into(), ..Default::default() };
        let id = self.store.add(meeting)?.id;
        let mut length = 0;
        let copied = (|| {
            let mut file = std::io::BufWriter::new(crate::files::private(&Track::Mic.path(&self.store.dir(&id)))?);
            source(&mut |pcm: &[f32]| {
                length += pcm.len();
                pcm.iter().try_for_each(|v| file.write_all(&((v.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes()))
            })?;
            file.flush()?;
            if length < samples(1.0) { Err(anyhow!("There is no sound in this file.")) } else { Ok(()) }
        })();
        if let Err(e) = copied {
            let _ = self.store.remove(&id);
            return Err(e);
        }
        self.resume(&id, length as u64);
        Ok(id)
    }

    // -----------------------------------------------------------------------------------------
    // Documents
    // -----------------------------------------------------------------------------------------

    fn document<R>(&self, m: &Meeting, t: &Transcript, everything: bool, f: impl FnOnce(&Document) -> R) -> R {
        f(&Document {
            title: if m.title.is_empty() { "Meeting" } else { &m.title },
            started: m.started,
            secs: m.secs,
            summary: m.summary.as_ref(),
            notes: if everything { &m.notes } else { "" },
            transcript: everything.then_some(t),
            people: t.people().iter().map(|p| p.label()).collect(),
        })
    }

    /// The record as Markdown and HTML; with `everything` also the notes and the transcript.
    pub fn documents(&self, id: &str, everything: bool) -> Result<(String, String)> {
        let (m, t) = (self.store.get(id)?, self.store.transcript(id));
        Ok(self.document(&m, &t, everything, |d| (d.markdown(), d.html())))
    }

    /// Only what was said, as text.
    pub fn spoken(&self, id: &str) -> Result<String> {
        let (m, t) = (self.store.get(id)?, self.store.transcript(id));
        let bare = Meeting { summary: None, notes: String::new(), ..m };
        Ok(self.document(&bare, &t, true, |d| d.markdown()))
    }

    pub fn file_name(&self, id: &str) -> Result<String> {
        let m = self.store.get(id)?;
        Ok(export::file_name(if m.title.is_empty() { "Meeting" } else { &m.title }, m.started) + ".md")
    }

    /// Keeps the Markdown file up to date, if the user wants one. `new`: it may not exist yet.
    fn write_file(&self, id: &str, new: bool) {
        let folder = self.settings.read().meetings.folder.trim().to_string();
        let write = || -> Result<()> {
            let m = self.store.get(id)?;
            let path = match &m.file {
                Some(p) if p.is_file() => p.clone(),
                _ if new && !folder.is_empty() => free_path(Path::new(&folder), &self.file_name(id)?),
                _ => return Ok(()),
            };
            let (markdown, _) = self.documents(id, true)?;
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&path, markdown)?;
            self.store.change(id, |m| m.file = Some(path))
        };
        if let Err(e) = write() {
            log::error!("meeting {id}: the Markdown file could not be written: {e:#}");
        }
    }
}

/// Whether a recording goes on without anybody being there, and where it should have ended.
fn forgotten(book: &Transcript, available: u64, quiet_minutes: u32) -> Option<(Why, Option<u64>)> {
    let heard = book.lines.last().map_or(0.0, |l| l.end);
    // What isn't written down yet may have words in it.
    let quiet = secs(book.done as usize) - heard;
    if quiet_minutes > 0 && quiet > quiet_minutes as f32 * 60.0 {
        Some((Why::Quiet, Some(samples(heard + 5.0) as u64)))
    } else {
        (secs(available as usize) > LONGEST).then_some((Why::TooLong, None))
    }
}

/// A path in `folder` that isn't somebody else's file.
fn free_path(folder: &Path, name: &str) -> PathBuf {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, "md"));
    (1..).map(|n| folder.join(if n == 1 { name.to_string() } else { format!("{stem} {n}.{extension}") })).find(|p| !p.exists()).expect("endless")
}

/// Loudness for a meter: what is quiet but there should be seen.
fn loudness(level: f32) -> f32 {
    let db = 20.0 * level.max(1e-6).log10();
    ((db + 60.0) / 50.0).clamp(0.0, 1.0)
}

/// An error the way the user should see it.
pub fn trouble(e: &anyhow::Error) -> Trouble {
    let fix = if let Some(p) = e.downcast_ref::<chatgpt::Problem>() {
        Some(match p {
            chatgpt::Problem::UsageLimit => "usage",
            chatgpt::Problem::SignedOut | chatgpt::Problem::PlanOff => "chatgpt",
            // Signing in again wouldn't change that.
            chatgpt::Problem::NotEligible => "models",
        })
    } else if e.downcast_ref::<Refused>().is_some_and(Refused::needs_settings) {
        Some("models")
    } else {
        None
    };
    Trouble { text: format!("{e:#}"), fix: fix.map(Into::into) }
}
