//! From sound to lines: who said what, and when.
//!
//! The recording is written down in pieces of a few minutes while the meeting is still going on,
//! cut where nobody speaks. Speech-to-text models tell voices apart, but number them anew for
//! every piece. To keep people the same throughout, each piece starts with a few seconds of
//! everyone heard before: whatever number the model gives those seconds is that person.

use std::{collections::HashMap, ops::Range, path::PathBuf, sync::Arc};

use anyhow::Result;
use futures_util::future::join_all;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use super::{
    calls::CERTAIN,
    capture::Track,
    echo,
    speech::{self, samples, secs, Clip, RATE},
    stt::{self, Detail, Heard, Spoken},
    summary::rename_in,
};
use crate::{
    audio,
    local::protocol::unspaced,
    providers::{Endpoint, SttStyle},
};

/// The user, when they have a track of their own.
pub const ME: u32 = 0;

/// How many signs there are in [`Transcript::print`].
const PRINT: usize = 60;

/// Something one person said, up to a few sentences. Its position in the transcript never
/// changes: summaries refer to it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    /// Seconds from the start of the recording.
    pub start: f32,
    pub end: f32,
    /// `None` when nobody can tell.
    pub speaker: Option<u32>,
    pub text: String,
    /// It isn't known who, but it was at the microphone and not in the computer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub near: bool,
}

/// A few seconds in which only one person speaks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub track: Track,
    pub start: f32,
    pub end: f32,
}

impl Sample {
    fn secs(&self) -> f32 {
        self.end - self.start
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Speaker {
    pub id: u32,
    /// Empty until it is known.
    pub name: String,
    /// The user of this computer.
    pub me: bool,
    /// The name was typed in, not guessed.
    pub named: bool,
    /// Turned out to be the same person as another speaker.
    pub same_as: Option<u32>,
    pub sample: Option<Sample>,
}

impl Speaker {
    pub fn label(&self) -> String {
        match self {
            s if !s.name.is_empty() => s.name.clone(),
            s if s.me => "Me".into(),
            s => format!("Speaker {}", s.id),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transcript {
    pub lines: Vec<Line>,
    pub speakers: Vec<Speaker>,
    /// How much of the recording has been written down, in samples.
    pub done: u64,
    /// Where something that sounds like speech was last heard, in seconds, whether or not
    /// anything could be made out.
    pub voices: f32,
    /// For how many seconds there was sound at the microphone and from the computer, of what is
    /// written down. `None`: recorded by an older version, which was told what it was.
    pub heard: Option<(f32, f32)>,
    /// What the user has corrected, wrong and right: the same mistakes are likely to come again.
    pub corrected: Vec<(String, String)>,
    pub language: Option<String>,
    /// US dollars paid for it, as far as the provider says.
    pub cost: f64,
}

impl Transcript {
    /// Applies what the user has corrected.
    pub fn correct(&self, text: &mut String) {
        for words in &self.corrected {
            *text = rename_in(text, std::slice::from_ref(words));
        }
    }

    /// Whether others take part through the computer. `known`: an app was seen in a call.
    pub fn is_call(&self, known: bool) -> bool {
        is_call(known, CERTAIN, self.heard)
    }

    /// It was a call. Whoever was heard at the microphone before that was known is the user, if it
    /// was only one.
    pub fn settle(&mut self) {
        let here = |s: &&Speaker| !s.me && s.same_as.is_none() && s.name.is_empty() && s.sample.as_ref().is_some_and(|v| v.track == Track::Mic);
        let alone: Vec<u32> = self.speakers.iter().filter(here).map(|s| s.id).collect();
        match alone[..] {
            [] => {}
            [one] => self.merge(one, ME),
            _ => return,
        }
        for l in self.lines.iter_mut().filter(|l| l.near && l.speaker.is_none()) {
            (l.speaker, l.near) = (Some(ME), false);
        }
    }

    /// The person behind a speaker id.
    pub fn person(&self, mut id: u32) -> Option<&Speaker> {
        for _ in 0..self.speakers.len() {
            let s = self.speakers.iter().find(|s| s.id == id)?;
            match s.same_as {
                Some(other) => id = other,
                None => return Some(s),
            }
        }
        None
    }

    /// Everyone who said something, in the order they were first heard.
    pub fn people(&self) -> Vec<&Speaker> {
        let mut out: Vec<&Speaker> = Vec::new();
        for person in self.lines.iter().filter_map(|l| self.person(l.speaker?)) {
            if !out.iter().any(|p| p.id == person.id) {
                out.push(person);
            }
        }
        out
    }

    /// Who speaks when, small enough for a list: a digit for each of [`PRINT`] stretches of the
    /// meeting, `?` where nobody can tell who it is, `.` where nobody speaks. The user is 0. The
    /// others are counted from 1 in the order they were heard, and after 8 from 1 again: there are
    /// no more colours.
    pub fn print(&self, secs: f32) -> String {
        let Some(last) = self.lines.iter().map(|l| l.end).max_by(f32::total_cmp) else { return String::new() };
        let (mut signs, mut others) = (HashMap::new(), ('1'..='8').cycle());
        for p in self.people() {
            signs.insert(p.id, if p.me { '0' } else { others.next().unwrap_or('?') });
        }
        let step = secs.max(last) / PRINT as f32;
        let sign = |i: usize| {
            let (from, to) = (i as f32 * step, (i + 1) as f32 * step);
            let mut spoken: Vec<(char, f32)> = Vec::new();
            for l in self.lines.iter().filter(|l| l.start < to && l.end > from) {
                let who = l.speaker.and_then(|s| self.person(s)).and_then(|p| signs.get(&p.id)).copied().unwrap_or('?');
                let secs = l.end.min(to) - l.start.max(from);
                match spoken.iter_mut().find(|(w, _)| *w == who) {
                    Some((_, sum)) => *sum += secs,
                    None => spoken.push((who, secs)),
                }
            }
            spoken.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or('.', |(who, _)| who)
        };
        (0..PRINT).map(sign).collect()
    }

    /// What to call each person: their name, or "Speaker 2". The number stays when others get
    /// names, because the record uses it too.
    pub fn labels(&self) -> HashMap<u32, String> {
        self.people().into_iter().map(|p| (p.id, p.label())).collect()
    }

    /// Voices heard for no more than a moment are usually someone else's, misheard. Their lines
    /// stay, without a speaker.
    pub fn drop_strays(&mut self) {
        let mut spoken: HashMap<u32, f32> = HashMap::new();
        for l in &self.lines {
            if let Some(p) = l.speaker.and_then(|s| self.person(s)) {
                *spoken.entry(p.id).or_default() += l.end - l.start;
            }
        }
        let stray = |s: &Speaker| !s.me && s.name.is_empty() && s.same_as.is_none() && spoken.get(&s.id).is_some_and(|t| *t < STRAY);
        let strays: Vec<u32> = self.speakers.iter().filter(|s| stray(s)).map(|s| s.id).collect();
        for l in &mut self.lines {
            if l.speaker.is_some_and(|s| strays.contains(&s)) {
                l.speaker = None;
            }
        }
        self.speakers.retain(|s| !strays.contains(&s.id));
    }

    /// `who` turns out to be `other`.
    pub fn merge(&mut self, who: u32, other: u32) {
        if who == other || self.person(other).is_some_and(|p| p.id == who) {
            return;
        }
        let me = self.speakers.iter().any(|s| s.id == who && s.me);
        for s in &mut self.speakers {
            if s.id == who {
                (s.same_as, s.me) = (Some(other), false);
            } else if s.id == other {
                s.me |= me;
            }
        }
    }

    pub fn next_id(&self) -> u32 {
        self.speakers.iter().map(|s| s.id + 1).max().unwrap_or(1).max(1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Who {
    Known(u32),
    /// Heard for the first time in this piece.
    New(usize),
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
struct Said {
    start: f32,
    end: f32,
    who: Who,
    track: Track,
    text: String,
}

/// What a piece of the recording adds to the transcript.
#[derive(Debug, Clone, Default)]
pub struct Piece {
    upto: u64,
    /// See [`Transcript::voices`].
    voices: Option<f32>,
    said: Vec<Said>,
    /// Voice samples of the people heard for the first time.
    new: Vec<Sample>,
    /// Better samples of people we know.
    better: Vec<(u32, Sample)>,
    language: Option<String>,
    cost: f64,
    /// See [`Transcript::heard`].
    heard: (f32, f32),
    /// Two tracks were recorded, and at the microphone there may be several people.
    near: bool,
}

/// What an app has to play before it counts as a call, in seconds, and as a part of what is said
/// at the microphone meanwhile.
const FAR: (f32, f32) = (3.0, 0.3);

/// It is a call when enough of what is heard comes from the computer; a video somebody shows isn't. If an app was seen in
/// one, that is as good, but where this isn't certain, something has to be heard from there all the same.
fn is_call(known: bool, certain: bool, heard: Option<(f32, f32)>) -> bool {
    heard.is_none_or(|(near, far)| known && certain || far > FAR.0 && (known || far > near * FAR.1))
}

impl Piece {
    pub fn add_to(self, book: &mut Transcript) {
        let mut ids = Vec::new();
        for sample in self.new {
            let id = book.next_id();
            book.speakers.push(Speaker { id, sample: Some(sample), ..Default::default() });
            ids.push(id);
        }
        for (id, sample) in self.better {
            if let Some(s) = book.speakers.iter_mut().find(|s| s.id == id) {
                // What is good enough stays: with every new one the wrong person may slip in.
                if s.sample.as_ref().is_none_or(|old| sample.secs() > old.secs() + 0.5) {
                    s.sample = Some(sample);
                }
            }
        }
        for mut s in self.said {
            let speaker = match s.who {
                Who::Known(id) => Some(id),
                Who::New(n) => ids.get(n).copied(),
                Who::Unknown => None,
            };
            book.correct(&mut s.text);
            let near = self.near && speaker.is_none() && s.track == Track::Mic;
            book.lines.push(Line { start: s.start, end: s.end, speaker, text: s.text, near });
        }
        let (near, far) = book.heard.unwrap_or_default();
        book.heard = Some((near + self.heard.0, far + self.heard.1));
        book.done = self.upto;
        book.voices = self.voices.unwrap_or(book.voices);
        book.cost += self.cost;
        book.language = book.language.take().or(self.language);
    }
}

/// What a model has already heard of the piece that is being written down. It takes several
/// requests, and when one of them fails, the others have been paid for.
#[derive(Default)]
pub struct Memory {
    /// Stays the same until it is done.
    piece: Mutex<Option<Range<u64>>>,
    heard: Mutex<HashMap<String, Heard>>,
}

impl Memory {
    fn clear(&self) {
        *self.piece.lock() = None;
        self.heard.lock().clear();
    }
}

/// Everything needed to write down one meeting.
#[derive(Clone)]
pub struct Scribe {
    pub http: reqwest::Client,
    pub endpoint: Arc<Endpoint>,
    pub model: String,
    pub language: Option<String>,
    /// Names and terms to listen for.
    pub terms: Arc<Vec<String>>,
    /// Where the recording is.
    pub dir: PathBuf,
    /// The computer's sound was recorded too.
    pub computer: bool,
    /// An app was in a call meanwhile, see [`Transcript::is_call`].
    pub call: bool,
    /// Others sit next to the user in a call.
    pub company: bool,
    pub memory: Arc<Memory>,
}

/// Seconds a voice must have been heard to count as a person.
const STRAY: f32 = 1.2;
/// Length of a piece, and where around that a quiet moment is looked for.
const PIECE: (f32, Range<f32>) = (150.0, 105.0..170.0);
/// Until there is a first line, so that the user soon sees whether it works.
const FIRST_PIECE: (f32, Range<f32>) = (45.0, 30.0..58.0);
/// When there is a lot to catch up with.
const LONG_PIECE: (f32, Range<f32>) = (240.0, 195.0..260.0);
/// There is speech in a piece when it fills this part of it: a cough or a door doesn't.
const TALK: f32 = 0.1;
/// Seconds of everyone's voice at the start of a request.
const VOICE: Range<f32> = 1.6..5.5;
/// Models without times get this much at once, so that we know when something was said.
const SHORT: f32 = 25.0;

impl Scribe {
    /// The next piece to write down, once there is enough of it. `available` samples have been
    /// recorded; `ended` when there won't be more.
    fn next(&self, done: u64, first: bool, available: u64, ended: bool) -> Option<Range<u64>> {
        let mut begun = self.memory.piece.lock();
        let going_on = begun.take().filter(|p| p.start == done && p.end <= available);
        *begun = going_on.or_else(|| self.cut(done, first, available, ended));
        begun.clone()
    }

    fn cut(&self, done: u64, first: bool, available: u64, ended: bool) -> Option<Range<u64>> {
        let left = secs(available.saturating_sub(done) as usize);
        let (_, window) = if left > LONG_PIECE.0 * 1.5 {
            LONG_PIECE
        } else if first && !ended {
            FIRST_PIECE
        } else {
            PIECE
        };
        if left <= window.end {
            return (ended && available > done).then_some(done..available);
        }
        let at = |s: f32| done + samples(s) as u64;
        let window = at(window.start)..at(window.end);
        let tracks: Vec<Vec<f32>> = self.tracks().iter().filter_map(|t| t.read(&self.dir, window.clone()).ok()).collect();
        let tracks: Vec<&[f32]> = tracks.iter().map(Vec::as_slice).collect();
        Some(done..window.start + speech::cut(&tracks) as u64)
    }

    fn tracks(&self) -> &'static [Track] {
        if self.computer { &[Track::Mic, Track::System] } else { &[Track::Mic] }
    }

    /// Writes down the next piece. `None` when there isn't enough to go on yet, or nothing left.
    pub async fn step(&self, book: &Transcript, available: u64, ended: bool) -> Result<Option<Piece>> {
        let this = self.clone();
        let (done, first) = (book.done, book.lines.is_empty());
        let prepared = tokio::task::spawn_blocking(move || -> Result<_> {
            let Some(range) = this.next(done, first, available, ended) else { return Ok(None) };
            let heard = Track::Mic.read(&this.dir, range.clone())?;
            let system = if this.computer { Track::System.read(&this.dir, range.clone())? } else { vec![] };
            let (mic, echo) = match echo::cancel(&heard, &system) {
                Some((clean, delay)) => ((speech::find_in_rest(&clean, &heard), clean), Some(delay)),
                None => ((speech::find(&heard), heard), None),
            };
            let system = (speech::find(&system), system);
            Ok(Some((range, mic, system, echo)))
        })
        .await??;
        let Some((range, mic, system, echo)) = prepared else { return Ok(None) };
        let long = |found: &[Range<usize>]| secs(found.iter().map(ExactSizeIterator::len).sum());
        let heard = (long(&mic.0), long(&system.0));
        // In a call there is one person at the microphone.
        let so_far = book.heard.map(|(near, far)| (near + heard.0, far + heard.1));
        let alone = self.computer && !self.company && is_call(self.call, CERTAIN, so_far);
        let voices = [&mic.0, &system.0]
            .into_iter()
            .filter(|found| found.iter().map(ExactSizeIterator::len).sum::<usize>() as f32 > (range.end - range.start) as f32 * TALK)
            .filter_map(|found| Some(secs(range.start as usize + found.last()?.end)))
            .reduce(f32::max);

        let (own, others) = tokio::join!(self.listen(book, Track::Mic, alone, mic, range.start), self.listen(book, Track::System, false, system, range.start));
        let (mut own, others) = (own?, others?);
        if let Some(delay) = echo {
            own.forget_echo(&others, delay);
        }
        let (mut mic, system) = (own.understand(), others.understand());
        if echo.is_some() {
            mic.said = without_echo(mic.said, &system.said);
        }
        let offset = mic.new.len();
        let theirs = system.said.into_iter().map(|s| match s.who {
            Who::New(n) => Said { who: Who::New(n + offset), ..s },
            _ => s,
        });
        let mut piece = Piece {
            upto: range.end,
            voices,
            said: mic.said.into_iter().chain(theirs).collect(),
            new: mic.new.into_iter().chain(system.new).collect(),
            better: mic.better.into_iter().chain(system.better).collect(),
            language: system.language.or(mic.language),
            cost: mic.cost + system.cost,
            heard,
            near: self.computer && !alone,
        };
        piece.said.sort_by(|a, b| a.start.total_cmp(&b.start));
        self.memory.clear();
        Ok(Some(piece))
    }

    /// Has the stretches with speech written down that were found in `audio`, which begins at
    /// sample `from` of the recording. `alone`: there is only the user to hear.
    async fn listen(&self, book: &Transcript, track: Track, alone: bool, (found, audio): (Vec<Range<usize>>, Vec<f32>), from: u64) -> Result<Answer> {
        let from = from as usize;
        if found.is_empty() {
            return Ok(Answer::default());
        }
        let can = stt::abilities(&self.http, &self.endpoint, &self.model).await.best(!alone);
        if can == Detail::Text {
            return self.listen_bit_by_bit(track, alone, &audio, found, from).await;
        }
        let split = !alone && can == Detail::Speakers;
        let mut clip = Clip::default();
        let mut known: Vec<u32> = vec![];
        if split {
            let most = if self.endpoint.info.stt == SttStyle::Local { crate::local::PEOPLE } else { 10 };
            for (id, sample) in voices(book, track, most) {
                let range = samples(sample.start) as u64..samples(sample.end) as u64;
                if let Ok(voice) = track.read(&self.dir, range) {
                    clip.add(&voice, 0);
                    known.push(id);
                }
            }
            // Whoever is heard next may be the one who was heard last.
            clip.pause();
        }
        for r in &found {
            clip.add(&audio[r.clone()], from + r.start);
        }
        let heard = self.transcribe(&clip, split).await?;
        if heard.spoken.is_empty() && !heard.text.is_empty() {
            // The model can't tell the time after all.
            return self.listen_bit_by_bit(track, alone, &audio, found, from).await;
        }
        Ok(Answer { heard, clip, known, track: Some(track), only: alone.then_some(ME), done: None })
    }

    async fn transcribe(&self, clip: &Clip, speakers: bool) -> Result<Heard> {
        let wav = Arc::new(audio::encode_wav(&clip.samples, RATE as u32)?);
        let name = format!("{} {} {:?} {:?} {speakers} {}", self.endpoint.info.id, self.model, self.language, self.terms, crate::files::digest(&wav));
        if let Some(heard) = self.memory.heard.lock().get(&name) {
            return Ok(heard.clone());
        }
        let request = stt::Request {
            model: &self.model,
            wav,
            secs: clip.secs(),
            language: self.language.as_deref(),
            terms: &self.terms,
            speakers,
        };
        let heard = stt::transcribe(&self.http, &self.endpoint, &request).await?;
        self.memory.heard.lock().insert(name, heard.clone());
        Ok(heard)
    }

    /// For models that return nothing but text: short clips, so that we know when it was said.
    async fn listen_bit_by_bit(&self, track: Track, alone: bool, audio: &[f32], found: Vec<Range<usize>>, from: usize) -> Result<Answer> {
        let who = if alone { Who::Known(ME) } else { Who::Unknown };
        let mut piece = Piece::default();
        let groups = group(audio, found);
        for batch in groups.chunks(4) {
            let clips = batch.iter().map(|ranges| {
                let mut clip = Clip::default();
                ranges.iter().for_each(|r| clip.add(&audio[r.clone()], from + r.start));
                async move { self.transcribe(&clip, false).await }
            });
            for (heard, ranges) in join_all(clips).await.into_iter().zip(batch) {
                let heard = heard?;
                piece.cost += heard.cost;
                piece.language = piece.language.or(heard.language);
                let (first, last) = (&ranges[0], &ranges[ranges.len() - 1]);
                if !heard.text.is_empty() {
                    piece.said.push(Said { start: secs(from + first.start), end: secs(from + last.end), who, track, text: heard.text });
                }
            }
        }
        Ok(Answer { done: Some(piece), ..Default::default() })
    }
}

/// Puts stretches of speech together into clips of up to [`SHORT`] seconds, and cuts longer ones.
fn group(audio: &[f32], found: Vec<Range<usize>>) -> Vec<Vec<Range<usize>>> {
    let mut parts = Vec::new();
    for mut r in found {
        while r.len() > samples(SHORT) {
            let window = r.start + samples(SHORT * 0.5)..r.start + samples(SHORT);
            let cut = window.start + speech::cut(&[&audio[window]]);
            parts.push(r.start..cut);
            r.start = cut;
        }
        parts.push(r);
    }
    let mut groups: Vec<Vec<Range<usize>>> = Vec::new();
    for r in parts {
        match groups.last_mut() {
            Some(g) if r.end - g[0].start <= samples(SHORT) => g.push(r),
            _ => groups.push(vec![r]),
        }
    }
    groups
}

/// The voice samples to send along: everyone's, or those of the busiest `most` people.
fn voices(book: &Transcript, track: Track, most: usize) -> Vec<(u32, Sample)> {
    let mut spoken: HashMap<u32, f32> = HashMap::new();
    for l in &book.lines {
        if let Some(s) = l.speaker {
            *spoken.entry(s).or_default() += l.end - l.start;
        }
    }
    let mut out: Vec<(u32, Sample)> =
        book.speakers.iter().filter_map(|s| Some((s.id, s.sample.clone().filter(|v| v.track == track)?))).collect();
    out.sort_by(|a, b| spoken.get(&b.0).unwrap_or(&0.0).total_cmp(spoken.get(&a.0).unwrap_or(&0.0)));
    out.truncate(most);
    out
}

/// What a model heard in one track.
#[derive(Default)]
struct Answer {
    heard: Heard,
    /// What it was given: the voices of the `known` people, then the recording.
    clip: Clip,
    known: Vec<u32>,
    track: Option<Track>,
    /// There was just one person to hear.
    only: Option<u32>,
    /// There is nothing left to understand.
    done: Option<Piece>,
}

impl Answer {
    /// Leaves out the words that were also said on the other track, at the same moment: the
    /// microphone hears them again, `delay` seconds later.
    fn forget_echo(&mut self, others: &Answer, delay: f32) {
        /// The two clips are written down one by one, and the times are only roughly right.
        const NEAR: f32 = 0.5;
        if !self.heard.words || !others.heard.words {
            return;
        }
        let word = |w: &Spoken| bare(&w.text).concat();
        let theirs: Vec<(f32, String)> = others.heard.spoken.iter().map(|w| (others.clip.original(w.start), word(w))).collect();
        let clip = &self.clip;
        self.heard.spoken.retain(|w| {
            let (at, text) = (clip.original(w.start) - delay, word(w));
            let near = theirs.partition_point(|(t, _)| *t < at - NEAR);
            !theirs[near..].iter().take_while(|(t, _)| *t < at + NEAR).any(|(_, other)| *other == text)
        });
    }

    fn understand(self) -> Piece {
        match (self.done, self.track) {
            (Some(piece), _) => piece,
            (None, Some(track)) => understand(self.heard, &self.clip, &self.known, track, self.only),
            _ => Piece::default(),
        }
    }
}

/// Turns the model's answer about `clip` into what was said in the recording. The clip begins
/// with the voices of the `known` people. With `only` there is just one person to hear.
fn understand(heard: Heard, clip: &Clip, known: &[u32], track: Track, only: Option<u32>) -> Piece {
    let mut spoken = heard.spoken;
    if heard.words {
        smooth(&mut spoken);
    }
    // Which number did the people we know get?
    let mut overlap: HashMap<(usize, String), f32> = HashMap::new();
    let mut rest = Vec::new();
    for s in spoken {
        match clip.part(s.start, s.end) {
            Some(part) if part < known.len() => {
                if let Some(voice) = s.voice {
                    *overlap.entry((part, voice)).or_default() += s.end - s.start;
                }
            }
            Some(_) => rest.push(s),
            None => {}
        }
    }
    // The numbers begin and end only roughly where they should. A moment of somebody's sample
    // doesn't make them the one who has that number.
    let mut whole = vec![0f32; known.len()];
    overlap.iter().for_each(|((part, _), secs)| whole[*part] += secs);
    let mut pairs: Vec<((usize, String), f32)> = overlap.into_iter().filter(|((part, _), secs)| *secs >= whole[*part] / 3.0).collect();
    pairs.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut names: HashMap<String, Who> = HashMap::new();
    let mut settled = vec![false; known.len()];
    // First everyone gets the number most of their seconds were given ...
    for ((part, voice), _) in &pairs {
        if !settled[*part] && !names.contains_key(voice) {
            settled[*part] = true;
            names.insert(voice.clone(), Who::Known(known[*part]));
        }
    }
    let certain = names.clone();
    // ... and then a second one, if nobody else has a claim to it.
    for ((part, voice), _) in pairs {
        names.entry(voice).or_insert(Who::Known(known[part]));
    }

    let mut lines = lines(rest, clip, heard.words, track);
    let mut piece = Piece { cost: heard.cost, language: heard.language, ..Default::default() };
    // The clearest seconds of a voice: a long line, from its beginning.
    let sample_of = |l: &Said| Sample { track, start: l.start, end: l.end.min(l.start + VOICE.end) };
    if let Some(id) = only {
        // Should others come to sit there, it is known who this is.
        let clearest = lines.iter().map(|(l, _)| sample_of(l)).filter(|s| s.secs() >= VOICE.start).max_by(|a, b| a.secs().total_cmp(&b.secs()));
        piece.better = clearest.map(|s| (id, s)).into_iter().collect();
        piece.said = lines.into_iter().map(|(l, _)| Said { who: Who::Known(id), ..l }).collect();
        return piece;
    }
    let mut best: HashMap<String, Sample> = HashMap::new();
    for (l, voice) in &lines {
        let Some(voice) = voice else { continue };
        let sample = sample_of(l);
        if sample.secs() >= VOICE.start && best.get(voice).is_none_or(|b| sample.secs() > b.secs() + 0.5) {
            best.insert(voice.clone(), sample);
        }
    }
    for (l, voice) in &mut lines {
        let Some(voice) = voice else { continue };
        let who = *names.entry(voice.clone()).or_insert_with(|| match best.get(voice) {
            Some(sample) => {
                piece.new.push(sample.clone());
                Who::New(piece.new.len() - 1)
            }
            // A word or two from someone we can't recognise again.
            None => Who::Unknown,
        });
        l.who = who;
    }
    piece.better = certain.iter().filter_map(|(voice, who)| if let Who::Known(id) = who { Some((*id, best.get(voice)?.clone())) } else { None }).collect();
    piece.said = lines.into_iter().map(|(l, _)| l).collect();
    piece
}

/// A word or two in the middle of someone's sentence that were given to somebody else.
fn smooth(words: &mut [Spoken]) {
    let mut i = 1;
    while i < words.len() {
        if words[i].voice == words[i - 1].voice {
            i += 1;
            continue;
        }
        let mut end = i;
        while end < words.len() && words[end].voice == words[i].voice {
            end += 1;
        }
        let brief = end - i <= 2 && words[end - 1].end - words[i].start < 0.8;
        let inside = end < words.len()
            && words[end].voice == words[i - 1].voice
            && words[i].start - words[i - 1].end < 0.25
            && words[end].start - words[end - 1].end < 0.25
            && !ends_sentence(&words[i - 1].text)
            && !ends_sentence(&words[end - 1].text);
        if brief && inside {
            let voice = words[i - 1].voice.clone();
            words[i..end].iter_mut().for_each(|w| w.voice.clone_from(&voice));
        }
        i = end;
    }
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(['"', '”', '’', ')', '»']).ends_with(['.', '?', '!', '…', '。', '？', '！', '؟', '।'])
}

/// Puts words together into lines, with times in the recording: a new line starts with another
/// voice, after a pause, and at the end of a sentence once it is long enough to stand alone.
fn lines(spoken: Vec<Spoken>, clip: &Clip, words: bool, track: Track) -> Vec<(Said, Option<String>)> {
    let mut out: Vec<(Said, Option<String>)> = Vec::new();
    for s in spoken {
        let (start, end) = clip.stretch(s.start, s.end);
        if let Some((last, voice)) = out.last_mut() {
            let secs = last.end - last.start;
            let full = ends_sentence(&last.text) && (secs > 10.0 || last.text.chars().count() > 160) || secs > 40.0;
            if words && *voice == s.voice && start - last.end < 1.5 && !full {
                if !(last.text.ends_with(unspaced) || s.text.starts_with(unspaced)) {
                    last.text.push(' ');
                }
                last.text.push_str(&s.text);
                last.end = end.max(last.end);
                continue;
            }
        }
        out.push((Said { start, end: end.max(start), who: Who::Unknown, track, text: s.text }, s.voice));
    }
    out
}

fn bare(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>())
        .filter(|w| !w.is_empty())
        .collect()
}

/// How much of `a` also appears in `b`, in the same order (0 to 1).
fn repeated(a: &[String], b: &[String]) -> f32 {
    if a.is_empty() {
        return 0.0;
    }
    let mut row = vec![0usize; b.len() + 1];
    for x in a {
        let mut diagonal = 0;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if x == y { diagonal + 1 } else { above.max(row[j]) };
            diagonal = above;
        }
    }
    row[b.len()] as f32 / a.len() as f32
}

/// Drops the user's lines that only repeat what the others said at that moment: their voices,
/// picked up by the microphone.
fn without_echo(own: Vec<Said>, others: &[Said]) -> Vec<Said> {
    own.into_iter()
        .filter(|l| {
            let around: Vec<String> =
                others.iter().filter(|o| o.start < l.end + 1.0 && o.end > l.start - 1.0).flat_map(|o| bare(&o.text)).collect();
            let words = bare(&l.text);
            // "Yes" said by both is not an echo.
            let limit = if words.len() < 4 { 2.0 } else { 0.7 };
            repeated(&words, &around) < limit
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, start: f32, voice: &str) -> Spoken {
        Spoken { start, end: start + 0.4, text: text.into(), voice: Some(voice.into()) }
    }

    fn heard(spoken: Vec<Spoken>) -> Heard {
        Heard { text: "…".into(), spoken, words: true, cost: 0.5, language: Some("en".into()) }
    }

    fn tone(secs: f32) -> Vec<f32> {
        vec![0.1; samples(secs)]
    }

    #[test]
    fn people_stay_the_same_across_pieces() {
        let mut book = Transcript::default();
        // First piece: two voices nobody knows, one of them only for a moment.
        let mut clip = Clip::default();
        clip.add(&tone(12.0), 0);
        let mut spoken: Vec<Spoken> = (0..10).map(|i| word("ja", i as f32 * 0.45, "0")).collect();
        spoken.extend((0..10).map(|i| word("no", 5.0 + i as f32 * 0.45, "1")));
        spoken.push(word("Hm.", 11.0, "2"));
        let piece = understand(heard(spoken), &clip, &[], Track::System, None);
        assert_eq!(piece.new.len(), 2);
        piece.add_to(&mut book);
        assert_eq!(book.lines.iter().map(|l| l.speaker).collect::<Vec<_>>(), [Some(1), Some(2), None]);

        // Second piece: both again, with other numbers, and someone new.
        let known = voices(&book, Track::System, 10);
        assert_eq!(known.len(), 2);
        let mut clip = Clip::default();
        for (_, s) in &known {
            clip.add(&tone(s.secs()), 0);
        }
        let first = known[0].1.secs() + 0.5;
        clip.add(&tone(20.0), samples(100.0));
        let begin = first + known[1].1.secs() + 0.5;
        let mut spoken = vec![word("a", 1.0, "7"), word("b", first + 1.0, "5")];
        spoken.extend((0..8).map(|i| word("x", begin + 1.0 + i as f32 * 0.45, "5")));
        spoken.extend((0..8).map(|i| word("y", begin + 6.0 + i as f32 * 0.45, "9")));
        spoken.extend((0..8).map(|i| word("z", begin + 12.0 + i as f32 * 0.45, "7")));
        let ids: Vec<u32> = known.iter().map(|k| k.0).collect();
        let piece = understand(heard(spoken), &clip, &ids, Track::System, None);
        piece.add_to(&mut book);
        let last: Vec<Option<u32>> = book.lines[3..].iter().map(|l| l.speaker).collect();
        assert_eq!(last, [Some(ids[1]), Some(3), Some(ids[0])]);
        assert!((book.lines[3].start - 101.0).abs() < 0.01, "{}", book.lines[3].start);
        assert_eq!(book.cost, 1.0);
        let labels = book.labels();
        assert_eq!((labels[&1].as_str(), labels[&3].as_str()), ("Speaker 1", "Speaker 3"));
    }

    #[test]
    fn whoever_waited_for_the_call_is_the_user() {
        let sample = |track| Some(Sample { track, start: 0.0, end: 4.0 });
        let near = Line { near: true, ..Default::default() };
        let book = |own: u32| {
            let me = Speaker { id: ME, me: true, ..Default::default() };
            let here = (1..=own).map(|id| Speaker { id, sample: sample(Track::Mic), ..Default::default() });
            let there = Speaker { id: 9, sample: sample(Track::System), ..Default::default() };
            Transcript { speakers: [me].into_iter().chain(here).chain([there]).collect(), lines: vec![near.clone(), Line::default()], ..Default::default() }
        };
        for (own, user) in [(0, Some(ME)), (1, Some(ME)), (2, None)] {
            let mut t = book(own);
            t.settle();
            assert_eq!(t.lines.iter().map(|l| l.speaker).collect::<Vec<_>>(), [user, None], "{own} at the microphone");
            assert_eq!(t.person(1).map(|p| p.id), [None, Some(ME), Some(1)][own as usize]);
        }
        // An older meeting was a call when both sides were recorded.
        let heard = |near, far| Transcript { heard: Some((near, far)), ..Default::default() };
        assert!(Transcript::default().is_call(false) && heard(60.0, 40.0).is_call(false) && heard(60.0, 10.0).is_call(true));
        assert!(!heard(0.0, 0.0).is_call(false) && !heard(60.0, 10.0).is_call(false) && !heard(1.0, 2.0).is_call(false));
        // An app that may only listen says nothing until somebody is heard from the computer.
        assert!(is_call(true, true, Some((9.0, 0.0))) && !is_call(true, false, Some((9.0, 0.0))) && is_call(true, false, Some((60.0, 10.0))));
        assert_eq!(heard(9.0, 0.0).is_call(true), CERTAIN);
    }

    /// The model splits Ada's sample between two numbers, one of which is Bob's.
    #[test]
    fn everyone_gets_a_voice_of_their_own() {
        let mut clip = Clip::default();
        clip.add(&tone(5.4), 0);
        clip.add(&tone(2.0), 0);
        clip.add(&tone(20.0), samples(100.0));
        let segment = |start: f32, end: f32, voice: &str| Spoken { start, end, ..word("Well.", start, voice) };
        let spoken = vec![segment(0.0, 3.4, "0"), segment(3.4, 5.4, "1"), segment(5.9, 7.4, "1"), segment(9.4, 14.4, "0"), segment(16.4, 21.4, "1")];
        let piece = understand(Heard { words: false, ..heard(spoken) }, &clip, &[1, 2], Track::System, None);
        assert_eq!(piece.said.iter().map(|s| s.who).collect::<Vec<_>>(), [Who::Known(1), Who::Known(2)]);
        // A sample is only replaced by a clearly longer one.
        let sample = |secs: f32| Some(Sample { track: Track::System, start: 0.0, end: secs });
        let mut book = Transcript { speakers: vec![Speaker { id: 1, sample: sample(5.4), ..Default::default() }, Speaker { id: 2, sample: sample(2.0), ..Default::default() }], ..Default::default() };
        piece.add_to(&mut book);
        let lengths: Vec<f32> = book.speakers.iter().map(|s| s.sample.as_ref().unwrap().secs()).collect();
        assert!((lengths[0] - 5.4).abs() < 0.01 && (lengths[1] - 5.0).abs() < 0.01, "{lengths:?}");
    }

    #[test]
    fn the_first_lines_come_soon() {
        let dir = std::env::temp_dir().join(format!("od-first-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Speech with a pause every ten seconds.
        let pcm: Vec<u8> = (0..samples(400.0)).flat_map(|i| (if secs(i) % 10.0 < 9.0 { (i as f32 * 0.4).sin() * 6000.0 } else { 0.0 } as i16).to_le_bytes()).collect();
        std::fs::write(Track::Mic.path(&dir), pcm).unwrap();
        let endpoint = Arc::new(Endpoint { info: crate::providers::info("custom").unwrap(), base_url: String::new(), api_key: String::new() });
        let scribe = Scribe { http: crate::providers::client(), endpoint, model: String::new(), language: None, terms: Arc::default(), dir: dir.clone(), computer: false, call: false, company: false, memory: Arc::default() };
        let next = |first: bool, available: f32, ended: bool| scribe.cut(0, first, samples(available) as u64, ended).map(|r| secs(r.end as usize));
        assert!(next(true, 57.0, false).is_none() && next(false, 165.0, false).is_none());
        let end = next(true, 59.0, false).unwrap();
        assert!((30.0..58.0).contains(&end) && end % 10.0 > 8.9, "{end}");
        let end = next(false, 171.0, false).unwrap();
        assert!((105.0..170.0).contains(&end) && end % 10.0 > 8.9, "{end}");
        // A lot to catch up with, and what is left at the end.
        assert!((195.0..260.0).contains(&next(true, 400.0, false).unwrap()));
        assert_eq!(next(true, 100.0, true), Some(100.0));
        // What has been begun stays as it is, unless the recording turns out to be shorter.
        let same = |available: f32, ended: bool| scribe.next(0, true, samples(available) as u64, ended).map(|r| r.end);
        let begun = same(59.0, false);
        assert!(begun.is_some() && same(400.0, false) == begun && same(400.0, true) == begun);
        assert_eq!(same(20.0, true), Some(samples(20.0) as u64));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A model that is given somebody's sample, and then a minute of the meeting.
    fn told(sample: f32, spoken: &[(f32, f32, &str)], book: &mut Transcript) -> Vec<Option<u32>> {
        let mut clip = Clip::default();
        clip.add(&vec![0.1; samples(sample)], samples(10.0));
        clip.add(&vec![0.1; samples(60.0)], samples(100.0));
        let spoken = spoken.iter().map(|(start, end, voice)| Spoken { start: *start, end: *end, ..word("Well.", *start, voice) }).collect();
        understand(Heard { text: "x".into(), spoken, ..Default::default() }, &clip, &[1], Track::System, None).add_to(book);
        book.lines.iter().map(|l| l.speaker).collect()
    }

    #[test]
    fn a_moment_of_a_sample_proves_nothing() {
        let ada = |secs: f32| Speaker { id: 1, name: "Ada".into(), named: true, sample: Some(Sample { track: Track::System, start: 10.0, end: 10.0 + secs }), ..Default::default() };
        // Half a second of Ada's sample got the number of somebody new.
        let mut book = Transcript { speakers: vec![ada(5.4)], ..Default::default() };
        assert_eq!(told(5.4, &[(0.0, 4.9, "0"), (4.9, 5.4, "1"), (6.4, 14.0, "0"), (15.0, 60.0, "1")], &mut book), [Some(1), Some(2)]);
        // Nor does it if Ada says nothing in this piece, and her sample stays hers.
        let mut book = Transcript { speakers: vec![ada(3.0)], ..Default::default() };
        assert_eq!(told(3.0, &[(0.0, 2.6, "0"), (2.6, 3.0, "1"), (4.0, 30.0, "1")], &mut book), [Some(2)]);
        assert_eq!(book.speakers[0].sample.as_ref().unwrap().start, 10.0);
        // Half of it: the model took her for two people. A better sample only comes from the first.
        let mut book = Transcript { speakers: vec![ada(3.0)], ..Default::default() };
        assert_eq!(told(3.0, &[(0.0, 1.7, "0"), (1.7, 3.0, "1"), (4.0, 30.0, "1")], &mut book), [Some(1)]);
        assert_eq!(book.speakers[0].sample.as_ref().unwrap().start, 10.0);
    }

    #[test]
    fn merged_people_are_one() {
        let mut book = Transcript {
            lines: [1, 2, 3].map(|s| Line { speaker: Some(s), text: "x".into(), ..Default::default() }).to_vec(),
            speakers: [1, 2, 3].map(|id| Speaker { id, ..Default::default() }).to_vec(),
            ..Default::default()
        };
        book.speakers[2].same_as = Some(1);
        book.speakers[0].name = "Ada".into();
        assert_eq!(book.people().iter().map(|p| p.id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(book.person(3).unwrap().name, "Ada");
        // Even a circle comes to an end.
        book.speakers[0].same_as = Some(3);
        assert!(book.person(3).is_none());
    }

    #[test]
    fn the_print_shows_who_speaks_when() {
        let line = |start: f32, end: f32, speaker: Option<u32>| Line { start, end, speaker, text: "x".into(), ..Default::default() };
        let person = |id: u32| Speaker { id, me: id == ME, ..Default::default() };
        let mut book = Transcript { speakers: (0..=10).map(person).collect(), ..Default::default() };
        assert_eq!(book.print(60.0), "");
        // One sign for each second.
        book.lines = vec![line(0.0, 4.0, Some(7)), line(5.0, 9.6, Some(ME)), line(9.6, 20.0, Some(3)), line(20.0, 22.0, None)];
        assert_eq!(book.print(60.0), format!("1111.00000{}??{}", "2".repeat(10), ".".repeat(38)));
        // Two who turned out to be one have one colour, and those who are left move up.
        book.speakers[7].same_as = Some(3);
        assert!(book.print(60.0).starts_with("1111.000001111111111??"));
        // The recording can't be shorter than what was said in it.
        assert_eq!(book.print(0.0).len(), 60);
        assert!(book.print(0.0).ends_with('?'));
        // After eight others the colours begin again.
        book.speakers[7].same_as = None;
        book.lines = (1..=10).map(|i| line(i as f32 * 6.0 - 6.0, i as f32 * 6.0, Some(i))).collect();
        let print: Vec<char> = book.print(60.0).chars().step_by(6).collect();
        assert_eq!(print.iter().collect::<String>(), "1234567812");
    }

    #[test]
    fn a_stray_word_stays_in_its_sentence() {
        let mut words = vec![word("we", 0.0, "a"), word("ship", 0.45, "a"), word("it", 0.9, "b"), word("on", 1.35, "a"), word("Monday.", 1.8, "a"), word("Yes.", 2.3, "b"), word("Good.", 2.8, "a")];
        smooth(&mut words);
        let voices: String = words.iter().map(|w| w.voice.clone().unwrap()).collect();
        assert_eq!(voices, "aaaaaba", "an answer is not a stray word");
    }

    #[test]
    fn lines_break_at_pauses_and_sentences() {
        let mut clip = Clip::default();
        clip.add(&tone(60.0), 0);
        let mut words: Vec<Spoken> = (0..30).map(|i| word(if i % 5 == 4 { "end." } else { "word" }, i as f32 * 0.5, "a")).collect();
        words.push(word("Later.", 20.0, "a"));
        let lines: Vec<String> = lines(words, &clip, true, Track::Mic).into_iter().map(|(l, _)| l.text).collect();
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[0].ends_with("end."));
        assert_eq!(lines[2], "Later.");
    }

    #[test]
    fn echoes_are_dropped() {
        let say = |start: f32, text: &str| Said { start, end: start + 3.0, who: Who::Unknown, track: Track::Mic, text: text.into() };
        let others = [say(10.0, "The release moves to the end of January."), say(20.0, "Yes.")];
        let own = vec![say(10.3, "release moves to the end of January"), say(14.5, "I will tell the customers about it"), say(20.2, "Yes."), say(40.0, "The release moves to the end of January.")];
        let left: Vec<f32> = without_echo(own, &others).iter().map(|l| l.start).collect();
        assert_eq!(left, [14.5, 20.2, 40.0]);
    }

    #[test]
    fn the_microphone_hears_words_twice() {
        let answer = |spoken: Vec<Spoken>, from: f32| {
            let mut clip = Clip::default();
            clip.add(&tone(20.0), samples(from));
            Answer { heard: heard(spoken), clip, ..Default::default() }
        };
        let others = answer(vec![word("Yes,", 5.0, "0"), word("I'll", 5.4, "0"), word("write.", 5.8, "0")], 100.0);
        // The same moment, although this clip begins somewhere else.
        let mut own = answer(vec![word("Can", 13.0, "0"), word("you?", 13.4, "0"), word("Yes.", 15.2, "0"), word("write", 19.0, "0")], 90.0);
        own.forget_echo(&others, 0.2);
        assert_eq!(own.heard.spoken.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["Can", "you?", "write"]);
    }

    #[test]
    fn groups_for_models_without_times() {
        let audio = vec![0.1; samples(120.0)];
        let at = |a: f32, b: f32| samples(a)..samples(b);
        let groups = group(&audio, vec![at(0.0, 5.0), at(8.0, 20.0), at(24.0, 30.0), at(40.0, 110.0)]);
        assert!(groups.iter().all(|g| g[g.len() - 1].end - g[0].start <= samples(SHORT)));
        assert_eq!(groups[0].len(), 2);
        let total: usize = groups.iter().flatten().map(|r| r.len()).sum();
        assert_eq!(total, samples(5.0) + samples(12.0) + samples(6.0) + samples(70.0));
    }
}
