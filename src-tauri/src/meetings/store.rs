//! Where meetings are kept: a folder for each, with its details, its transcript and its sound.
//! Plain files, so that a crash costs at most the last change.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::Arc,
};

use anyhow::{anyhow, Context, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use super::{capture::Track, summary::Summary, transcribe::Transcript, translate::Translations};
use crate::{files, history::now_ms};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Recorded here: the microphone, and what the computer plays. Whether that is a call or people
    /// around a table shows by itself, see [`Transcript::is_call`].
    #[default]
    Computer,
    /// Recorded here, but only the microphone.
    Room,
    /// A recording made with something else.
    File,
}

impl Kind {
    pub fn tracks(self) -> &'static [Track] {
        if self == Kind::Computer { &[Track::Mic, Track::System] } else { &[Track::Mic] }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Recording,
    /// Over, but not all of it is written down yet.
    Transcribing,
    Summarizing,
    #[default]
    Ready,
    /// It could not be written down. The recording is still there, to try again.
    Failed,
}

/// What went wrong, and where it can be put right.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trouble {
    pub text: String,
    /// `models` (a key, a model), `chatgpt` (sign in), `usage` (the plan's limit), `folder`
    /// (for the Markdown files), `microphone` or `system_audio` (permissions).
    pub fix: Option<String>,
    /// The meeting was to be written down once more. What was there before still is.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
}

impl Trouble {
    pub fn is_about(&self, fix: &str) -> bool {
        self.fix.as_deref() == Some(fix)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Asked {
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Meeting {
    pub id: String,
    /// Unix milliseconds.
    pub started: u64,
    /// When it came to be here, which for a file is later. 0 when that wasn't noted.
    pub added: u64,
    /// Length of the recording.
    pub secs: f32,
    pub kind: Kind,
    /// An app was in a call while it was recorded.
    pub call: bool,
    /// Others sat next to the user during a call.
    pub company: bool,
    pub state: State,
    pub trouble: Option<Trouble>,
    /// Empty until it is known what the meeting was about.
    pub title: String,
    /// The title was typed in, not written by a model.
    pub titled: bool,
    pub notes: String,
    /// Empty: whatever is set for all meetings.
    pub template: String,
    /// Wishes for this record.
    pub wishes: String,
    pub summary: Option<Summary>,
    /// The record was changed by hand.
    pub edited: bool,
    pub asked: Vec<Asked>,
    /// What the people who spoke are called, in the order they were heard; "Me" is the user.
    pub people: Vec<String>,
    /// Who of them speaks when, see [`Transcript::print`].
    pub voices: String,
    /// How loud it is from the beginning to the end, see [`super::sound::keep`].
    pub levels: String,
    /// The Markdown file kept for it, see `MeetingSettings::folder`.
    pub file: Option<PathBuf>,
    /// The digest of what was written to it: whoever changes it keeps it.
    pub file_digest: String,
    /// The recording it is made from, for as long as that has not been read to the end.
    pub source: Option<PathBuf>,
    /// When it was deleted, in Unix milliseconds. 0: it wasn't.
    pub deleted: u64,
}

/// What a meeting is before it is written down once more.
#[derive(Serialize, Deserialize)]
struct Before {
    meeting: Meeting,
    transcript: Arc<Transcript>,
}

/// A meeting that fits a search, and the passage that shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    pub id: String,
    pub passage: String,
    /// Its line in the transcript, when it was said rather than written.
    pub line: Option<u32>,
    /// Who said it.
    pub who: Option<String>,
}

pub struct Store {
    root: PathBuf,
    /// Newest first.
    meetings: Mutex<Vec<Meeting>>,
    /// The transcripts used last. Lock this before `meetings`.
    transcripts: Mutex<Vec<(String, Arc<Transcript>)>>,
    /// Meetings with changes that could not be written to the disk. Lock this after `meetings`.
    unsaved: Mutex<HashSet<String>>,
    /// Those that were deleted and can still be brought back, the last one first. Lock this after `meetings`.
    deleted: Mutex<Vec<Meeting>>,
}

const DETAILS: &str = "meeting.json";
const TRANSCRIPT: &str = "transcript.json";
const BEFORE: &str = "before.json";
const TRANSLATED: &str = "translated.json";
pub const SOUND: &str = "audio.flac";
const REMEMBERED: usize = 6;

impl Store {
    pub fn load(root: PathBuf) -> Self {
        let read = |root: &PathBuf| -> Vec<Meeting> {
            let folders = fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path());
            folders
                .filter_map(|dir| {
                    let mut m: Meeting = files::read_json(&dir.join(DETAILS))?;
                    m.id = dir.file_name()?.to_str()?.to_string();
                    Some(m)
                })
                .collect()
        };
        let mut meetings = read(&root);
        meetings.sort_by_key(|m| std::cmp::Reverse(m.started));
        // Deleting one was interrupted before it had gone to the others: it is still there.
        meetings.iter_mut().for_each(|m| m.deleted = 0);
        let mut deleted = read(&bin(&root));
        deleted.sort_by_key(|m| std::cmp::Reverse(m.deleted));
        Self { root, meetings: Mutex::new(meetings), transcripts: Mutex::default(), unsaved: Mutex::default(), deleted: Mutex::new(deleted) }
    }

    pub fn dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    pub fn all(&self) -> Vec<Meeting> {
        self.meetings.lock().clone()
    }

    pub fn get(&self, id: &str) -> Result<Meeting> {
        self.meetings.lock().iter().find(|m| m.id == id).cloned().ok_or_else(gone)
    }

    /// Adds a meeting; its folder is named after the time it started.
    pub fn add(&self, mut meeting: Meeting) -> Result<Meeting> {
        let when: chrono::DateTime<chrono::Local> = chrono::DateTime::from_timestamp_millis(meeting.started as i64).unwrap_or_default().into();
        let name = when.format("%Y-%m-%d-%H%M%S").to_string();
        fs::create_dir_all(&self.root)?;
        let mut number = 1;
        meeting.id = loop {
            let id = if number == 1 { name.clone() } else { format!("{name}-{number}") };
            // A deleted one may want to come back to its place.
            if number < 100 && bin(&self.root).join(&id).exists() {
                number += 1;
                continue;
            }
            match fs::create_dir(self.dir(&id)) {
                Ok(()) => break id,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && number < 100 => number += 1,
                Err(e) => return Err(e.into()),
            }
        };
        meeting.added = now_ms();
        files::write_json(&self.dir(&meeting.id).join(DETAILS), &meeting)?;
        let mut all = self.meetings.lock();
        let at = all.partition_point(|m| m.started > meeting.started);
        all.insert(at, meeting.clone());
        Ok(meeting)
    }

    /// Changes a meeting's details and saves them. Where that fails, the change holds all the
    /// same: it is saved along with the next one, or by [`Self::settle`].
    pub fn change<R>(&self, id: &str, f: impl FnOnce(&mut Meeting) -> R) -> Result<R> {
        let mut all = self.meetings.lock();
        let m = all.iter_mut().find(|m| m.id == id).ok_or_else(gone)?;
        let before = m.clone();
        let result = f(m);
        if *m != before || !self.is_saved(id) {
            self.save(m)?;
        }
        Ok(result)
    }

    fn save(&self, m: &Meeting) -> Result<()> {
        let mut unsaved = self.unsaved.lock();
        unsaved.insert(m.id.clone());
        files::write_json(&self.dir(&m.id).join(DETAILS), m).context("This could not be saved")?;
        unsaved.remove(&m.id);
        Ok(())
    }

    /// Whether everything about a meeting is on the disk.
    pub fn is_saved(&self, id: &str) -> bool {
        !self.unsaved.lock().contains(id)
    }

    /// Saves what could not be saved before. Call this every now and then.
    pub fn settle(&self) {
        let all = self.meetings.lock();
        let waiting = self.unsaved.lock().clone();
        for m in all.iter().filter(|m| waiting.contains(&m.id)) {
            if self.save(m).is_ok() {
                log::info!("meeting {}: saved at last", m.id);
            }
        }
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        // With both locks, so that nobody writes to it meanwhile and brings a part of it back.
        let (mut open, mut all) = (self.transcripts.lock(), self.meetings.lock());
        // Only what is in the list: `id` may come from the window.
        let at = all.iter().position(|m| m.id == id).ok_or_else(gone)?;
        fs::remove_dir_all(self.dir(id))?;
        all.remove(at);
        open.retain(|(i, _)| i != id);
        self.unsaved.lock().remove(id);
        Ok(())
    }

    /// Puts a meeting where the deleted ones are. Everything of it stays as it is.
    pub fn discard(&self, id: &str, now: u64) -> Result<()> {
        let (mut open, mut all) = (self.transcripts.lock(), self.meetings.lock());
        let at = all.iter().position(|m| m.id == id).ok_or_else(gone)?;
        let to = bin(&self.root);
        fs::create_dir_all(&to)?;
        let m = Meeting { deleted: now, ..all[at].clone() };
        files::write_json(&self.dir(id).join(DETAILS), &m).context("It could not be deleted")?;
        // Whatever has the same name there was deleted before, brought back and is this one, or has nothing in it.
        let _ = fs::remove_dir_all(to.join(id));
        files::replace(&self.dir(id), &to.join(id)).context("It could not be deleted")?;
        all.remove(at);
        open.retain(|(i, _)| i != id);
        self.unsaved.lock().remove(id);
        self.deleted.lock().insert(0, m);
        Ok(())
    }

    pub fn deleted(&self) -> Vec<Meeting> {
        self.deleted.lock().clone()
    }

    /// Brings a deleted meeting back.
    pub fn restore(&self, id: &str) -> Result<Meeting> {
        let mut all = self.meetings.lock();
        let mut deleted = self.deleted.lock();
        let at = deleted.iter().position(|m| m.id == id).ok_or_else(gone)?;
        if self.dir(id).exists() {
            return Err(anyhow!("There is another meeting in its place."));
        }
        fs::create_dir_all(&self.root)?;
        files::replace(&bin(&self.root).join(id), &self.dir(id)).context("It could not be brought back")?;
        let m = Meeting { deleted: 0, ..deleted.remove(at) };
        let _ = self.save(&m).inspect_err(|e| log::warn!("meeting {id}: {e:#}"));
        let at = all.partition_point(|x| x.started > m.started);
        all.insert(at, m.clone());
        Ok(m)
    }

    /// Deletes one of the deleted meetings for good, or all of those for which `goes` says so.
    pub fn forget(&self, goes: impl Fn(&Meeting) -> bool) -> Result<()> {
        let mut deleted = self.deleted.lock();
        let mut kept = vec![];
        let mut wrong = None;
        for m in deleted.drain(..) {
            if goes(&m) {
                match fs::remove_dir_all(bin(&self.root).join(&m.id)) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => wrong = Some(e),
                    _ => continue,
                }
            }
            kept.push(m);
        }
        *deleted = kept;
        wrong.map_or(Ok(()), |e| Err(e).context("It could not be deleted"))
    }

    /// The sound of a deleted meeting is kept no longer than that of the others.
    pub fn drop_deleted_sound(&self, goes: impl Fn(&Meeting) -> bool) {
        for m in self.deleted.lock().iter().filter(|m| goes(m)) {
            let _ = fs::remove_file(bin(&self.root).join(&m.id).join(SOUND));
        }
    }

    pub fn translations(&self, id: &str) -> Translations {
        files::read_json(&self.dir(id).join(TRANSLATED)).unwrap_or_default()
    }

    pub fn keep_translations(&self, id: &str, all: &Translations) -> Result<()> {
        // Not if it was deleted meanwhile.
        self.get(id)?;
        Ok(files::write_json(&self.dir(id).join(TRANSLATED), all)?)
    }

    fn open(&self, open: &mut Vec<(String, Arc<Transcript>)>, id: &str) -> Arc<Transcript> {
        let t = match open.iter().position(|(i, _)| i == id) {
            Some(at) => open.remove(at).1,
            None => Arc::new(files::read_json(&self.dir(id).join(TRANSCRIPT)).unwrap_or_default()),
        };
        open.insert(0, (id.to_string(), t.clone()));
        open.truncate(REMEMBERED);
        t
    }

    pub fn transcript(&self, id: &str) -> Arc<Transcript> {
        self.open(&mut self.transcripts.lock(), id)
    }

    /// Changes a transcript and saves it, along with who took part. See [`Self::revise`].
    pub fn rewrite<R>(&self, id: &str, f: impl FnOnce(&mut Transcript) -> R) -> Result<R> {
        self.revise(id, |t, _| f(t))
    }

    /// Changes a transcript and the meeting's details in one go. After an error, nothing has
    /// changed. Where only the details can't be saved, that is made up for as in [`Self::change`].
    pub fn revise<R>(&self, id: &str, f: impl FnOnce(&mut Transcript, &mut Meeting) -> R) -> Result<R> {
        let (mut open, mut all) = (self.transcripts.lock(), self.meetings.lock());
        // Fails for a meeting that was deleted meanwhile, so that it doesn't come back.
        let m = all.iter_mut().find(|m| m.id == id).ok_or_else(gone)?;
        let mut t = self.open(&mut open, id);
        let (transcript, details) = (t.clone(), m.clone());
        let result = f(Arc::make_mut(&mut t), m);
        if t != transcript {
            m.people = t.people().iter().map(|p| if p.me { "Me".into() } else { p.label() }).collect();
            if let Err(e) = files::write_json(&self.dir(id).join(TRANSCRIPT), &*t) {
                *m = details;
                return Err(e).context("This could not be saved");
            }
            open[0].1 = t.clone();
        }
        m.voices = t.print(m.secs);
        if *m != details || !self.is_saved(id) {
            let _ = self.save(m).inspect_err(|e| log::warn!("meeting {id}: {e:#}"));
        }
        Ok(result)
    }

    /// Puts a copy of a meeting aside: nobody knows yet whether something better comes of writing it down once more.
    pub fn put_aside(&self, id: &str) -> Result<()> {
        let (meeting, transcript) = (self.get(id)?, self.transcript(id));
        // After an attempt that led to nothing, what was there before that counts.
        if meeting.state != State::Ready || transcript.lines.is_empty() {
            return Ok(());
        }
        files::write_json(&self.dir(id).join(BEFORE), &Before { meeting, transcript }).context("This could not be saved")
    }

    pub fn is_aside(&self, id: &str) -> bool {
        self.dir(id).join(BEFORE).is_file()
    }

    /// There is something better now.
    pub fn let_go(&self, id: &str) {
        let _ = fs::remove_file(self.dir(id).join(BEFORE));
    }

    /// Makes a meeting again what it was when it was put aside, and tells why. What the user has written into it, asked
    /// or corrected since then stays. `false`: nothing was put aside.
    pub fn bring_back(&self, id: &str, why: Trouble) -> Result<bool> {
        let Some(Before { meeting: b, transcript }) = files::read_json(&self.dir(id).join(BEFORE)) else { return Ok(false) };
        self.revise(id, |t, m| {
            *t = Transcript { corrected: std::mem::take(&mut t.corrected), ..(*transcript).clone() };
            (m.kind, m.secs, m.source, m.people) = (b.kind, b.secs, b.source, b.people);
            (m.summary, m.edited) = (b.summary, b.edited);
            (m.state, m.trouble) = (State::Ready, Some(why));
        })?;
        if self.is_saved(id) {
            self.let_go(id);
        }
        Ok(true)
    }

    /// The sound of a finished meeting, unless it was deleted.
    pub fn sound(&self, id: &str) -> Option<PathBuf> {
        Some(self.dir(id).join(SOUND)).filter(|p| p.is_file())
    }

    /// The meetings in which all words of `query` occur, wherever that is.
    pub fn search(&self, query: &str) -> Vec<Hit> {
        let query = fold(query);
        let words: Vec<&str> = query.split_whitespace().collect();
        if words.is_empty() {
            return vec![];
        }
        self.all().iter().filter_map(|m| self.look_through(m, &words)).collect()
    }

    fn look_through(&self, m: &Meeting, words: &[&str]) -> Option<Hit> {
        let mut missing: Vec<&str> = words.to_vec();
        // The passage with the most words wins; what was written goes before what was said.
        let mut best: (usize, String, Option<u32>) = (0, String::new(), None);
        let mut look = |text: &str, line: Option<u32>, quote: bool| {
            let folded = fold(text);
            let count = words.iter().filter(|w| folded.contains(**w)).count();
            missing.retain(|w| !folded.contains(*w));
            if quote && count > best.0 {
                best = (count, text.to_string(), line);
            }
        };
        look(&m.title, None, false);
        look(&m.people.join(" "), None, false);
        for text in m.summary.iter().flat_map(Summary::passages).chain(m.notes.lines()) {
            look(text, None, true);
        }
        let said = self.unremembered(&m.id);
        for (i, l) in said.lines.iter().enumerate() {
            look(&l.text, Some(i as u32), true);
        }
        let who = |line: u32| Some(said.person(said.lines[line as usize].speaker?)?).map(|p| if p.me { "Me".into() } else { p.label() });
        missing.is_empty().then(|| Hit { id: m.id.clone(), passage: excerpt(&best.1, words), line: best.2, who: best.2.and_then(who) })
    }

    /// For looking at all of them, one after the other.
    pub(super) fn unremembered(&self, id: &str) -> Arc<Transcript> {
        let known = self.transcripts.lock().iter().find(|(i, _)| i == id).map(|(_, t)| t.clone());
        known.unwrap_or_else(|| Arc::new(files::read_json(&self.dir(id).join(TRANSCRIPT)).unwrap_or_default()))
    }

    /// Names people were given, the most frequent first.
    pub fn names(&self) -> Vec<String> {
        let mut count: HashMap<String, usize> = HashMap::new();
        for name in self.meetings.lock().iter().flat_map(|m| &m.people) {
            if !name.starts_with("Speaker ") && name != "Me" {
                *count.entry(name.clone()).or_default() += 1;
            }
        }
        let mut names: Vec<(String, usize)> = count.into_iter().collect();
        names.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        names.into_iter().map(|(n, _)| n).take(200).collect()
    }
}

/// Where the deleted ones are: beside the others, so that moving one there takes no time.
fn bin(root: &std::path::Path) -> PathBuf {
    let mut name = root.file_name().unwrap_or_default().to_os_string();
    name.push("-deleted");
    root.with_file_name(name)
}

fn gone() -> anyhow::Error {
    anyhow!("This meeting is no longer there.")
}

/// For comparing: without case, and with one kind of i.
pub(super) fn fold(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| *c != '\u{307}').map(|c| if c == 'ı' { 'i' } else { c }).collect()
}

/// The part of `text` around the first of the words.
fn excerpt(text: &str, words: &[&str]) -> String {
    const LENGTH: usize = 160;
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= LENGTH {
        return text.to_string();
    }
    let folded: Vec<char> = chars.iter().map(|c| fold(&c.to_string()).chars().next().unwrap_or(' ')).collect();
    let at = |w: &str| {
        let w: Vec<char> = w.chars().collect();
        folded.windows(w.len()).position(|part| part == w)
    };
    let found = words.iter().filter_map(|w| at(w)).min().unwrap_or(0);
    let mut from = found.saturating_sub(LENGTH / 3).min(chars.len() - LENGTH);
    while from > 0 && !chars[from - 1].is_whitespace() {
        from -= 1;
    }
    let to = (from + LENGTH).min(chars.len());
    let part: String = chars[from..to].iter().collect();
    format!("{}{}{}", if from > 0 { "…" } else { "" }, part.trim(), if to < chars.len() { "…" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::super::{
        summary::Point,
        transcribe::{Line, Speaker},
    };
    use super::*;

    fn store(name: &str) -> Store {
        let root = std::env::temp_dir().join(format!("od-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        Store::load(root)
    }

    fn line(speaker: u32, text: &str) -> Line {
        Line { speaker: Some(speaker), text: text.into(), ..Default::default() }
    }

    #[test]
    fn keeps_meetings() {
        let s = store("keep");
        let old = s.add(Meeting { started: 1_000_000, title: "Old".into(), ..Default::default() }).unwrap();
        let new = s.add(Meeting { started: 9_000_000, title: "New".into(), ..Default::default() }).unwrap();
        let same = s.add(Meeting { started: 9_000_000, title: "Same time".into(), ..Default::default() }).unwrap();
        assert!(same.id != new.id && same.id.starts_with(&new.id));
        s.change(&old.id, |m| m.notes = "Bring the plan".into()).unwrap();
        s.rewrite(&old.id, |t| {
            t.lines = vec![line(1, "Hello."), line(2, "Hi.")];
            t.speakers = vec![Speaker { id: 1, name: "Ada".into(), ..Default::default() }, Speaker { id: 2, ..Default::default() }];
        })
        .unwrap();
        // Everything is there after a restart.
        let s = Store::load(s.root.clone());
        assert_eq!(s.all().iter().map(|m| m.title.as_str()).filter(|t| *t != "Same time").collect::<Vec<_>>(), ["New", "Old"]);
        let m = s.get(&old.id).unwrap();
        assert_eq!((m.voices.len(), m.levels.as_str()), (60, ""));
        assert_eq!((m.notes.as_str(), m.people.as_slice()), ("Bring the plan", &["Ada".to_string(), "Speaker 2".into()][..]));
        assert_eq!(s.transcript(&old.id).lines.len(), 2);
        assert_eq!(s.names(), ["Ada"]);
        s.remove(&old.id).unwrap();
        assert!(s.get(&old.id).is_err() && !s.dir(&old.id).exists());
        assert!(s.rewrite(&old.id, |t| t.lines.push(line(1, "Ghost"))).is_err() && !s.dir(&old.id).exists());
        assert!(s.remove("../elsewhere").is_err());
        let _ = fs::remove_dir_all(&s.root);
    }

    #[test]
    fn brings_deleted_meetings_back() {
        let s = store("bin");
        let _ = fs::remove_dir_all(bin(&s.root));
        let add = |started, title: &str| s.add(Meeting { started, title: title.into(), ..Default::default() }).unwrap().id;
        let (a, b, c) = (add(1_000_000, "a"), add(5_000_000, "b"), add(9_000_000, "c"));
        s.rewrite(&b, |t| t.lines.push(line(1, "Hello."))).unwrap();
        s.discard(&b, 77).unwrap();
        assert!(s.get(&b).is_err() && s.search("hello").is_empty() && s.discard(&b, 78).is_err() && s.discard("../x", 1).is_err());
        assert!(s.rewrite(&b, |t| t.lines.push(line(1, "Ghost"))).is_err() && !s.dir(&b).exists());
        // Also after a restart, and in its place.
        let s = Store::load(s.root.clone());
        assert_eq!((s.all().len(), s.deleted().len(), s.deleted()[0].deleted), (2, 1, 77));
        assert_eq!(s.restore(&b).unwrap().deleted, 0);
        assert!(s.restore(&b).is_err() && s.deleted().is_empty());
        assert_eq!(s.all().iter().map(|m| m.id.clone()).collect::<Vec<_>>(), [c.clone(), b.clone(), a.clone()]);
        assert_eq!(s.transcript(&b).lines.len(), 1);
        assert_eq!(Store::load(s.root.clone()).get(&b).unwrap().deleted, 0);
        // For good.
        // The same file once more doesn't take the place of the one that was deleted.
        let was = s.get(&b).unwrap();
        s.discard(&b, 5).unwrap();
        let twin = s.add(Meeting { id: String::new(), deleted: 0, ..was }).unwrap().id;
        assert!(twin != b);
        s.restore(&b).unwrap();
        s.remove(&twin).unwrap();
        s.discard(&a, 10).unwrap();
        s.discard(&b, 20).unwrap();
        s.forget(|m| m.deleted < 15).unwrap();
        assert!(s.deleted().len() == 1 && s.restore(&a).is_err() && !bin(&s.root).join(&a).exists());
        s.forget(|_| true).unwrap();
        assert!(Store::load(s.root.clone()).deleted().is_empty() && s.all().len() == 1);
        let _ = (fs::remove_dir_all(bin(&s.root)), fs::remove_dir_all(&s.root));
    }

    #[test]
    fn does_not_forget_what_it_could_not_save() {
        let s = store("full");
        let id = s.add(Meeting { started: 1, ..Default::default() }).unwrap().id;
        // A folder where the file should be can't be replaced.
        let file = s.dir(&id).join(DETAILS);
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        let note = || s.change(&id, |m| m.notes = "Bring the plan".into());
        assert!(note().unwrap_err().to_string().contains("could not be saved"));
        assert!(note().is_err(), "the same again is not saved either");
        assert_eq!(s.get(&id).unwrap().notes, "Bring the plan");
        s.settle();
        fs::remove_dir(&file).unwrap();
        s.settle();
        let saved = || Store::load(s.root.clone()).get(&id).unwrap().notes;
        assert_eq!(saved(), "Bring the plan");
        // Only once: the file is left alone when there is nothing to save.
        fs::remove_file(&file).unwrap();
        s.settle();
        s.change(&id, |_| ()).unwrap();
        assert!(!file.exists());
        note().unwrap();
        s.change(&id, |m| m.notes.push('!')).unwrap();
        assert_eq!(saved(), "Bring the plan!");
        let _ = fs::remove_dir_all(&s.root);
    }

    #[test]
    fn keeps_both_or_neither() {
        let s = store("both");
        let id = s.add(Meeting { started: 1, notes: "Speaker 1 sends it".into(), ..Default::default() }).unwrap().id;
        let (details, transcript) = (s.dir(&id).join(DETAILS), s.dir(&id).join(TRANSCRIPT));
        s.rewrite(&id, |t| t.speakers.push(Speaker { id: 1, ..Default::default() })).unwrap();
        s.rewrite(&id, |t| t.lines.push(line(1, "Hello."))).unwrap();
        let name = || {
            s.revise(&id, |t, m| {
                t.speakers[0].name = "Ada".into();
                m.notes = m.notes.replace("Speaker 1", "Ada");
            })
        };
        let there = |s: &Store| (s.transcript(&id).speakers[0].name.clone(), s.get(&id).unwrap().notes, s.get(&id).unwrap().people);
        let block = |file: &PathBuf| {
            fs::remove_file(file).unwrap();
            fs::create_dir(file).unwrap();
        };
        // Without the transcript, the rest would say something else than it does.
        block(&transcript);
        assert!(name().unwrap_err().to_string().contains("could not be saved") && s.is_saved(&id));
        assert_eq!(there(&s), (String::new(), "Speaker 1 sends it".into(), vec!["Speaker 1".to_string()]));
        fs::remove_dir(&transcript).unwrap();
        // The rest alone can wait.
        block(&details);
        name().unwrap();
        let named = ("Ada".to_string(), "Ada sends it".to_string(), vec!["Ada".to_string()]);
        assert!(there(&s) == named && !s.is_saved(&id));
        fs::remove_dir(&details).unwrap();
        s.settle();
        assert!(s.is_saved(&id));
        assert_eq!(there(&Store::load(s.root.clone())), named);
        let _ = fs::remove_dir_all(&s.root);
    }

    #[test]
    fn brings_back_what_was_put_aside() {
        let s = store("aside");
        let id = s.add(Meeting { started: 1, secs: 60.0, title: "Weekly".into(), ..Default::default() }).unwrap().id;
        let why = || Trouble { text: "No".into(), again: true, ..Default::default() };
        // There is nothing in it yet.
        s.put_aside(&id).unwrap();
        assert!(!s.is_aside(&id) && !s.bring_back(&id, why()).unwrap());
        s.rewrite(&id, |t| (t.lines, t.speakers) = (vec![line(1, "Hello.")], vec![Speaker { id: 1, name: "Ada".into(), ..Default::default() }])).unwrap();
        s.change(&id, |m| m.summary = Some(Summary { overview: "All is well.".into(), ..Default::default() })).unwrap();
        s.put_aside(&id).unwrap();
        s.rewrite(&id, |t| *t = Transcript { lines: vec![line(1, "Hel")], corrected: vec![("Helo".into(), "Hello".into())], ..Default::default() }).unwrap();
        s.change(&id, |m| (m.kind, m.state, m.secs, m.summary, m.notes) = (Kind::File, State::Transcribing, 0.0, None, "Call Ada".into())).unwrap();
        // The first attempt counts for nothing, so a second one puts nothing else in its place.
        s.put_aside(&id).unwrap();
        // After a restart, and only once.
        let s = Store::load(s.root.clone());
        assert!(s.is_aside(&id) && s.bring_back(&id, why()).unwrap() && !s.is_aside(&id) && !s.bring_back(&id, why()).unwrap());
        let (m, t) = (s.get(&id).unwrap(), s.transcript(&id));
        assert_eq!((m.kind, m.state, m.secs, m.notes.as_str(), m.people.as_slice()), (Kind::Computer, State::Ready, 60.0, "Call Ada", &["Ada".to_string()][..]));
        assert_eq!((m.summary.unwrap().overview.as_str(), m.trouble.unwrap().again), ("All is well.", true));
        assert_eq!((t.lines[0].text.as_str(), t.corrected.len()), ("Hello.", 1));
        assert_eq!(Store::load(s.root.clone()).transcript(&id).lines, t.lines);
        let _ = fs::remove_dir_all(&s.root);
    }

    #[test]
    fn finds_meetings() {
        let s = store("find");
        let a = s.add(Meeting { started: 1, title: "Fiyat görüşmesi".into(), ..Default::default() }).unwrap();
        let point = |t: &str| Point { text: t.into(), ..Default::default() };
        s.change(&a.id, |m| m.summary = Some(Summary { decisions: vec![point("İYZİCO komisyonu %2,5 olacak")], ..Default::default() })).unwrap();
        let b = s.add(Meeting { started: 2, title: "Weekly".into(), ..Default::default() }).unwrap();
        let long = format!("{} the Lisbon conference {}", "word ".repeat(60), "more ".repeat(60));
        s.rewrite(&b.id, |t| t.lines = vec![line(1, "Nothing here."), line(1, &long)]).unwrap();
        let ids = |q: &str| s.search(q).into_iter().map(|h| h.id).collect::<Vec<_>>();
        assert_eq!(ids("iyzico"), [a.id.as_str()]);
        assert_eq!(ids("FİYAT komisyon"), [a.id.as_str()]);
        assert_eq!(ids("weekly lisbon"), [b.id.as_str()]);
        assert!(ids("lisbon iyzico").is_empty() && ids("  ").is_empty());
        let hit = &s.search("lisbon")[0];
        assert_eq!(hit.line, Some(1));
        assert!(hit.passage.starts_with('…') && hit.passage.ends_with('…') && hit.passage.contains("Lisbon"), "{}", hit.passage);
        let _ = fs::remove_dir_all(&s.root);
    }
}
