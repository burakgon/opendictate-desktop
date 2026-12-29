//! Plays what happens in the right order, and gives everything the time to be seen: the text may
//! be there before the voice has come together. Nobody waits for any of this, the text is typed
//! long before.
//!
//! src/strip/story.ts is the same for Windows and Linux. Whoever changes one changes both.

use std::collections::VecDeque;

use super::voice::{Doing, Hue, Mood, Sheet, Voice, LEAVES};
use crate::{
    ear::Heard,
    engine::{Act, Mode, Status},
    words::Word,
};

/// Seconds until the voice has come together, and until all of the words are there: when somebody has
/// to wait anyway, and when the text is typed already.
const GATHERS: f32 = 0.5;
const READS: f32 = 0.66;
const READS_QUICK: f32 = 0.38;
/// A long text is only opened when there is time to read it. If it isn't typed after that many
/// seconds, there is.
const WAITS: f32 = 0.35;
/// Seconds until the words are put right.
const TURNS: f32 = 0.24;
/// Seconds the tick is there, and the tick with something to read.
const TICK: f32 = 0.6;
const TICK_SAYS: f32 = 1.9;

/// What whoever holds the key for a command is asked.
pub const ASKS: &str = "Say what you want";

/// What a command is about, as soon as that is known.
fn task(s: &Status) -> Option<&'static str> {
    if s.step != Some("thinking") {
        return None;
    }
    let selected = s.mode == Mode::Action || s.selection_chars? > 0;
    Some(if selected { "Changing the selected text" } else { "Writing something new" })
}

/// Something to read beside the moon.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub mood: Mood,
    pub title: String,
    pub detail: String,
    /// What is written on the button, and what it does.
    pub does: Option<(&'static str, Act)>,
}

impl Note {
    fn say(mood: Mood, title: &str) -> Self {
        Self { mood, title: title.into(), detail: String::new(), does: None }
    }

    /// What a status says where there is no light to show it.
    fn plain(s: &Status) -> Option<Self> {
        Some(match (s.phase, s.step) {
            ("recording", _) => Self::say(Mood::None, if s.mode == Mode::Command { ASKS } else { "Listening" }),
            ("processing", Some("thinking")) => Self::say(Mood::None, "Thinking"),
            ("processing", _) => Self::say(Mood::None, "Writing it down"),
            ("done", _) => return Self::of(s).or_else(|| Some(Self::say(Mood::Tick, "Inserted"))),
            _ => return None,
        })
    }

    /// What a status has to say, if it does.
    pub fn of(s: &Status) -> Option<Self> {
        let line = |t: &Option<String>| t.as_deref().unwrap_or_default().replace('\n', " ").trim().to_string();
        let title = line(&s.message);
        Some(match s.phase {
            "cancelled" => Self::say(Mood::None, if title.is_empty() { "Cancelled" } else { &title }),
            "done" if title == "Copied to clipboard" => Self::say(Mood::Tick, "Copied, ready to paste"),
            "error" => {
                let again = s.act == Some(Act::Retry);
                Self {
                    mood: Mood::Fails,
                    title: if title.is_empty() { "That didn’t work.".into() } else { title },
                    detail: if again { "What you said is saved.".into() } else { String::new() },
                    does: again.then_some(("Try again", Act::Retry)),
                }
            }
            "notice" => Self {
                mood: match (s.about, &s.act) {
                    ("recording", _) => Mood::Red,
                    ("error", _) => Mood::Fails,
                    (_, Some(Act::RecordCall | Act::HearPlaying)) => Mood::Asks,
                    _ => Mood::Tick,
                },
                title,
                detail: line(&s.detail),
                does: s.act.clone().map(|a| {
                    let name = match a {
                        Act::RecordCall => "Record",
                        Act::Unlearn(_) => "Undo",
                        Act::HearPlaying => "Allow",
                        _ => "Open",
                    };
                    (name, a)
                }),
            },
            _ => return None,
        })
    }
}

/// What comes next, as soon as what is there has been seen.
#[derive(Debug)]
enum Next {
    Words(Vec<Word>),
    Right(Vec<Word>),
    Go,
    Done,
    Note(Note),
    Leave,
}

pub struct Story {
    pub voice: Voice,
    /// What there is to read.
    pub note: Option<Note>,
    /// How to end it.
    pub hint: Option<String>,
    /// What there is to read under what somebody told it to do.
    pub under: Option<&'static str>,
    /// Of whom all this is told.
    pub session: u64,
    /// There is no light, so everything is said in words.
    pub plain: bool,
    /// Who is being recorded.
    talks: Option<u64>,
    now: f64,
    /// Until then, what is there has to be seen.
    until: f64,
    next: VecDeque<Next>,
    /// The words are there, or about to be. If they are long, it is waited whether they are typed
    /// first.
    words: bool,
    waits: bool,
    /// The text is typed. So it goes by itself when all is told.
    typed: bool,
    /// Something that needs its size measured before it can be shown.
    measure: bool,
}

/// What somebody else has to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Cue {
    /// The text leaves for where it was typed.
    Flies,
    /// How wide and high is what there is to read? See [`Story::measured`].
    Measure,
}

impl Story {
    pub fn new(max: f32) -> Self {
        Self {
            voice: Voice::new(max),
            note: None,
            hint: None,
            under: None,
            session: 0,
            plain: false,
            talks: None,
            now: 0.0,
            until: 0.0,
            next: VecDeque::new(),
            words: false,
            waits: false,
            typed: false,
            measure: false,
        }
    }

    fn hue(mode: Mode) -> Hue {
        if matches!(mode, Mode::Command | Mode::Action) {
            Hue::Blue
        } else {
            Hue::White
        }
    }

    /// Something is still being told that nobody should cut short.
    fn telling(&self) -> bool {
        self.typed && self.voice.there() && !self.voice.leaves()
    }

    fn shows(&mut self, secs: f32) {
        self.until = self.now + f64::from(secs);
    }

    fn says(&mut self, note: Note) {
        self.note = Some(note);
        self.hint = None;
        self.measure = true;
    }

    /// Whether somebody still speaks there.
    pub fn talks(&self, session: u64) -> bool {
        self.talks == Some(session)
    }

    /// Something happened.
    pub fn tell(&mut self, s: &Status) {
        let words = s.live.as_ref().is_some_and(|l| !l.is_empty());
        if s.phase == "recording" {
            // What was understood too late begins nothing.
            if words && !self.talks(s.session) {
                return;
            }
            self.talks = Some(s.session);
        } else if self.talks(s.session) && s.phase != "notice" {
            self.talks = None;
        }
        let listens = self.voice.doing == Doing::Listen && self.session == s.session && !self.voice.leaves();
        // Words are shown without the light as well, and stay until nobody speaks any more.
        let says = self.plain && s.session >= self.session && !(s.phase == "recording" && (words || listens));
        if let Some(note) = Note::plain(s).filter(|_| says) {
            let same = self.note.as_ref() == Some(&note) && !self.voice.leaves();
            self.fresh(s.session);
            if s.phase == "done" {
                self.next.push_back(Next::Leave);
                self.shows(TICK_SAYS);
            }
            if same {
                self.note = Some(note);
            } else {
                self.says(note);
            }
            return;
        }
        let hue = Self::hue(s.mode);
        match s.phase {
            "recording" => {
                if !listens || s.live.is_none() || s.hint.is_some() {
                    self.hint = s.hint.clone();
                }
                if listens {
                    // A tap has become a command.
                    return self.voice.colour(hue, false);
                }
                self.fresh(s.session);
                self.voice.begin(hue);
            }
            // Somebody speaks already, or has spoken since.
            _ if s.phase != "notice" && s.phase != "error" && s.session < self.session => {}
            "processing" => match s.step {
                Some("transcribing") => {
                    self.fresh(s.session);
                    self.voice.write(hue);
                    self.shows(GATHERS);
                }
                Some("polishing" | "thinking") => {
                    let told = matches!(self.voice.doing, Doing::Write | Doing::Words) && s.session == self.session;
                    if !told || self.voice.leaves() {
                        // Nobody spoke: something was chosen from the menu.
                        self.fresh(s.session);
                        self.voice.write(hue);
                        self.shows(0.1);
                    }
                    self.voice.colour(hue, false);
                    self.under = task(s).or(self.under);
                    if !s.words.is_empty() && !self.words {
                        self.words = true;
                        self.next.push_back(Next::Words(s.words.clone()));
                    }
                }
                _ => {
                    if !s.words.is_empty() {
                        if !self.words {
                            self.words = true;
                            self.next.push_back(Next::Words(s.words.clone()));
                        }
                        if s.words.iter().any(|w| w.said != w.typed) {
                            self.next.push_back(Next::Right(s.words.clone()));
                        }
                    }
                    if self.waits {
                        self.until = self.now;
                    }
                    self.note = None;
                    self.typed = true;
                    self.next.push_back(Next::Go);
                }
            },
            "done" => {
                self.typed = true;
                self.next.push_back(Note::of(s).map_or(Next::Done, Next::Note));
                self.next.push_back(Next::Leave);
            }
            _ => {
                let Some(note) = Note::of(s) else { return };
                if s.phase == "notice" && self.telling() {
                    self.next.retain(|n| !matches!(n, Next::Leave));
                    self.next.push_back(Next::Note(note));
                    return;
                }
                self.fresh(s.session);
                if s.phase == "cancelled" {
                    // What was said before that may still be on its way.
                    self.session = 0;
                }
                self.says(note);
            }
        }
    }

    fn fresh(&mut self, session: u64) {
        self.session = session.max(self.session);
        (self.note, self.under) = (None, None);
        self.next.clear();
        (self.words, self.waits, self.typed) = (false, false, false);
        self.until = self.now;
    }

    /// It should go. If the text has just been typed, it goes when all is told.
    pub fn hide(&mut self) {
        if self.telling() && !self.next.is_empty() {
            if !matches!(self.next.back(), Some(Next::Leave)) {
                self.next.push_back(Next::Leave);
            }
            return;
        }
        self.away();
    }

    /// It goes, whatever is being told.
    pub fn away(&mut self) {
        self.next.clear();
        self.measure = false;
        self.voice.leave();
    }

    /// How much room there is needed for what there is to read.
    pub fn measured(&mut self, wide: f32, tall: f32) {
        self.measure = false;
        if let Some(n) = &self.note {
            let hue = if matches!(n.mood, Mood::Red | Mood::Fails) { Hue::Red } else { Hue::White };
            self.voice.note(wide, tall, n.mood, hue);
        }
    }

    pub fn step(&mut self, dt: f32, heard: Heard, sheet: &mut dyn Sheet) -> Option<Cue> {
        self.now += f64::from(dt);
        let spelt = matches!(self.voice.doing, Doing::Words | Doing::Right);
        self.voice.under.to = if self.under.is_some() && self.voice.star() && spelt { 1.0 } else { 0.0 };
        self.voice.step(dt, heard);
        if self.measure && self.note.is_some() {
            return Some(Cue::Measure);
        }
        if !self.voice.there() {
            self.note = None;
        }
        if self.now < self.until {
            return None;
        }
        match self.next.pop_front()? {
            Next::Words(all) => {
                let waited = std::mem::take(&mut self.waits);
                if !self.voice.fits(&all, sheet) {
                    if self.typed {
                        // It is read where it was typed. The voice goes there as it is.
                        self.next.retain(|n| !matches!(n, Next::Right(_)));
                        return None;
                    }
                    if !waited {
                        self.waits = true;
                        self.next.push_front(Next::Words(all));
                        self.shows(WAITS);
                        return None;
                    }
                }
                self.voice.words(&all, sheet, self.typed);
                self.shows(if self.typed { READS_QUICK } else { READS });
            }
            Next::Right(all) => {
                self.voice.right(&all, sheet);
                self.shows(TURNS);
            }
            Next::Go => {
                self.voice.go();
                self.shows(LEAVES);
                return Some(Cue::Flies);
            }
            Next::Done => {
                self.voice.done();
                self.shows(TICK);
            }
            Next::Note(note) => {
                self.says(note);
                // If it is the last there is, whoever sent it says when it goes.
                self.typed = !self.next.is_empty();
                self.shows(TICK_SAYS);
                return Some(Cue::Measure);
            }
            Next::Leave => self.voice.leave(),
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{super::voice::Glyphs, *};

    fn status(phase: &'static str, session: u64, more: impl FnOnce(&mut Status)) -> Status {
        let mut s = Status {
            phase,
            mode: Mode::Dictate,
            message: None,
            preview: None,
            session,
            selection_chars: None,
            step: None,
            retryable: false,
            detail: None,
            about: "",
            act: None,
            hint: None,
            words: vec![],
            live: None,
        };
        more(&mut s);
        s
    }
    fn step(name: &'static str, session: u64, words: Vec<Word>) -> Status {
        status("processing", session, |s| (s.step, s.words) = (Some(name), words))
    }
    /// Every letter is as wide.
    struct Even;
    impl Sheet for Even {
        fn wide(&mut self, word: &str, small: bool) -> f32 {
            word.chars().count() as f32 * if small { 7.0 } else { 9.0 }
        }
        fn word(&mut self, word: &str, small: bool) -> Glyphs {
            Glyphs { w: self.wide(word, small), ..Default::default() }
        }
    }
    struct Played {
        story: Story,
        /// What was seen, and for how many seconds.
        seen: Vec<(Doing, f32)>,
        flew: usize,
    }
    impl Played {
        fn new() -> Self {
            Self { story: Story::new(560.0), seen: vec![], flew: 0 }
        }
        fn run(&mut self, secs: f32) -> &mut Self {
            let dt = 1.0 / 120.0;
            for _ in 0..(secs / dt) as usize {
                let heard = Heard { level: 0.7, hiss: 0.0 };
                match self.story.step(dt, heard, &mut Even) {
                    Some(Cue::Measure) => self.story.measured(160.0, 56.0),
                    Some(Cue::Flies) => self.flew += 1,
                    None => {}
                }
                let d = self.story.voice.doing;
                match self.seen.last_mut() {
                    Some((last, secs)) if *last == d => *secs += dt,
                    _ => self.seen.push((d, dt)),
                }
                let mut scene = super::super::voice::Scene::default();
                self.story.voice.scene(&mut scene);
                let whole = |c: &super::super::voice::Column| [c.x, c.along, c.u, c.v, c.gone, c.set, c.level, c.hiss, c.bright, c.y].iter().all(|x| x.is_finite());
                assert!(scene.columns.iter().all(whole), "{d:?}: {:?}", scene.columns.iter().find(|c| !whole(c)));
                assert!(scene.w >= 40.0 && scene.w <= 600.0, "{d:?}: {}", scene.w);
                assert!(scene.h >= 40.0 && scene.h <= 113.0, "{d:?}: {}", scene.h);
            }
            self
        }
        fn order(&self) -> Vec<Doing> {
            self.seen.iter().map(|s| s.0).filter(|d| *d != Doing::Nothing).collect()
        }
        fn secs(&self, d: Doing) -> f32 {
            self.seen.iter().filter(|s| s.0 == d).map(|s| s.1).sum()
        }
    }

    #[test]
    fn nothing_is_skipped_when_the_text_is_quick() {
        let mut p = Played::new();
        p.story.tell(&status("recording", 1, |_| {}));
        p.run(2.0);
        p.story.tell(&step("transcribing", 1, vec![]));
        p.run(0.1);
        p.story.tell(&step("inserting", 1, crate::words::typed("um on friday", "On Friday.")));
        p.story.tell(&status("done", 1, |s| s.message = Some("Inserted".into())));
        p.run(0.05);
        // Whoever is in a hurry to hide it has to wait.
        p.story.hide();
        p.run(4.0);
        assert_eq!(p.order(), [Doing::Listen, Doing::Write, Doing::Words, Doing::Right, Doing::Goes, Doing::Done]);
        assert!(p.secs(Doing::Write) > 0.45 && p.secs(Doing::Words) > 0.35, "{:?}", p.seen);
        assert_eq!(p.flew, 1);
        assert!(!p.story.voice.there());
    }

    fn live(session: u64, words: &str) -> Status {
        status("recording", session, |s| s.live = Some(words.split_whitespace().map(Into::into).collect()))
    }

    #[test]
    fn words_that_come_begin_nothing_anew() {
        let mut p = Played::new();
        p.story.tell(&status("recording", 1, |s| s.hint = Some("Tap".into())));
        p.run(1.0);
        let t = p.story.voice.t;
        p.story.tell(&live(1, ""));
        p.story.tell(&live(1, "see you"));
        assert_eq!((p.story.voice.t, p.story.hint.as_deref()), (t, Some("Tap")));
        p.run(0.5);
        p.story.tell(&step("transcribing", 1, vec![]));
        p.run(0.1);
        // One of them was still on its way.
        p.story.tell(&live(1, "see you on"));
        p.run(0.1);
        assert_eq!(p.order(), [Doing::Listen, Doing::Write]);
        p.story.tell(&status("cancelled", 1, |_| {}));
        p.run(0.5);
        p.story.tell(&live(1, "see you on"));
        assert_eq!(p.story.voice.doing, Doing::Note);
    }

    #[test]
    fn without_the_light_there_are_words_as_well() {
        let mut p = Played::new();
        p.story.plain = true;
        p.story.tell(&status("recording", 1, |_| {}));
        p.run(1.0);
        p.story.tell(&live(1, ""));
        p.run(0.1);
        assert_eq!(p.story.voice.doing, Doing::Note);
        p.story.tell(&live(1, "see"));
        p.run(0.5);
        let t = p.story.voice.t;
        // Not even when the hint is another one.
        p.story.tell(&live(1, "see you"));
        p.story.tell(&status("recording", 1, |_| {}));
        assert_eq!((p.story.voice.doing, p.story.voice.t), (Doing::Listen, t));
        assert!(p.story.note.is_none());
        p.story.tell(&step("transcribing", 1, vec![]));
        p.run(0.2);
        assert_eq!((p.story.voice.doing, p.story.note.as_ref().map(|n| n.title.as_str())), (Doing::Note, Some("Writing it down")));
    }

    #[test]
    fn the_moon_changes_sides_for_what_is_read_from_right_to_left() {
        let mut p = Played::new();
        p.story.tell(&status("recording", 1, |_| {}));
        p.run(1.0);
        assert!(p.story.voice.moon() > 20.0);
        p.story.voice.turn(true);
        p.run(1.0);
        let mut scene = super::super::voice::Scene::default();
        p.story.voice.scene(&mut scene);
        assert!(p.story.voice.moon() < -20.0 && scene.side == -1.0 && scene.columns.iter().all(|c| c.x >= p.story.voice.moon()));
        p.story.tell(&step("inserting", 1, vec![]));
        p.run(0.2);
        assert!(p.story.voice.moon() < 0.0);
        p.story.tell(&status("done", 1, |_| {}));
        p.run(3.0);
        assert!(!p.story.voice.there());
        // It is where it was from the beginning, and goes back for other words.
        p.story.tell(&status("recording", 2, |_| {}));
        p.run(1.0);
        assert!(p.story.voice.moon() < -20.0);
        p.story.tell(&step("polishing", 2, crate::words::said("on friday")));
        p.run(1.5);
        assert!(p.story.voice.moon() > 20.0);
    }

    #[test]
    fn a_slow_model_is_waited_for() {
        let mut p = Played::new();
        p.story.tell(&status("recording", 1, |_| {}));
        p.run(1.0);
        p.story.tell(&step("transcribing", 1, vec![]));
        p.run(3.0);
        p.story.tell(&step("polishing", 1, crate::words::said("um on friday")));
        p.run(2.0);
        p.story.tell(&step("inserting", 1, crate::words::typed("um on friday", "On Friday.")));
        p.run(0.5);
        p.story.tell(&status("done", 1, |s| s.message = Some("Copied to clipboard".into())));
        p.run(1.0);
        assert_eq!(p.order(), [Doing::Listen, Doing::Write, Doing::Words, Doing::Right, Doing::Goes, Doing::Note]);
        assert_eq!(p.story.note.as_ref().map(|n| n.title.as_str()), Some("Copied, ready to paste"));
        p.run(3.0);
        assert!(!p.story.voice.there() && p.story.note.is_none());
    }

    #[test]
    fn words_that_cannot_be_shown_still_go() {
        let mut p = Played::new();
        p.story.tell(&status("recording", 1, |_| {}));
        p.run(1.0);
        p.story.tell(&step("transcribing", 1, vec![]));
        p.story.tell(&step("inserting", 1, vec![]));
        p.story.tell(&status("done", 1, |s| s.message = Some("Inserted".into())));
        p.run(3.0);
        assert_eq!(p.order(), [Doing::Listen, Doing::Write, Doing::Goes, Doing::Done]);
        assert!(!p.story.voice.there());
    }

    #[test]
    fn without_a_light_it_is_said_in_words() {
        let mut p = Played::new();
        p.story.plain = true;
        for (s, says) in [
            (status("recording", 1, |_| {}), "Listening"),
            (step("transcribing", 1, vec![]), "Writing it down"),
            (step("inserting", 1, crate::words::said("one two")), "Writing it down"),
            (status("done", 1, |s| s.message = Some("Inserted".into())), "Inserted"),
        ] {
            p.story.tell(&s);
            p.run(0.4);
            assert_eq!(p.story.note.as_ref().map(|n| n.title.as_str()), Some(says));
        }
        p.run(3.0);
        assert_eq!(p.order(), [Doing::Note]);
        assert!(!p.story.voice.there() && p.story.note.is_none());
    }

    #[test]
    fn whoever_speaks_again_is_heard_at_once() {
        let mut p = Played::new();
        p.story.tell(&status("recording", 1, |_| {}));
        p.run(1.0);
        p.story.tell(&step("transcribing", 1, vec![]));
        p.run(0.2);
        p.story.tell(&status("recording", 2, |s| s.mode = Mode::Command));
        p.run(0.2);
        // The first one is typed meanwhile.
        p.story.tell(&step("inserting", 1, crate::words::said("one two")));
        p.story.tell(&status("done", 1, |_| {}));
        p.run(1.0);
        assert_eq!(p.order(), [Doing::Listen, Doing::Write, Doing::Listen]);
        assert_eq!(p.story.session, 2);
        p.story.tell(&status("cancelled", 2, |s| s.message = Some("Cancelled".into())));
        p.run(0.5);
        assert_eq!(p.story.note.as_ref().map(|n| n.mood), Some(Mood::None));
        p.story.hide();
        p.run(1.0);
        assert!(!p.story.voice.there());
    }

    #[test]
    fn a_notice_waits_until_the_text_is_told() {
        let mut p = Played::new();
        p.story.tell(&status("recording", 1, |_| {}));
        p.run(1.0);
        p.story.tell(&step("transcribing", 1, vec![]));
        p.story.tell(&step("inserting", 1, crate::words::said("one two")));
        p.story.tell(&status("done", 1, |s| s.message = Some("Inserted".into())));
        p.story.tell(&status("notice", 2, |s| {
            (s.message, s.about) = (Some("Typed without cleaning it up".into()), "error");
            s.act = Some(Act::Show("models".into()));
        }));
        p.run(6.0);
        assert_eq!(p.order(), [Doing::Listen, Doing::Write, Doing::Words, Doing::Goes, Doing::Done, Doing::Note]);
        let note = p.story.note.clone().expect("it is still there");
        assert_eq!((note.mood, note.does.map(|d| d.0)), (Mood::Fails, Some("Open")));
        p.story.hide();
        p.run(1.0);
        assert!(!p.story.voice.there());
    }

    #[test]
    fn a_shortcut_with_its_key_does_no_harm() {
        let cancelled = |n| status("cancelled", n, |s| s.message = Some("Cancelled".into()));
        let all = [Doing::Listen, Doing::Write, Doing::Words, Doing::Goes, Doing::Done];
        let mut p = Played::new();
        // Nothing is seen of the strip, so nothing moves in it.
        p.story.tell(&cancelled(1));
        p.story.hide();
        p.story.tell(&status("recording", 2, |_| {}));
        p.run(1.0);
        // It was held for longer: the strip is there, and goes without a word.
        p.story.tell(&cancelled(2));
        p.story.hide();
        p.run(1.0);
        assert!(!p.story.voice.there() && p.story.note.is_none());
        assert_eq!(p.order(), [Doing::Listen]);
        p.seen.clear();
        p.story.tell(&status("recording", 3, |_| {}));
        p.run(1.0);
        p.story.tell(&step("transcribing", 3, vec![]));
        p.story.tell(&step("inserting", 3, crate::words::said("one two")));
        p.story.tell(&status("done", 3, |s| s.message = Some("Inserted".into())));
        p.run(4.0);
        assert_eq!(p.order(), all);
        assert!(!p.story.voice.there());
    }

    #[test]
    fn what_was_said_before_is_not_cancelled() {
        let mut p = Played::new();
        p.story.tell(&status("recording", 1, |_| {}));
        p.run(1.0);
        p.story.tell(&step("transcribing", 1, vec![]));
        p.run(0.2);
        p.story.tell(&status("recording", 2, |_| {}));
        p.run(0.5);
        p.story.tell(&status("cancelled", 2, |s| s.message = Some("Cancelled".into())));
        p.run(0.5);
        p.story.tell(&step("inserting", 1, crate::words::said("one two")));
        assert_eq!(p.story.note, None);
        p.story.tell(&status("done", 1, |s| s.message = Some("Inserted".into())));
        p.run(4.0);
        assert_eq!(p.order(), [Doing::Listen, Doing::Write, Doing::Listen, Doing::Note, Doing::Words, Doing::Goes, Doing::Done]);
        assert_eq!(p.flew, 1);
        assert!(!p.story.voice.there());
    }

    #[test]
    fn a_notice_goes_although_it_had_to_wait() {
        let mut p = Played::new();
        p.story.tell(&step("transcribing", 1, vec![]));
        p.story.tell(&step("inserting", 1, crate::words::said("one two")));
        p.story.tell(&status("done", 1, |s| s.message = Some("Inserted".into())));
        p.run(0.3);
        p.story.tell(&status("notice", 2, |s| s.message = Some("The summary is ready".into())));
        p.run(0.2);
        // Its time is over before it has been seen.
        p.story.hide();
        p.run(6.0);
        assert_eq!(p.order(), [Doing::Write, Doing::Words, Doing::Goes, Doing::Done, Doing::Note]);
        assert!(p.secs(Doing::Note) > 1.8);
        assert!(!p.story.voice.there());
    }

    fn long() -> String {
        "the pro price is what people ask about most and so we should answer that on the page itself ".repeat(4)
    }

    #[test]
    fn a_long_text_is_read_only_while_somebody_waits() {
        let mut p = Played::new();
        p.story.tell(&status("recording", 1, |_| {}));
        p.run(2.0);
        p.story.tell(&step("transcribing", 1, vec![]));
        p.run(1.0);
        // It is typed as soon as it is there.
        p.story.tell(&step("inserting", 1, crate::words::said(&long())));
        p.story.tell(&status("done", 1, |s| s.message = Some("Inserted".into())));
        p.run(3.0);
        assert_eq!(p.order(), [Doing::Listen, Doing::Write, Doing::Goes, Doing::Done]);
        assert_eq!(p.flew, 1);

        // Cleaning it up takes no time worth the name.
        let mut p = Played::new();
        p.story.tell(&status("recording", 1, |_| {}));
        p.run(2.0);
        p.story.tell(&step("transcribing", 1, vec![]));
        p.run(1.0);
        p.story.tell(&step("polishing", 1, crate::words::said(&long())));
        p.run(0.2);
        p.story.tell(&step("inserting", 1, crate::words::typed(&long(), &long().replace("pro", "Pro"))));
        p.story.tell(&status("done", 1, |s| s.message = Some("Inserted".into())));
        p.run(0.05);
        assert_eq!(p.order(), [Doing::Listen, Doing::Write, Doing::Goes]);

        // It takes a while.
        let mut p = Played::new();
        p.story.tell(&status("recording", 1, |_| {}));
        p.run(2.0);
        p.story.tell(&step("transcribing", 1, vec![]));
        p.run(1.0);
        p.story.tell(&step("polishing", 1, crate::words::said(&long())));
        p.run(4.0);
        assert!(p.story.voice.h.x > 100.0, "there are several lines");
        p.story.tell(&step("inserting", 1, crate::words::typed(&long(), &long().replace("pro", "Pro"))));
        p.story.tell(&status("done", 1, |s| s.message = Some("Inserted".into())));
        p.run(3.0);
        assert_eq!(p.order(), [Doing::Listen, Doing::Write, Doing::Words, Doing::Right, Doing::Goes, Doing::Done]);
        assert!(p.secs(Doing::Right) + p.secs(Doing::Goes) < 0.8, "{:?}", p.seen);
        assert!(!p.story.voice.there());
    }

    #[test]
    fn a_command_says_what_it_is_about() {
        let mut p = Played::new();
        let command = |mut s: Status, selected| {
            (s.mode, s.selection_chars) = (Mode::Command, selected);
            s
        };
        // The key is held, so it isn't dictated.
        p.story.tell(&status("recording", 1, |s| s.mode = Mode::Pending));
        p.run(0.3);
        assert!(!p.story.voice.star());
        p.story.tell(&command(status("recording", 1, |_| {}), None));
        p.run(1.5);
        assert!(p.story.voice.star() && p.story.voice.doing == Doing::Listen);
        p.story.tell(&command(step("transcribing", 1, vec![]), None));
        p.run(1.0);
        let words = || crate::words::said("make this shorter");
        // What is selected isn't known yet, and then it is.
        p.story.tell(&command(step("thinking", 1, words()), None));
        p.run(0.3);
        assert_eq!((p.story.voice.doing, p.story.under), (Doing::Words, None));
        p.story.tell(&command(step("thinking", 1, words()), Some(12)));
        p.run(1.5);
        assert_eq!(p.story.under, Some("Changing the selected text"));
        assert!(p.story.voice.under.x > 0.9);
        p.story.tell(&command(step("inserting", 1, words()), None));
        p.story.tell(&command(status("done", 1, |_| {}), None));
        p.run(3.0);
        assert_eq!(p.order(), [Doing::Listen, Doing::Write, Doing::Words, Doing::Goes, Doing::Done]);
        // The next one is dictated again.
        p.story.tell(&status("recording", 2, |_| {}));
        p.run(0.1);
        assert!(!p.story.voice.star() && p.story.under.is_none());
        assert_eq!(task(&command(step("thinking", 1, vec![]), Some(0))), Some("Writing something new"));
    }

    #[test]
    fn an_action_shows_its_name() {
        let mut p = Played::new();
        let blue = |mut s: Status| {
            s.mode = Mode::Action;
            s
        };
        p.story.tell(&blue(step("thinking", 1, crate::words::said("Fix grammar"))));
        p.run(1.5);
        p.story.tell(&blue(step("inserting", 1, crate::words::said("Fix grammar"))));
        p.story.tell(&blue(status("done", 1, |_| {})));
        p.run(3.0);
        assert_eq!(p.order(), [Doing::Write, Doing::Words, Doing::Goes, Doing::Done]);
    }
}
