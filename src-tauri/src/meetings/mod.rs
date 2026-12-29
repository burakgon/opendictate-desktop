//! Meetings: recording them, writing down who said what, and summing them up.
//!
//! The transcript is written while the meeting is still going on, so the record is there soon
//! after it ends. Everything is on disk at all times: when the network fails, the model is wrong
//! or the computer crashes, the recording is still there and the work goes on from where it was.

pub mod across;
#[cfg_attr(target_os = "windows", allow(dead_code))]
pub mod ask;
pub mod calls;
pub mod capture;
pub mod commands;
pub mod echo;
pub mod export;
pub(crate) mod flac;
pub mod import;
#[cfg(test)]
mod rehearsal;
mod sound;
pub mod speech;
pub mod store;
pub mod stt;
pub mod summary;
#[cfg(test)]
mod tests;
pub mod transcribe;
pub mod translate;

use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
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
    summary::{Input, Notebook, Step, Summary, Template, Writer, Written},
    transcribe::{Line, Memory, Piece, Scribe, Speaker, Transcript, ME},
};
use crate::{
    chatgpt, files,
    history::now_ms,
    llm::Llm,
    providers::{offline, passing, Endpoint, Refused},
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
    /// The transcript is there, and nobody is to write a record.
    Heard(String),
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
    /// Others take part through the computer.
    pub call: bool,
    pub company: bool,
    pub secs: f32,
    pub paused: bool,
    pub muted: bool,
    /// How loud the microphone and the computer are, 0 to 1.
    pub mic: f32,
    pub system: f32,
    pub problem: Option<Trouble>,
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
    /// Who speaks when, see [`Transcript::print`], and how loud it is there, see [`sound::keep`].
    pub voices: String,
    pub levels: String,
    /// How far it is written down, 0 to 1. Nothing while it waits for others.
    pub part: Option<f32>,
}

/// A meeting that was deleted, and for how many days it can still be brought back.
#[derive(Debug, Clone, Serialize)]
pub struct Gone {
    pub brief: Brief,
    pub days: u64,
}

/// What goes into the files somebody saves meetings as.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct How {
    pub end: export::End,
    pub parts: export::Parts,
    /// The transcript in this language, if it was translated.
    pub language: Option<String>,
}
impl How {
    fn is_sound(&self) -> bool {
        use export::End;
        matches!(self.end, End::Wav | End::Mp3 | End::Flac | End::M4a)
    }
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
    /// What the user is called in it, also when they only listened.
    pub me: Option<String>,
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
    company: bool,
    /// Why only the microphone is recorded.
    deaf: Option<Trouble>,
    recording: Recording,
    /// The length, once it is over.
    end: watch::Sender<Option<u64>>,
}

/// The record as it was before a new one is written, and the draft of that.
#[derive(Default)]
struct Earlier {
    record: Summary,
    draft: Option<Summary>,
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
    notebook: Notebook,
    /// Questions that are being answered.
    asking: AtomicUsize,
    /// Files are read and written down one after the other.
    queue: tokio::sync::Semaphore,
}

/// Is counted for as long as it lives.
struct Counted<'a>(&'a AtomicUsize);

impl<'a> Counted<'a> {
    fn among(count: &'a AtomicUsize) -> Self {
        count.fetch_add(1, Ordering::Relaxed);
        Self(count)
    }
}

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Nobody meets for longer; somebody forgot about it.
const LONGEST: f32 = 8.0 * 3600.0;
/// So long a deleted meeting can be brought back.
const DAYS: u64 = 30;
const DAY: u64 = 24 * 3600 * 1000;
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
            notebook: Notebook::default(),
            asking: AtomicUsize::new(0),
            queue: tokio::sync::Semaphore::new(1),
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
        let call = live.call.load(Ordering::Relaxed);
        Some(Now {
            id: s.id.clone(),
            call,
            company: s.company,
            secs: live.written.load(Ordering::Relaxed) as f32 / speech::RATE as f32,
            paused: live.paused.load(Ordering::Relaxed),
            muted: live.muted.load(Ordering::Relaxed),
            mic: loudness(live.level(Track::Mic)),
            system: loudness(live.level(Track::System)),
            // In a room nobody misses the computer.
            problem: live.problem().map(|text| Trouble { text, ..Default::default() }).or_else(|| s.deaf.clone().filter(|_| call)),
        })
    }

    /// Starts recording and returns the new meeting's id.
    /// Records the microphone and what the computer plays. `deaf`: why the computer can't be heard
    /// here; then it is only the microphone.
    pub async fn start(self: &Arc<Self>, kind: Kind, deaf: Option<Trouble>) -> Result<String> {
        let _turn = self.turn.lock().await;
        if self.recording() {
            bail!("A meeting is being recorded already.");
        }
        let settings = self.settings();
        let meeting = self.store.add(Meeting { started: now_ms(), kind, state: State::Recording, ..Default::default() })?;
        let id = meeting.id;
        self.store.rewrite(&id, |t| *t = blank(kind, &settings))?;
        let begun = {
            let (dir, microphone) = (self.store.dir(&id), settings.audio.input_device.clone());
            let this = Arc::downgrade(self);
            // Called on the recording's own thread, which `stop` waits for.
            let broke = move |e: anyhow::Error| {
                let Some(this) = this.upgrade() else { return };
                tauri::async_runtime::spawn(async move {
                    if let Some(id) = this.end(Why::Broken, None).await {
                        let trouble = Trouble { text: in_words(&e), ..Default::default() };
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
        *self.session.lock() = Some(Session { id: id.clone(), company: false, deaf, recording, end });
        let (this, key) = (self.clone(), id.clone());
        self.employ(&id, Doing::Transcribing, async move { this.accompany(&key, Some(live), over).await });
        self.tick(id.clone());
        self.look_around(id.clone());
        self.tell(News::Started(id.clone()));
        Ok(id)
    }

    /// Looks whether an app is in a call while the recording runs, until one was seen.
    fn look_around(self: &Arc<Self>, id: String) {
        let this = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            // One look alone may be a mistake.
            let mut before = false;
            loop {
                let look = || capture::replaying(Track::System) || calls::in_call() == Some(true);
                let now = tokio::task::spawn_blocking(look).await.unwrap_or(false);
                let Some(this) = this.upgrade() else { return };
                let Some(live) = this.session.lock().as_ref().filter(|s| s.id == id).map(|s| s.recording.live.clone()) else { return };
                if now && before {
                    log::info!("meeting {id}: an app is in a call");
                    let _ = this.store.change(&id, |m| m.call = true);
                    live.call.fetch_or(calls::CERTAIN || this.is_call(&id), Ordering::Relaxed);
                    this.tell(News::Changed(id));
                    return;
                }
                before = now;
                drop(this);
                tokio::time::sleep(if cfg!(test) { Duration::from_millis(20) } else { calls::EVERY }).await;
            }
        });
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
        if !self.work.lock().contains_key(&id) {
            self.resume(&id, length);
        }
        self.tell(News::Stopped(id.clone(), why));
        Some(id)
    }

    /// Ends the recording and forgets it.
    pub async fn discard(self: &Arc<Self>) -> Option<String> {
        let id = self.stop().await?;
        self.lay_down(&id);
        let _ = self.store.remove(&id);
        self.tell(News::Changed(id.clone()));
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
            self.leave(id, State::Failed, trouble(&e));
        }
    }

    /// The work on a meeting ends here, and this is why. That holds even if it can't be saved.
    fn leave(&self, id: &str, state: State, trouble: Trouble) {
        let writing = self.store.get(id).is_ok_and(|m| m.state == State::Transcribing);
        if !(writing && self.go_back(id, &trouble)) {
            let _ = self.store.change(id, |m| (m.state, m.trouble) = (state, Some(trouble)));
        }
        if self.store.get(id).is_ok() {
            self.tell(News::Stuck(id.into()));
        }
    }

    /// Nothing came of writing a meeting down once more, so it is again what it was before. `false`: it was the first time.
    fn go_back(&self, id: &str, trouble: &Trouble) -> bool {
        if !self.store.is_aside(id) {
            return false;
        }
        // What was read from the sound that is kept isn't needed for anything else.
        sound::drop_tracks(&self.store.dir(id));
        let text = format!("It couldn’t be transcribed again, so nothing has changed. {}", trouble.text);
        self.store.bring_back(id, Trouble { text, again: true, ..trouble.clone() }).unwrap_or_else(|e| {
            log::error!("meeting {id}: what was there before is still put aside: {e:#}");
            false
        })
    }

    /// Does something that has to be saved. While the disk is full, it tries again and again.
    async fn insist<R>(&self, id: &str, f: impl Fn() -> Result<R>) -> Result<R> {
        let mut tries = 0u32;
        loop {
            match f() {
                Err(e) if e.is::<std::io::Error>() => {
                    tries += 1;
                    log::warn!("meeting {id}, attempt {tries}: {e:#}");
                    self.progress(id, |p| p.hitch = Some(trouble(&e)));
                    tokio::time::sleep(Duration::from_secs_f64((PAUSE * f64::from(tries)).min(45.0))).await;
                }
                done => {
                    self.progress(id, |p| p.hitch = None);
                    return done;
                }
            }
        }
    }

    fn scribe(&self, id: &str) -> Result<Scribe> {
        let (settings, meeting) = (self.settings(), self.store.get(id)?);
        let m = &settings.meetings;
        let mut terms = settings.terms();
        let book = self.store.transcript(id);
        let names = book.speakers.iter().filter(|s| s.named).map(|s| s.name.as_str());
        for term in names.chain([m.my_name.trim()]).chain(book.corrected.iter().map(|(_, right)| right.as_str())) {
            if !term.is_empty() && !terms.iter().any(|t| t == term) {
                terms.push(term.into());
            }
        }
        Ok(Scribe {
            http: self.llm.http.clone(),
            endpoint: Arc::new(Endpoint::resolve(&settings.providers, &m.stt.provider)?),
            model: m.stt.model.clone(),
            language: settings.language(true).map(String::from),
            terms: Arc::new(terms),
            dir: self.store.dir(id),
            computer: meeting.kind == Kind::Computer,
            call: meeting.call,
            company: meeting.company,
            memory: Arc::default(),
        })
    }

    /// Follows the recording and writes down one piece after the other.
    async fn write_down(self: &Arc<Self>, id: &str, live: Option<Arc<Live>>, mut over: watch::Receiver<Option<u64>>) -> Result<()> {
        // Rounds that led to nothing: all of them, and those that were the provider's fault.
        let (mut rounds, mut failures) = (0u32, 0u32);
        // What has been written down, and paid for, but could not be saved.
        let mut unsaved: Option<Piece> = None;
        let memory = Arc::new(Memory::default());
        let mut ended = false;
        loop {
            let end = *over.borrow_and_update();
            if end.is_some() && !ended {
                // Whatever went wrong in the meantime: now it gets all the patience there is.
                (ended, rounds, failures) = (true, 0, 0);
            }
            let available = end.or_else(|| live.as_ref().map(|l| l.written.load(Ordering::Relaxed))).unwrap_or(0);
            let book = self.store.transcript(id);
            // Everything that can be changed in the settings may be the solution to a problem.
            let step = match (unsaved.take(), self.scribe(id)) {
                (Some(piece), _) => Ok(Some(piece)),
                (None, Ok(scribe)) => Scribe { memory: memory.clone(), ..scribe }.step(&book, available, end.is_some()).await,
                (None, Err(e)) => Err(e),
            };
            let step = step.and_then(|piece| {
                let Some(piece) = piece else { return Ok(None) };
                let saved = self.store.rewrite(id, |t| {
                    piece.clone().add_to(t);
                    t.done
                });
                saved.map(Some).inspect_err(|_| unsaved = Some(piece))
            });
            let pause = match step {
                Ok(Some(done)) => {
                    (rounds, failures) = (0, 0);
                    if let Some(live) = &live {
                        live.call.fetch_or(self.is_call(id), Ordering::Relaxed);
                    }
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
                    // Not if it was deleted.
                    self.store.get(id)?;
                    rounds += 1;
                    log::warn!("meeting {id}, attempt {rounds}: {e:#}");
                    // Without a connection, or with a full disk, it waits for as long as it takes.
                    if !offline(&e) && unsaved.is_none() {
                        failures += 1;
                        let hopeless = e.downcast_ref::<Refused>().is_some_and(Refused::needs_settings);
                        if end.is_some() && (hopeless || failures >= if passing(&e) { 12 } else { 4 }) {
                            return Err(e);
                        }
                    }
                    self.progress(id, |p| p.hitch = Some(trouble(&e)));
                    // Every try may cost something.
                    let longest = if failures > 8 && end.is_none() { 240.0 } else { 45.0 };
                    Some((PAUSE * f64::from(rounds)).min(longest))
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
        let settles = self.is_call(id) && !self.store.get(id)?.company;
        let tidy = |t: &mut Transcript| {
            if settles {
                t.settle();
            }
            t.drop_strays();
        };
        self.insist(id, || self.store.rewrite(id, tidy)).await?;
        let (meeting, book) = (self.store.get(id)?, self.store.transcript(id));
        if book.lines.is_empty() && book.voices > 0.0 {
            // The sound stays as it is, for another try.
            return Err(Unheard.into());
        }
        if book.lines.is_empty() && self.store.is_aside(id) {
            bail!("Nobody was heard this time.");
        }
        self.store.let_go(id);
        self.keep_sound(id).await;
        if !book.lines.is_empty() {
            return self.sum_up(id).await;
        }
        if meeting.secs < MISTAKE && meeting.notes.is_empty() {
            log::info!("meeting {id}: nothing in it");
            return self.store.remove(id);
        }
        self.leave(id, State::Ready, Trouble { text: "Nobody was heard in this recording.".into(), ..Default::default() });
        Ok(())
    }

    /// Turns the recording into one compact file, or deletes it if that is what the user wants.
    async fn keep_sound(&self, id: &str) {
        let (dir, days) = (self.store.dir(id), self.settings.read().meetings.keep_audio_days);
        let Ok(meeting) = self.store.get(id) else { return };
        let work = move || -> Result<String> {
            let tracks = meeting.kind.tracks();
            let total = samples(meeting.secs) as u64;
            if days == Some(0) {
                // It goes, whatever becomes of the picture of it.
                let levels = sound::listen(&dir, tracks, total);
                sound::drop_tracks(&dir);
                return levels;
            }
            let levels = sound::keep(&dir, tracks, total)?;
            sound::drop_tracks(&dir);
            Ok(levels)
        };
        match tokio::task::spawn_blocking(work).await.map_err(Into::into).and_then(|r| r) {
            Ok(levels) => {
                let _ = self.store.change(id, |m| m.levels = levels).inspect_err(|e| log::warn!("meeting {id}: {e:#}"));
            }
            Err(e) => log::error!("meeting {id}: the sound could not be stored: {e:#}"),
        }
    }

    /// Makes up for what is missing to draw the meetings of older versions: who speaks when, and
    /// how loud it is.
    fn draw_older(&self) {
        for m in self.store.all().into_iter().filter(|m| matches!(m.state, State::Ready | State::Failed)) {
            let sound = self.store.sound(&m.id).filter(|_| m.levels.is_empty());
            if sound.is_none() && (m.people.is_empty() || !m.voices.is_empty()) {
                continue;
            }
            let levels = sound.and_then(|path| sound::levels(&path, samples(m.secs) as u64).inspect_err(|e| log::warn!("meeting {}: {e:#}", m.id)).ok());
            let drawn = self.store.revise(&m.id, |_, m| m.levels = levels.unwrap_or_else(|| std::mem::take(&mut m.levels)));
            if drawn.is_ok() {
                self.tell(News::Changed(m.id));
            }
        }
    }

    pub fn templates(&self) -> Vec<Template> {
        let own = self.settings.read().meetings.templates.clone();
        summary::templates().into_iter().chain(own).collect()
    }

    /// Writes the record. Problems don't make the transcript worthless, so they are only noted.
    async fn sum_up(self: &Arc<Self>, id: &str) -> Result<()> {
        let earlier = Mutex::new(Earlier::default());
        let again = self.store.get(id)?.summary.is_some();
        let mut tries = 0;
        loop {
            // That may also be chosen while it waits for a connection.
            if self.settings.read().meetings.llm.is_nobody() {
                self.insist(id, || self.store.change(id, |m| (m.state, m.trouble) = (State::Ready, None))).await?;
                self.write_file(id, true);
                self.tell(News::Heard(id.into()));
                return Ok(());
            }
            let Err(e) = self.compose(id, &earlier).await else {
                self.tell(News::Written(id.into()));
                return Ok(());
            };
            tries += 1;
            // It waits for a connection, but not for long when there is a record already.
            if offline(&e) && (tries < 4 || !again) {
                self.progress(id, |p| p.hitch = Some(trouble(&e)));
                tokio::time::sleep(Duration::from_secs((5 * tries).min(45))).await;
                continue;
            }
            log::error!("meeting {id}: no record: {e:#}");
            self.leave(id, State::Ready, trouble(&e));
            return Ok(());
        }
    }

    /// One attempt at the record.
    async fn compose(&self, id: &str, earlier: &Mutex<Earlier>) -> Result<()> {
        let (settings, transcript) = (self.settings(), self.store.transcript(id));
        let _ = self.store.change(id, |m| (m.state, m.trouble) = (State::Summarizing, None));
        let meeting = self.store.get(id)?;
        let m = &settings.meetings;
        let templates = self.templates();
        let (auto, kinds) = (&templates[0], &templates[1..]);
        let wanted = [&meeting.template, &m.template].into_iter().find_map(|id| templates.iter().find(|t| t.id == *id)).unwrap_or(auto);
        let wishes = [m.instructions.trim(), meeting.wishes.trim()].join("\n");
        let mut terms = settings.terms();
        terms.extend(transcript.corrected.iter().map(|(_, right)| right.clone()));
        terms.extend(Some(m.my_name.trim().to_string()).filter(|n| !n.is_empty()));
        let input = Input {
            transcript: &transcript,
            started: meeting.started,
            computer: self.is_call(id),
            notes: &meeting.notes,
            template_id: &wanted.id,
            template: &wanted.prompt,
            kinds: if wanted.id == auto.id { kinds } else { &[] },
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
        let writer = Writer::new(&self.llm, &settings.providers, &m.llm, m.reasoning, m.check, &self.notebook);
        let draft = |w| drop(self.accept(id, w, &transcript, earlier, true).inspect_err(|e| log::warn!("meeting {id}: {e:#}")));
        let written = writer.write(&input, progress, draft).await?;
        // It has been paid for.
        self.insist(id, || self.accept(id, written.clone(), &transcript, earlier, false)).await
    }

    /// Takes over what a model wrote about the transcript as it was in `basis`. Whatever the user
    /// has changed since then counts.
    fn accept(&self, id: &str, written: Written, basis: &Transcript, earlier: &Mutex<Earlier>, draft: bool) -> Result<()> {
        let Written { mut title, mut summary, names, .. } = written;
        let mut earlier = earlier.lock();
        if draft && earlier.draft.is_some() {
            // The user has one already, and may have ticked something off in it.
            return Ok(());
        }
        self.store.revise(id, |t, m| {
            let mut called: Vec<(String, String)> = Vec::new();
            for (who, label) in basis.labels() {
                let found = names.iter().find(|(w, _)| *w == who).map(|(_, name)| name);
                let Some(person) = t.person(who).cloned() else { continue };
                // Nobody gets a name that the user has given to somebody else.
                let free = |name: &&String| !person.named && !t.people().iter().any(|p| p.id != person.id && p.name.to_lowercase() == name.to_lowercase());
                let name = found.filter(free);
                if let (Some(name), false) = (name, draft) {
                    t.speakers.iter_mut().filter(|s| s.id == person.id).for_each(|s| s.name.clone_from(name));
                }
                called.push((found.cloned().unwrap_or(label), name.cloned().unwrap_or_else(|| person.label())));
            }
            summary.rename(&called);
            title = summary::rename_in(&title, &called);
            for words in t.corrected.iter().map(std::slice::from_ref) {
                summary.rename(words);
                title = summary::rename_in(&title, words);
            }

            let now = m.summary.take().unwrap_or_default();
            if let Some(shown) = &earlier.draft {
                summary.keep_done(&earlier.record, |_| true);
                // What was ticked off in the draft, or not any more.
                summary.keep_done(&now, |i| shown.actions.get(i).is_some_and(|a| a.done != now.actions[i].done));
            } else {
                summary.keep_done(&now, |_| true);
            }
            if draft {
                *earlier = Earlier { record: now, draft: Some(summary.clone()) };
            } else {
                m.state = State::Ready;
            }
            if !m.titled && !title.is_empty() {
                m.title = title;
            }
            (m.summary, m.edited) = (Some(summary), false);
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
            self.go_on(m);
        }
        let older = self.clone();
        tauri::async_runtime::spawn_blocking(move || older.draw_older());
        let this = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            while let Some(this) = this.upgrade() {
                this.sweep(now_ms());
                drop(this);
                tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
            }
        });
    }

    /// Takes up the work on a meeting where it was interrupted.
    fn go_on(self: &Arc<Self>, m: Meeting) {
        let (this, id, dir) = (self.clone(), m.id.clone(), self.store.dir(&m.id));
        let length = m.kind.tracks().iter().map(|t| t.len(&dir)).min().unwrap_or(0);
        let written = !matches!(m.state, State::Ready | State::Failed) && !self.store.transcript(&id).lines.is_empty();
        if m.state == State::Ready {
            // Nothing had been changed yet, or it was already what it had been before.
            self.store.let_go(&id);
        }
        match m.state {
            State::Transcribing if unread(&m) => self.read_again(m),
            State::Recording | State::Transcribing if length > 0 => {
                log::info!("meeting {id}: going on with it");
                // A recording that ended by itself may be shorter than its files.
                let length = if m.state == State::Transcribing { length.min(samples(m.secs) as u64) } else { length };
                self.resume(&id, length);
            }
            // It was being written down once more, and there is nothing left to go on with.
            State::Transcribing | State::Failed if self.store.is_aside(&id) => {
                let closed = || Trouble { text: "OpenDictate was closed in the middle of it.".into(), ..Default::default() };
                self.go_back(&id, &m.trouble.unwrap_or_else(closed));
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

    /// Writes down a recording that is over.
    fn resume(self: &Arc<Self>, id: &str, length: u64) {
        self.begin(id, length);
        let (this, key) = (self.clone(), id.to_string());
        self.employ(id, Doing::Transcribing, async move { this.accompany(&key, None, watch::channel(Some(length)).1).await });
        self.tell(News::Changed(id.into()));
    }

    /// The recording is there. Now it can be written down.
    fn begin(&self, id: &str, length: u64) {
        // If nothing was made out the last time, another model may do better.
        let _ = self.store.rewrite(id, |t| {
            if t.lines.is_empty() {
                (t.done, t.voices) = (0, 0.0);
            }
        });
        let _ = self.store.change(id, |m| {
            m.secs = secs(length as usize);
            (m.state, m.trouble, m.source) = (State::Transcribing, None, None);
        });
    }

    /// Deletes meetings that were deleted a while ago for good, and sounds that have been kept long enough.
    fn sweep(&self, now: u64) {
        if let Err(e) = self.store.forget(|m| m.deleted + DAYS * DAY <= now) {
            log::warn!("{e:#}");
        }
        let Some(days) = self.settings.read().meetings.keep_audio_days else { return };
        let old = |m: &Meeting| {
            let since = if m.added > 0 { m.added } else { m.started };
            m.state == State::Ready && since + (m.secs * 1000.0) as u64 + u64::from(days) * DAY < now
        };
        self.store.drop_deleted_sound(old);
        for m in self.store.all() {
            if old(&m) {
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

    fn brief(m: Meeting, part: Option<f32>) -> Brief {
        Brief {
            part,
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
            levels: sound::coarser(&m.levels, m.voices.len()),
            voices: m.voices,
        }
    }

    pub fn list(&self) -> Vec<Brief> {
        let work = self.work.lock();
        // Before its sound is read, it waits for others.
        let part = |m: &Meeting| (m.state == State::Transcribing && m.secs > 0.0).then(|| work.get(&m.id).and_then(|w| w.progress.done).unwrap_or(0.0));
        self.store.all().into_iter().map(|m| (part(&m), m)).map(|(part, m)| Self::brief(m, part)).collect()
    }

    /// Those that can still be brought back.
    pub fn deleted(&self) -> Vec<Gone> {
        let now = now_ms();
        let days = |m: &Meeting| (m.deleted + DAYS * DAY).saturating_sub(now).div_ceil(DAY).max(1);
        self.store.deleted().into_iter().map(|m| Gone { days: days(&m), brief: Self::brief(m, None) }).collect()
    }

    pub fn restore(self: &Arc<Self>, id: &str) -> Result<()> {
        let m = self.store.restore(id)?;
        // What was being done when it was deleted is done now.
        self.go_on(m);
        self.tell(News::Changed(id.into()));
        Ok(())
    }

    /// Deletes one of them for good, or all.
    pub fn forget(&self, id: Option<&str>) -> Result<()> {
        self.store.forget(|m| id.is_none_or(|id| m.id == id))?;
        self.tell(News::Changed(id.unwrap_or_default().into()));
        Ok(())
    }

    pub fn view(&self, id: &str) -> Result<View> {
        let (mut meeting, t) = (self.store.get(id)?, self.store.transcript(id));
        meeting.call = meeting.kind == Kind::Computer && t.is_call(meeting.call);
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
            me: t.speakers.iter().find(|s| s.me).map(Speaker::label),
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
        self.lay_down(id);
        let mut done = self.store.discard(id, now_ms());
        // Windows moves nothing that is still open, and what worked on it may need a moment to stop.
        let mut patience = if cfg!(windows) { 30 } else { 0 };
        while done.is_err() && patience > 0 {
            patience -= 1;
            tokio::time::sleep(Duration::from_millis(200)).await;
            done = self.store.discard(id, now_ms());
        }
        if let Err(e) = done {
            // It is still there, and so is what was to be done for it.
            if let Ok(m) = self.store.get(id) {
                self.go_on(m);
            }
            return Err(e);
        }
        self.tell(News::Changed(id.into()));
        Ok(())
    }

    /// Nobody works on it any more.
    fn lay_down(&self, id: &str) {
        if let Some(w) = self.work.lock().remove(id) {
            w.task.abort();
        }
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
        let result = self.store.change(id, f);
        self.write_file(id, false);
        // Also when it could not be saved: the window shows what there is.
        self.tell(News::Changed(id.into()));
        result.map_err(|e| self.unsaved(id, e))
    }

    /// Says that a change isn't lost, although it could not be saved.
    fn unsaved(&self, id: &str, e: anyhow::Error) -> anyhow::Error {
        if self.store.is_saved(id) { e } else { anyhow!("{} OpenDictate keeps trying.", in_words(&e)) }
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
        self.store.revise(id, |t, m| {
            let before = t.labels();
            f(t);
            let called: Vec<(String, String)> = before.into_iter().filter_map(|(who, old)| Some((old, t.person(who)?.label()))).collect();
            if let Some(s) = &mut m.summary {
                s.rename(&called);
            }
            if !m.titled {
                m.title = summary::rename_in(&m.title, &called);
            }
        })?;
        self.edit(id, |_| ())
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

    /// Others took part through the computer.
    fn is_call(&self, id: &str) -> bool {
        self.store.get(id).is_ok_and(|m| m.kind == Kind::Computer && self.store.transcript(id).is_call(m.call))
    }

    /// Not only the user sits at the microphone, although it is a call. What is written down so far
    /// passes for the user's words, so it is listened to again, and the voices are told apart.
    pub fn tell_apart(self: &Arc<Self>, id: &str) -> Result<()> {
        let running = {
            let mut session = self.session.lock();
            session.as_mut().filter(|s| s.id == id).map(|s| {
                s.company = true;
                (s.recording.live.clone(), s.end.subscribe())
            })
        };
        let Some((live, over)) = running else { return self.listen_again(id) };
        self.store.change(id, |m| m.company = true)?;
        let settings = self.settings();
        let (this, key) = (self.clone(), id.to_string());
        self.employ(id, Doing::Transcribing, async move {
            // Only now is nobody else writing in it any more.
            let begun = this.store.rewrite(&key, |t| *t = Transcript { corrected: std::mem::take(&mut t.corrected), ..blank(Kind::Computer, &settings) });
            match begun {
                Ok(()) => this.accompany(&key, Some(live), over).await,
                Err(e) => this.leave(&key, State::Failed, trouble(&e)),
            }
        });
        self.tell(News::Changed(id.into()));
        Ok(())
    }

    /// Writes a meeting down again from the sound that was kept, in which everybody is on one track. What is there is only
    /// given up for something better.
    pub fn listen_again(self: &Arc<Self>, id: &str) -> Result<()> {
        let Some(sound) = self.store.sound(id) else { bail!("The sound of this meeting was deleted.") };
        if self.work.lock().contains_key(id) {
            bail!("This meeting is being worked on. Try again in a moment.");
        }
        self.store.put_aside(id)?;
        self.store.rewrite(id, |t| *t = Transcript { corrected: std::mem::take(&mut t.corrected), ..Default::default() })?;
        // As if it were a file: should OpenDictate end while it is read, it begins again.
        self.store.change(id, |m| {
            (m.kind, m.source, m.secs) = (Kind::File, Some(sound), 0.0);
            (m.summary, m.edited, m.people, m.voices) = (None, false, vec![], String::new());
        })?;
        self.read_again(self.store.get(id)?);
        Ok(())
    }

    /// One of the voices is the user.
    pub fn this_is_me(&self, id: &str, speaker: u32) -> Result<()> {
        let mut name = self.settings.read().meetings.my_name.trim().to_string();
        let (meeting, call) = (self.store.get(id)?, self.is_call(id));
        self.identify(id, |t| {
            let Some(who) = t.person(speaker).map(|p| p.id) else { return };
            if call && !meeting.company {
                // The microphone is the user as well.
                return t.merge(who, ME);
            }
            // It was somebody else, then, who was taken for the user, and called like them.
            for s in t.speakers.iter_mut().filter(|s| s.me && s.id != who) {
                let old = std::mem::take(&mut s.name);
                (s.me, s.named) = (false, false);
                if name.is_empty() {
                    name = old;
                }
            }
            let same = t.people().into_iter().find(|p| p.id != who && !name.is_empty() && p.name.to_lowercase() == name.to_lowercase()).map(|p| p.id);
            if let Some(same) = same {
                t.merge(same, who);
            }
            for s in t.speakers.iter_mut().filter(|s| s.id == who) {
                s.me = true;
                if !name.is_empty() {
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

    /// What a line of the transcript says. Without a word in it, it stays as it was.
    pub fn set_line(&self, id: &str, line: usize, text: &str) -> Result<()> {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        self.store.rewrite(id, |t| match t.lines.get_mut(line) {
            Some(l) if !text.is_empty() => l.text = text,
            _ => {}
        })?;
        self.edit(id, |_| ())
    }

    /// Every line of the transcript in another language. What was translated once is kept.
    pub async fn translate(&self, id: &str, language: &str) -> Result<Vec<String>> {
        let _asking = Counted::among(&self.asking);
        let (settings, t) = (self.settings(), self.store.transcript(id));
        self.store.get(id)?;
        let texts: Vec<String> = t.lines.iter().map(|l| l.text.clone()).collect();
        let mut known = self.store.translations(id);
        let labels = t.labels();
        let who = |l: &Line| l.speaker.and_then(|s| t.person(s)).and_then(|p| labels.get(&p.id).cloned()).unwrap_or_default();
        let missing: Vec<(String, String)> = known.of(language, &texts).iter().zip(&t.lines).filter(|(k, _)| k.is_none()).map(|(_, l)| (who(l), l.text.clone())).collect();
        if !missing.is_empty() {
            if settings.meetings.llm.is_nobody() {
                return Err(translate::nobody());
            }
            let found = Mutex::new(Vec::new());
            let translator = translate::Translator { llm: &self.llm, providers: &settings.providers, model: &settings.meetings.llm };
            let done = translator
                .translate(language, &missing, |part, texts| found.lock().extend(part.iter().map(|(_, own)| own.clone()).zip(texts.iter().cloned())))
                .await;
            // What came before something went wrong has been paid for.
            known.languages.entry(language.into()).or_default().extend(found.into_inner());
            let _ = self.store.keep_translations(id, &known).inspect_err(|e| log::warn!("meeting {id}: {e:#}"));
            done?;
        }
        Ok(known.of(language, &texts).into_iter().zip(texts).map(|(k, own)| k.unwrap_or(own)).collect())
    }

    /// In how many places of the transcript and the record a word stands.
    pub fn places(&self, id: &str, word: &str) -> Result<usize> {
        let (mut m, t) = (self.store.get(id)?, self.store.transcript(id));
        let count = |text: &str| summary::places(text, word.trim()).count();
        Ok(t.lines.iter().map(|l| count(&l.text)).sum::<usize>() + count(&m.title) + m.summary.as_mut().map_or(0, |s| s.places(word.trim())))
    }

    /// Corrects a word wherever it was misheard, also in what is still to be written.
    pub fn replace(&self, id: &str, from: &str, to: &str) -> Result<usize> {
        let words = [(from.trim().to_string(), to.trim().to_string())];
        if words[0].0.is_empty() || words[0].1.is_empty() {
            bail!("Nothing to replace.");
        }
        let count = self.places(id, from)?;
        self.store.revise(id, |t, m| {
            t.lines.iter_mut().for_each(|l| l.text = summary::rename_in(&l.text, &words));
            m.title = summary::rename_in(&m.title, &words);
            if let Some(s) = &mut m.summary {
                s.rename(&words);
            }
            t.corrected.extend(words);
        })?;
        self.edit(id, |_| ())?;
        Ok(count)
    }

    /// Writes the record again, with another template or other wishes.
    pub fn summarize(self: &Arc<Self>, id: &str, template: Option<String>, wishes: Option<String>) -> Result<()> {
        let m = self.store.get(id)?;
        if matches!(m.state, State::Recording | State::Transcribing) {
            bail!("The meeting isn’t written down yet.");
        }
        self.store.change(id, |m| {
            if let Some(t) = template {
                m.template = t;
            }
            if let Some(w) = wishes {
                m.wishes = w;
            }
        })?;
        if m.state == State::Failed {
            return self.retry(id);
        }
        self.store.change(id, |m| (m.state, m.trouble) = (State::Summarizing, None))?;
        let (this, key) = (self.clone(), id.to_string());
        self.employ(id, Doing::Writing, async move {
            if let Err(e) = this.sum_up(&key).await {
                log::error!("meeting {key}: {e:#}");
            }
        });
        self.tell(News::Changed(id.into()));
        Ok(())
    }

    /// Nobody is to sum up meetings any more: what was missing for that isn't missing now.
    pub fn nobody_writes(&self) {
        for m in self.store.all() {
            let about_it = m.trouble.as_ref().is_some_and(|t| !t.is_about(FOLDER));
            if m.state != State::Ready || m.summary.is_some() || !about_it || self.store.transcript(&m.id).lines.is_empty() {
                continue;
            }
            match self.store.change(&m.id, |m| m.trouble = None) {
                Ok(_) => self.tell(News::Changed(m.id)),
                Err(e) => log::warn!("meeting {}: {e:#}", m.id),
            }
        }
    }

    /// Tries again after something went wrong.
    pub fn retry(self: &Arc<Self>, id: &str) -> Result<()> {
        let m = self.store.get(id)?;
        if self.session.lock().as_ref().is_some_and(|s| s.id == id) {
            bail!("The meeting is still being recorded.");
        }
        if m.trouble.as_ref().is_some_and(|t| t.again) || m.state == State::Failed && self.store.is_aside(id) {
            return self.listen_again(id);
        }
        if m.trouble.as_ref().is_some_and(|t| t.is_about(FOLDER)) {
            self.write_file(id, true);
            self.tell(News::Changed(id.into()));
            return Ok(());
        }
        if unread(&m) {
            // Unless that is what it is doing.
            if m.state == State::Failed {
                self.read_again(m);
            }
            return Ok(());
        }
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
        let _asking = Counted::among(&self.asking);
        let (settings, meeting, transcript) = (self.settings(), self.store.get(id)?, self.store.transcript(id));
        if transcript.lines.is_empty() {
            bail!("Nothing of this meeting is written down yet.");
        }
        let m = &settings.meetings;
        let record = self.document(&meeting, &transcript, false, |d| d.markdown());
        let input = Input {
            transcript: &transcript,
            started: meeting.started,
            computer: self.is_call(id),
            notes: &meeting.notes,
            template_id: "",
            template: "",
            kinds: &[],
            instructions: "",
            language: &m.record_language,
            terms: "",
        };
        let before: Vec<(String, String)> = meeting.asked.iter().rev().take(6).rev().map(|a| (a.question.clone(), a.answer.clone())).collect();
        let writer = Writer::new(&self.llm, &settings.providers, &m.llm, m.reasoning, false, &self.notebook);
        let answer = writer.answer(&input, &record, &before, question).await?;
        let kept = self.store.change(id, |m| m.asked.push(Asked { question: question.into(), answer: answer.clone() }));
        // Also when it could not be saved: it has been paid for.
        self.tell(News::Changed(id.into()));
        kept.map(|()| answer).map_err(|e| self.unsaved(id, e))
    }

    /// Answers a question about all meetings. `before`: what was asked right before it, and the
    /// answers. Nothing of it is kept.
    pub async fn ask_across(self: &Arc<Self>, question: &str, before: &[(String, String)]) -> Result<across::Answer> {
        let _asking = Counted::among(&self.asking);
        let settings = self.settings();
        let m = &settings.meetings;
        let limits: &[usize] = if m.llm.provider == "custom" { &across::LIMITS_LOCAL } else { &across::LIMITS };
        let this = self.clone();
        // All transcripts are read for it.
        let all = tokio::task::spawn_blocking(move || {
            let mut all: Vec<across::Told> = this.store.all().into_iter().map(|m| (this.store.unremembered(&m.id), m)).map(|(t, m)| (m, t)).filter(|(_, t)| !t.lines.is_empty()).collect();
            all.sort_by_key(|(m, _)| std::cmp::Reverse(m.started));
            Arc::new(all)
        })
        .await?;
        if all.is_empty() {
            bail!("Nothing of your meetings is written down yet.");
        }
        let me = Some(m.my_name.trim()).filter(|n| !n.is_empty()).unwrap_or("Me");
        let writer = Writer::new(&self.llm, &settings.providers, &m.llm, m.reasoning, false, &self.notebook);
        let asked = before.iter().map(|(q, _)| q.as_str()).chain([question]).collect::<Vec<_>>().join(" ");
        for (i, &limit) in limits.iter().enumerate() {
            let (all2, asked) = (all.clone(), asked.clone());
            let context = tokio::task::spawn_blocking(move || across::context(&all2, &asked, limit)).await?;
            match writer.reply(across::brief(&context, me, &summary::date(now_ms())), before, question).await {
                Err(e) if i + 1 < limits.len() && crate::providers::too_large(&e) => log::info!("{e:#} Asking again with less to read."),
                answer => return Ok(across::read(&answer?, &all)),
            }
        }
        unreachable!("the last answer is returned, whatever it is")
    }

    /// Somebody waits for an answer. Unlike everything else, that can't be taken up again when
    /// OpenDictate has been restarted.
    pub fn answering(&self) -> bool {
        self.asking.load(Ordering::Relaxed) > 0
    }

    /// A meeting is being written down or summed up.
    pub fn at_work(&self) -> bool {
        !self.work.lock().is_empty()
    }

    pub fn forget_answer(&self, id: &str, index: usize) -> Result<()> {
        self.edit(id, |m| {
            if index < m.asked.len() {
                m.asked.remove(index);
            }
        })
    }

    /// Brings in recordings made with something else. They are written down one after the other.
    pub fn take(self: &Arc<Self>, paths: Vec<PathBuf>) -> Result<Vec<String>> {
        let add = |path: PathBuf| {
            let (title, started) = import::about(&path);
            let m = self.store.add(Meeting { kind: Kind::File, state: State::Transcribing, started, title, source: Some(path), ..Default::default() })?;
            let id = m.id.clone();
            self.read_again(m);
            Ok(id)
        };
        paths.into_iter().map(add).collect()
    }

    /// `source` writes the sound as 16 kHz samples to the function it gets.
    #[cfg(test)]
    fn take_in(self: &Arc<Self>, meeting: Meeting, source: impl FnOnce(import::Out) -> Result<()>) -> Result<String> {
        let id = self.store.add(Meeting { kind: Kind::File, state: State::Transcribing, ..meeting })?.id;
        match self.read_sound(&id, source) {
            Ok(length) => {
                self.resume(&id, length);
                Ok(id)
            }
            Err(e) => {
                let _ = self.store.remove(&id);
                Err(e)
            }
        }
    }

    /// Returns its length.
    fn read_sound(&self, id: &str, source: impl FnOnce(import::Out) -> Result<()>) -> Result<u64> {
        let mut length = 0;
        let mut file = std::io::BufWriter::new(files::private(&Track::Mic.path(&self.store.dir(id)))?);
        source(&mut |pcm: &[f32]| {
            length += pcm.len();
            pcm.iter().try_for_each(|v| file.write_all(&((v.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes()))
        })?;
        file.flush()?;
        if length < samples(1.0) {
            bail!("There is no sound in this file.");
        }
        Ok(length as u64)
    }

    /// Reads the file a meeting is made from, when it is its turn, and writes it down. Should OpenDictate end meanwhile, it
    /// begins again: what is there of it would pass for the whole.
    fn read_again(self: &Arc<Self>, m: Meeting) {
        log::info!("meeting {}: waits to be read", m.id);
        let _ = self.store.change(&m.id, |m| (m.state, m.trouble) = (State::Transcribing, None));
        let (this, id) = (self.clone(), m.id.clone());
        // It is gone as soon as nobody waits for the file any more, and reading it ends.
        let waits = Arc::new(());
        let wanted = Arc::downgrade(&waits);
        let read = move || {
            // Where it isn't known, the attempt to read it will tell.
            let Some(path) = m.source.filter(|p| p.try_exists().unwrap_or(true)) else {
                bail!("OpenDictate was closed before it had read the whole file, and now the file isn’t where it was. Open it again.");
            };
            this.read_sound(&m.id, |out| {
                import::read(&path, &mut |pcm| {
                    if wanted.upgrade().is_none() {
                        return Err(std::io::Error::other("nobody wants it any more"));
                    }
                    out(pcm)
                })
            })
        };
        let (this, key) = (self.clone(), id.clone());
        self.employ(&id, Doing::Transcribing, async move {
            let _waits = waits;
            let _turn = this.queue.acquire().await;
            match tokio::task::spawn_blocking(read).await.map_err(Into::into).and_then(|r| r) {
                Ok(length) => {
                    this.begin(&key, length);
                    this.tell(News::Changed(key.clone()));
                    this.clone().accompany(&key, None, watch::channel(Some(length)).1).await;
                }
                Err(e) => {
                    log::error!("meeting {key}: {e:#}");
                    this.leave(&key, State::Failed, trouble(&e));
                }
            }
        });
        self.tell(News::Changed(id));
    }

    // -----------------------------------------------------------------------------------------
    // Documents
    // -----------------------------------------------------------------------------------------

    fn document<R>(&self, m: &Meeting, t: &Transcript, everything: bool, f: impl FnOnce(&Document) -> R) -> R {
        let me = self.settings.read().meetings.my_name.trim().to_string();
        f(&Document {
            title: if m.title.is_empty() { "Meeting" } else { &m.title },
            started: m.started,
            secs: m.secs,
            summary: m.summary.as_ref(),
            notes: if everything { &m.notes } else { "" },
            transcript: everything.then_some(t),
            people: t.people().iter().map(|p| p.label()).collect(),
            me: &me,
            translated: None,
        })
    }

    /// A meeting as a file, except for its sound.
    pub fn file(&self, id: &str, how: &How) -> Result<Vec<u8>> {
        let (m, t) = (self.store.get(id)?, self.store.transcript(id));
        let texts: Vec<String> = t.lines.iter().map(|l| l.text.clone()).collect();
        let translated: Option<Vec<String>> = how.language.as_ref().map(|language| {
            // Lines that were changed since then are in their own language.
            self.store.translations(id).of(language, &texts).into_iter().zip(&texts).map(|(k, own)| k.unwrap_or_else(|| own.clone())).collect()
        });
        let me = self.settings.read().meetings.my_name.trim().to_string();
        Document {
            title: if m.title.is_empty() { "Meeting" } else { &m.title },
            started: m.started,
            secs: m.secs,
            summary: m.summary.as_ref(),
            notes: &m.notes,
            transcript: Some(&t),
            people: t.people().iter().map(|p| p.label()).collect(),
            me: &me,
            translated: translated.as_deref(),
        }
        .file(how.end, how.parts)
    }

    /// Writes a meeting to `path`.
    pub fn save_as(&self, id: &str, how: &How, path: &Path) -> Result<()> {
        if how.is_sound() {
            let sound = self.store.sound(id).ok_or_else(|| anyhow!("The sound of this meeting was deleted."))?;
            return export::sound(&sound, path, how.end);
        }
        Ok(files::write_shared(path, &self.file(id, how)?)?)
    }

    /// Writes several meetings to a folder, and returns their paths.
    pub fn save_all(&self, ids: &[String], how: &How, folder: &Path) -> Result<Vec<PathBuf>> {
        let mut out = vec![];
        for id in ids {
            // One without its sound doesn't keep the others from being saved.
            if how.is_sound() && self.store.sound(id).is_none() {
                continue;
            }
            let path = free_path(folder, &self.file_name(id, how.end)?);
            self.save_as(id, how, &path)?;
            out.push(path);
        }
        if out.is_empty() {
            bail!("The sound of these meetings was deleted.");
        }
        Ok(out)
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

    pub fn file_name(&self, id: &str, end: export::End) -> Result<String> {
        let m = self.store.get(id)?;
        Ok(export::file_name(if m.title.is_empty() { "Meeting" } else { &m.title }, m.started) + "." + end.ext())
    }

    /// Keeps the Markdown file up to date, if the user wants one. `new`: there is a new record,
    /// and maybe no file yet.
    fn write_file(&self, id: &str, new: bool) {
        let folder = self.settings.read().meetings.folder.trim().to_string();
        let write = || -> Result<()> {
            if folder.is_empty() {
                return Ok(());
            }
            let Ok(m) = self.store.get(id) else { return Ok(()) };
            // Whoever has changed the file wants to keep it like that.
            let ours = |p: &&PathBuf| std::fs::read(p).is_ok_and(|text| files::digest(&text) == m.file_digest);
            let path = match m.file.as_ref().filter(ours) {
                Some(p) => p.clone(),
                None if new => free_path(Path::new(&folder), &self.file_name(id, export::End::Md)?),
                None => return Ok(()),
            };
            let (markdown, _) = self.documents(id, true)?;
            files::write_shared(&path, markdown.as_bytes())?;
            let _ = self.store.change(id, |m| (m.file, m.file_digest) = (Some(path), files::digest(markdown.as_bytes())));
            Ok(())
        };
        let trouble = write().err().map(|e| {
            log::error!("meeting {id}: the Markdown file could not be written: {e:#}");
            Trouble { text: format!("The Markdown file could not be written: {}", in_words(&e)), fix: Some(FOLDER.into()), ..Default::default() }
        });
        let _ = self.store.change(id, |m| {
            // Whatever else is wrong matters more.
            if m.trouble.as_ref().is_none_or(|t| t.is_about(FOLDER)) {
                m.trouble = trouble;
            }
        });
    }
}

/// Seconds until something that went wrong is tried again, longer every time.
const PAUSE: f64 = if cfg!(test) { 0.3 } else { 4.0 };
/// See [`Trouble::fix`].
const FOLDER: &str = "folder";

/// Somebody spoke, but the model returned no words.
#[derive(Debug)]
struct Unheard;

impl std::fmt::Display for Unheard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("There is sound in this recording, but the model made out no words. Try again, or choose another model.")
    }
}

impl std::error::Error for Unheard {}

/// Whether a recording goes on without anybody being there, and where it should have ended.
fn forgotten(book: &Transcript, available: u64, quiet_minutes: u32) -> Option<(Why, Option<u64>)> {
    let said = book.lines.last().map_or(0.0, |l| l.end);
    let heard = said.max(book.voices);
    // What isn't written down yet may have words in it.
    let done = secs(book.done as usize);
    let patience = quiet_minutes as f32 * 60.0;
    // Voices without words may be music, or people the model doesn't understand.
    let over = done - heard > patience || !book.lines.is_empty() && done - said > patience * 3.0;
    if quiet_minutes > 0 && over {
        Some((Why::Quiet, (heard > 0.0).then(|| samples(heard + 5.0) as u64)))
    } else {
        (secs(available as usize) > LONGEST).then_some((Why::TooLong, None))
    }
}

/// A transcript with nothing in it yet. When the computer is heard too, the user is somebody from the start.
fn blank(kind: Kind, settings: &Settings) -> Transcript {
    let me = Speaker { id: ME, me: true, named: true, name: settings.meetings.my_name.trim().into(), ..Default::default() };
    Transcript { heard: Some((0.0, 0.0)), speakers: if kind == Kind::Computer { vec![me] } else { vec![] }, ..Default::default() }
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

/// The file it is made from has not been read to the end.
fn unread(m: &Meeting) -> bool {
    m.kind == Kind::File && m.secs == 0.0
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
    } else if e.is::<Unheard>() || e.downcast_ref::<Refused>().is_some_and(Refused::needs_settings) {
        Some("models")
    } else {
        None
    };
    Trouble { text: in_words(e), fix: fix.map(Into::into), ..Default::default() }
}

/// What an error says, as a sentence and without the number that the system adds to its own.
fn in_words(e: &anyhow::Error) -> String {
    let mut text = format!("{e:#}");
    if let Some((before, after)) = text.split_once(" (os error ") {
        text = format!("{before}{}", after.split_once(')').map_or("", |(_, rest)| rest));
    }
    if text.ends_with(char::is_alphanumeric) {
        text.push('.');
    }
    text
}
