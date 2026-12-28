//! Whole meetings, with sound from files and stand-ins for the models.

use std::{sync::atomic::AtomicBool, time::Instant};

use serde_json::{json, Value};

use super::*;
use crate::{settings::ModelRef, testing};

/// How the stand-ins behave, and what they were asked.
#[derive(Default)]
struct World {
    /// What becomes of the next requests: 200 is a good answer, 299 one that can't be read, and
    /// 0 none at all.
    speech: Vec<u16>,
    records: Vec<u16>,
    /// Longer clips than this get no answer.
    longest: Option<usize>,
    /// The second person speaks long enough to be told from others (see `VOICE` in transcribe.rs).
    telling: bool,
    clips: usize,
    asked: Vec<String>,
    /// The next translation has a line too few.
    miscounts: bool,
}

struct Stage {
    meetings: Arc<Meetings>,
    settings: Arc<RwLock<Settings>>,
    world: Arc<Mutex<World>>,
    news: Arc<Mutex<Vec<News>>>,
    root: PathBuf,
}

/// Two people take turns; the clip says what was heard in which second.
fn hear(clip: usize, telling: bool) -> Value {
    json!({ "text": "Hi, I'm Ada. Hello Ada.", "language": "en", "segments": [
        { "start": 0.3, "end": 0.9, "text": format!("Hi, I'm Ada, clip {clip}."), "speaker": "a" },
        { "start": 1.0, "end": if telling { 2.8 } else { 2.4 }, "text": "Hello Ada. I'll send the budgit on Friday.", "speaker": "b" },
    ]})
}

fn record() -> Value {
    json!({
        "language": "en",
        "kind": "team",
        "speakers": [{ "label": "Speaker 1", "name": "Ada", "refs": [1] }],
        "topics": [{ "title": "Budget", "points": [{ "text": "Speaker 1 needs the budgit.", "refs": [2] }] }],
        "decisions": [],
        "actions": [{ "task": "Send the budgit", "owner": "Speaker 2", "due": "Friday", "due_date": "2026-01-09", "refs": [2] }],
        "questions": [],
        "overview": "Speaker 2 sends Ada the budgit.",
        "title": "Budgit for Ada",
    })
}

impl Stage {
    async fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("od-meetings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let world: Arc<Mutex<World>> = Arc::default();
        let shared = world.clone();
        let base = testing::serve(move |head, body| {
            let mut w = shared.lock();
            let refuse = |status| match status {
                299 => (200, "application/json", "data: [DONE]".to_string()),
                _ => (status, "application/json", json!({ "error": { "message": "no" } }).to_string()),
            };
            let json = |v: Value| (200, "application/json", v.to_string());
            if head.contains("/audio/transcriptions") {
                let status = if w.speech.is_empty() { 200 } else { w.speech.remove(0) };
                w.clips += 1;
                if w.longest.is_some_and(|n| body.len() > n) {
                    return refuse(0);
                }
                return if status == 200 { json(hear(w.clips, w.telling)) } else { refuse(status) };
            }
            let status = if w.records.is_empty() { 200 } else { w.records.remove(0) };
            w.asked.push(String::from_utf8_lossy(body).into_owned());
            let body = String::from_utf8_lossy(body);
            let answer = if body.contains("You translate the transcript") {
                // As many lines as there are, but the first time one too few.
                let asked: Value = serde_json::from_str(&body).unwrap();
                let lines: Vec<Value> = serde_json::from_str(asked["messages"][1]["content"].as_str().unwrap()).unwrap();
                let short = std::mem::take(&mut w.miscounts) as usize;
                json!({ "lines": lines[short..].iter().map(|l| format!("¡{}!", l["text"].as_str().unwrap())).collect::<Vec<_>>() }).to_string()
            } else if body.contains("You answer questions about the user's meetings") {
                "It is Ada. [M1:2]".to_string()
            } else if body.contains("You answer questions") {
                "It is Ada. [1]".to_string()
            } else {
                record().to_string()
            };
            if status == 200 { json(json!({ "choices": [{ "message": { "content": answer } }] })) } else { refuse(status) }
        })
        .await;
        let mut settings = Settings::default();
        settings.providers.custom.base_url = format!("{base}/v1");
        settings.meetings.stt = ModelRef::new("custom", "ears");
        settings.meetings.llm = ModelRef::new("custom", "pen");
        settings.meetings.my_name = "Grace".into();
        Self::open(root, Arc::new(RwLock::new(settings)), world)
    }

    /// The app starts (again).
    fn open(root: PathBuf, settings: Arc<RwLock<Settings>>, world: Arc<Mutex<World>>) -> Self {
        let http = crate::providers::client();
        let llm = Llm { http: http.clone(), chatgpt: Arc::new(crate::chatgpt::ChatGpt::load(root.join("none.json"), http)) };
        let news: Arc<Mutex<Vec<News>>> = Arc::default();
        let heard = news.clone();
        let meetings = Meetings::new(root.join("meetings"), settings.clone(), llm, move |n| {
            if n != News::Tick {
                heard.lock().push(n);
            }
        });
        Self { meetings, settings, world, news, root }
    }

    async fn until(&self, what: &str, id: &str, done: impl Fn(&View) -> bool) -> View {
        let begun = Instant::now();
        loop {
            let v = self.meetings.view(id).unwrap();
            if done(&v) {
                return v;
            }
            assert!(begun.elapsed() < testing::PATIENCE, "waited for {what} in vain: {:?} {:?}", v.meeting, v.work);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn written(&self, id: &str) -> View {
        self.until("the record", id, |v| v.meeting.state == State::Ready && v.work.is_none()).await
    }

    fn told(&self, n: &News) -> bool {
        self.news.lock().contains(n)
    }

    /// A recording with speech in its first seconds.
    fn import(&self, secs: f32) -> String {
        let pcm: Vec<f32> = (0..samples(secs)).map(|i| if i % 16_000 < 12_000 { (i as f32 * 0.4).sin() * 0.2 } else { 0.0 }).collect();
        self.meetings.take_in(Meeting { started: 1_767_880_800_000, ..Default::default() }, |out| Ok(out(&pcm)?)).unwrap()
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_from_start_to_record() {
    let s = Stage::new("call").await;
    let wav = |name: &str, on: std::ops::Range<f32>, pitch: f32| {
        // It swells and fades, or the one click would pass for the echo of the other.
        let loud = |t: f32| ((t - on.start).min(on.end - t) * 20.0).clamp(0.0, 1.0);
        let pcm: Vec<f32> = (0..samples(20.0)).map(|i| (i as f32 * pitch).sin() * 0.2 * loud(secs(i))).collect();
        let path = s.root.join(name);
        std::fs::create_dir_all(&s.root).unwrap();
        std::fs::write(&path, crate::audio::encode_wav(&pcm, 16_000).unwrap()).unwrap();
        path
    };
    std::env::set_var("OPENDICTATE_TEST_AUDIO", wav("mic.wav", 0.2..0.8, 0.4));
    std::env::set_var("OPENDICTATE_TEST_SYSTEM_AUDIO", wav("system.wav", 1.0..9.0, 0.17));

    s.world.lock().telling = true;
    let m = &s.meetings;
    let id = m.start(Kind::Computer, None).await.unwrap();
    assert!(m.start(Kind::Room, None).await.is_err(), "one at a time");
    // The user may only listen, and still be given something to do.
    let v = m.view(&id).unwrap();
    assert!(v.speakers.is_empty() && v.me.as_deref() == Some("Grace"));
    s.until("some sound", &id, |_| m.now().is_some_and(|n| n.secs > 2.0 && n.system > 0.3)).await;
    m.set_notes(&id, "Ask about the budget".into()).unwrap();
    m.mute(true);
    assert!(m.now().unwrap().muted);
    m.pause(true);
    tokio::time::sleep(Duration::from_millis(400)).await;
    let paused = m.now().unwrap().secs;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(m.now().unwrap().secs, paused);
    m.pause(false);
    s.until("more sound", &id, |_| m.now().is_some_and(|n| n.secs > 5.0)).await;
    // Where that isn't certain, the others have to be heard first, for three seconds.
    assert_eq!(m.now().unwrap().call && m.view(&id).unwrap().meeting.call, calls::CERTAIN);
    assert_eq!(m.stop().await.as_deref(), Some(id.as_str()));
    assert!(m.now().is_none() && m.stop().await.is_none());

    let v = s.written(&id).await;
    assert!(v.meeting.call && v.meeting.secs > 4.9 && v.meeting.secs < 20.0, "{:?}", v.meeting);
    // Both tracks were heard; the microphone is the user.
    assert_eq!(v.lines.iter().filter(|l| l.speaker == Some(ME)).count(), 2, "{:?}", v.lines);
    assert!(v.lines.iter().any(|l| l.speaker != Some(ME)), "{:?}", v.lines);
    assert!(v.speakers.iter().any(|p| p.me && p.label == "Grace"));
    assert_eq!(v.meeting.title, "Budgit for Ada");
    assert!(v.sound && !Track::Mic.path(&m.store.dir(&id)).exists());
    // The list shows who spoke when, and how loud it was.
    let brief = &m.list()[0];
    assert!(brief.voices.len() == 60 && brief.voices.contains('0') && brief.voices.contains('1'), "{}", brief.voices);
    assert!(brief.levels.len() == 60 && brief.levels.bytes().any(|b| b > b'a'), "{}", brief.levels);
    assert!(s.world.lock().asked[0].contains("Ask about the budget"));
    assert_eq!(s.world.lock().asked.len(), 2, "a draft and a check");
    for n in [News::Started(id.clone()), News::Stopped(id.clone(), Why::Asked), News::Written(id.clone())] {
        assert!(s.told(&n), "{n:?}");
    }
    m.delete(&id).await.unwrap();
    assert!(m.view(&id).is_err() && m.list().is_empty());
    // It can be brought back, with everything in it.
    let gone = m.deleted();
    assert!(gone.len() == 1 && gone[0].days == DAYS && gone[0].brief.title == "Budgit for Ada");
    m.restore(&id).unwrap();
    let back = m.view(&id).unwrap();
    assert!(m.deleted().is_empty() && back.sound && back.lines.len() == v.lines.len() && back.meeting.summary.is_some());
    m.delete(&id).await.unwrap();
    m.sweep(now_ms() + (DAYS - 1) * DAY);
    assert_eq!(m.deleted().len(), 1);
    m.sweep(now_ms() + DAYS * DAY + 1000);
    assert!(m.deleted().is_empty() && m.restore(&id).is_err());

    // Started by mistake: nothing said, nothing left.
    std::env::set_var("OPENDICTATE_TEST_AUDIO", wav("silence.wav", 30.0..31.0, 0.4));
    let id = m.start(Kind::Room, None).await.unwrap();
    tokio::time::sleep(Duration::from_millis(900)).await;
    m.stop().await;
    let begun = Instant::now();
    while m.view(&id).is_ok() {
        assert!(begun.elapsed() < testing::PATIENCE);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    std::env::remove_var("OPENDICTATE_TEST_AUDIO");
    std::env::remove_var("OPENDICTATE_TEST_SYSTEM_AUDIO");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_user_works_with_the_record() {
    let s = Stage::new("edit").await;
    let folder = s.root.join("notes");
    s.settings.write().meetings.folder = folder.display().to_string();
    let m = &s.meetings;
    let id = s.import(4.0);
    let v = s.written(&id).await;
    // Whisper servers don't tell voices apart.
    assert!(v.speakers.is_empty());
    // Nobody chose what kind of meeting it is.
    let asked = s.world.lock().asked.last().unwrap().clone();
    assert!(asked.contains("- standup (Stand-up): A stand-up.") && asked.contains("- team (Team meeting): "), "{asked}");
    assert_eq!((v.meeting.template.as_str(), v.meeting.summary.unwrap().template.as_str()), ("", "team"));
    m.reassign(&id, 0..1, None).unwrap();
    m.reassign(&id, 1..2, None).unwrap();
    let labels = |v: &View| v.speakers.iter().map(|p| p.label.clone()).collect::<Vec<_>>();
    assert_eq!(labels(&m.view(&id).unwrap()), ["Speaker 1", "Speaker 2"]);
    // The next record knows them, and finds one of the names.
    m.set_done(&id, 0, true).unwrap();
    m.summarize(&id, Some("standup".into()), Some("Keep it short".into())).unwrap();
    let v = s.written(&id).await;
    assert_eq!(labels(&v), ["Ada", "Speaker 2"]);
    let r = v.meeting.summary.unwrap();
    assert_eq!((r.template.as_str(), r.topics[0].points[0].text.as_str()), ("standup", "Ada needs the budgit."));
    assert!(r.actions[0].done, "what was done stays done");
    let asked = s.world.lock().asked.last().unwrap().clone();
    assert!(asked.contains("Keep it short") && asked.contains("A stand-up.") && !asked.contains("A team meeting."));

    m.name_speaker(&id, 2, " Lin ").unwrap();
    m.replace(&id, "budgit", "budget").unwrap();
    let v = m.view(&id).unwrap();
    let r = v.meeting.summary.as_ref().unwrap();
    assert_eq!((r.actions[0].owner.as_deref(), r.overview.as_str()), (Some("Lin"), "Lin sends Ada the budget."));
    assert!(v.lines[1].text.contains("budget") && v.people_named("Lin"));
    // The file follows.
    let file = v.meeting.file.clone().unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(file.starts_with(&folder) && text.contains("- [x] Send the budget · Lin · Friday") && text.contains("**Ada** 00:00"), "{text}");
    // A name that is taken: the same person.
    m.name_speaker(&id, 2, "ada").unwrap();
    let v = m.view(&id).unwrap();
    assert_eq!(labels(&v), ["Ada"]);
    assert_eq!(v.meeting.summary.unwrap().actions[0].owner.as_deref(), Some("Ada"));
    m.this_is_me(&id, 1).unwrap();
    assert_eq!(labels(&m.view(&id).unwrap()), ["Grace"]);

    assert_eq!(m.ask(&id, "Who is it?").await.unwrap(), "It is Ada. [1]");
    let v = m.view(&id).unwrap();
    assert_eq!(v.meeting.asked, [Asked { question: "Who is it?".into(), answer: "It is Ada. [1]".into() }]);
    // All meetings at once: the answer leads into this one.
    let a = m.ask_across("Who needs the budget?", &[("Is there one?".into(), "Yes.".into())]).await.unwrap();
    assert_eq!((a.text.as_str(), a.sources.len(), a.sources[0].id.as_str(), a.sources[0].line), ("It is Ada. [1]", 1, id.as_str(), Some(1)));
    let asked = s.world.lock().asked.last().unwrap().clone();
    assert!(asked.contains("The user is called Grace") && asked.contains("[M1:2] ") && asked.contains("Is there one?") && !m.answering());
    // That was too much to read. With less it works, and if it doesn't, that is said.
    for (refusals, asked, answered) in [(vec![413], 2, true), (vec![413, 413], 2, false), (vec![401], 1, false)] {
        let before = s.world.lock().asked.len();
        s.world.lock().records = refusals;
        assert_eq!(m.ask_across("Who needs the budget?", &[]).await.is_ok(), answered);
        assert_eq!(s.world.lock().asked.len() - before, asked);
    }
    m.rename(&id, "Money").unwrap();
    m.summarize(&id, None, None).unwrap();
    assert_eq!(s.written(&id).await.meeting.title, "Money");
    let (markdown, html) = m.documents(&id, false).unwrap();
    assert!(markdown.starts_with("# Money") && html.contains("<h2>Money</h2>"));
    assert_eq!(m.list()[0].open, 0);
    m.delete_sound(&id).unwrap();
    assert!(!m.view(&id).unwrap().sound);
}

impl View {
    fn people_named(&self, name: &str) -> bool {
        self.meeting.people.iter().any(|p| p == name)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_lost_when_things_go_wrong() {
    let s = Stage::new("trouble").await;
    // The key doesn't work: no use trying again on our own.
    s.world.lock().speech = vec![401];
    let id = s.import(3.0);
    let v = s.until("a failure", &id, |v| v.meeting.state == State::Failed && v.work.is_none()).await;
    assert_eq!(v.meeting.trouble.unwrap().fix.as_deref(), Some("models"));
    assert!(s.told(&News::Stuck(id.clone())));
    // The record fails, the transcript is there.
    s.world.lock().records = vec![402];
    s.meetings.retry(&id).unwrap();
    let v = s.written(&id).await;
    assert!(v.lines.len() == 2 && v.meeting.summary.is_none());
    assert_eq!(v.meeting.trouble.unwrap().fix.as_deref(), Some("models"));
    s.meetings.summarize(&id, None, None).unwrap();
    let v = s.written(&id).await;
    assert!(v.meeting.summary.is_some() && v.meeting.trouble.is_none());

    // No connection: wait for it.
    let right = s.settings.read().providers.custom.base_url.clone();
    s.settings.write().providers.custom.base_url = "http://127.0.0.1:9/v1".into();
    let id = s.import(3.0);
    let v = s.until("a hitch", &id, |v| v.work.as_ref().is_some_and(|w| w.hitch.is_some())).await;
    assert!(v.meeting.state == State::Transcribing && v.work.unwrap().hitch.unwrap().text.contains("Is the server running?"));
    s.settings.write().providers.custom.base_url = right;
    assert_eq!(s.written(&id).await.lines.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn goes_on_after_a_crash() {
    let s = Stage::new("crash").await;
    s.settings.write().providers.custom.base_url = "http://127.0.0.1:9/v1".into();
    let id = s.import(3.0);
    // As if the app had ended while recording.
    s.until("work", &id, |v| v.work.is_some()).await;
    s.meetings.store.change(&id, |m| (m.state, m.secs) = (State::Recording, 0.0)).unwrap();
    let empty = s.meetings.store.add(Meeting { state: State::Recording, ..Default::default() }).unwrap().id;
    let again = Stage::new("crash-again").await;
    let mut good = again.settings.read().clone();
    good.meetings.keep_audio_days = Some(30);
    let (root, world) = (again.root.join("moved"), again.world.clone());
    std::fs::create_dir_all(&root).unwrap();
    std::fs::rename(s.root.join("meetings"), root.join("meetings")).unwrap();
    let next = Stage::open(root, Arc::new(RwLock::new(good)), world);
    next.meetings.recover();
    let v = next.written(&id).await;
    assert!(v.meeting.secs > 2.9 && v.meeting.summary.is_some());
    assert!(next.meetings.view(&empty).is_err(), "nothing was recorded, nothing to keep");
    // The recording is from January 2026, but its sound is kept from when it was added.
    let added = v.meeting.added;
    assert!(added > v.meeting.started);
    next.meetings.sweep(added + 29 * 24 * 3600 * 1000);
    assert!(next.meetings.view(&id).unwrap().sound);
    next.meetings.sweep(added + 31 * 24 * 3600 * 1000);
    assert!(!next.meetings.view(&id).unwrap().sound);
}

/// A meeting that is written down: line `i` was said by speaker `i + 1`.
fn finished(m: &Meetings, lines: &[&str], summary: Summary) -> String {
    let id = m.store.add(Meeting { started: now_ms(), kind: Kind::Room, secs: 600.0, ..Default::default() }).unwrap().id;
    let line = |(i, text): (usize, &&str)| Line { start: i as f32 * 5.0, end: i as f32 * 5.0 + 4.0, speaker: Some(i as u32 + 1), text: text.to_string(), ..Default::default() };
    m.store
        .revise(&id, |t, m| {
            t.lines = lines.iter().enumerate().map(line).collect();
            t.speakers = t.lines.iter().map(|l| Speaker { id: l.speaker.unwrap(), ..Default::default() }).collect();
            m.summary = Some(summary);
        })
        .unwrap();
    id
}

fn task(task: &str, owner: &str, line: u32) -> summary::Action {
    summary::Action { task: task.into(), owner: Some(owner.into()), refs: vec![line], ..Default::default() }
}

fn two_tasks(one: &str, two: &str) -> Summary {
    Summary { overview: format!("{one} books the room, {two} pays."), actions: vec![task("Book the room", one, 0), task("Pay the invoice", two, 1)], ..Default::default() }
}

/// Who has to do what, and how it is told.
fn owners(m: &Meetings, id: &str) -> (Vec<String>, String) {
    let s = m.view(id).unwrap().meeting.summary.unwrap();
    (s.actions.into_iter().map(|a| a.owner.unwrap()).collect(), s.overview)
}

#[tokio::test(flavor = "multi_thread")]
async fn people_keep_their_tasks_when_names_change() {
    let s = Stage::new("names").await;
    let m = &s.meetings;
    let said = ["I'll book the room.", "I'll pay the invoice."];
    let is = |id: &str, one: &str, two: &str| assert_eq!(owners(m, id), (vec![one.to_string(), two.into()], format!("{one} books the room, {two} pays.")));

    // The wrong voice first: the name moves on to the right one.
    let id = finished(m, &said, two_tasks("Speaker 1", "Speaker 2"));
    m.this_is_me(&id, 1).unwrap();
    is(&id, "Grace", "Speaker 2");
    m.this_is_me(&id, 2).unwrap();
    is(&id, "Speaker 1", "Grace");
    m.name_speaker(&id, 1, "Ada").unwrap();
    is(&id, "Ada", "Grace");
    // Nobody is there twice.
    m.name_speaker(&id, 2, "Lin").unwrap();
    m.name_speaker(&id, 1, "Grace").unwrap();
    m.this_is_me(&id, 2).unwrap();
    assert_eq!(m.view(&id).unwrap().speakers.len(), 1);

    // Without a name in the settings.
    s.settings.write().meetings.my_name = String::new();
    for _ in 0..20 {
        let id = finished(m, &said, two_tasks("Speaker 1", "Speaker 2"));
        m.this_is_me(&id, 1).unwrap();
        is(&id, "Me", "Speaker 2");
        m.this_is_me(&id, 2).unwrap();
        is(&id, "Speaker 1", "Me");
        // Both at once, in whatever order they come.
        m.identify(&id, |t| {
            t.speakers.iter_mut().for_each(|s| s.me = false);
            (t.speakers[0].name, t.speakers[1].name) = ("Speaker 2".into(), "Speaker 1".into());
        })
        .unwrap();
        is(&id, "Speaker 2", "Speaker 1");
    }

    // The user knows better than the model, which was still writing.
    let id = finished(m, &said, Summary::default());
    let basis = m.store.transcript(&id);
    m.name_speaker(&id, 2, "Ada").unwrap();
    let written = |names| Written { title: "Ada books".into(), names, summary: two_tasks("Ada", "Speaker 2"), ..Default::default() };
    m.accept(&id, written(vec![(1, "Ada".into())]), &basis, &Mutex::default(), false).unwrap();
    is(&id, "Speaker 1", "Ada");
    assert_eq!(m.view(&id).unwrap().meeting.title, "Speaker 1 books");
    m.name_speaker(&id, 1, "Bob").unwrap();
    m.accept(&id, written(vec![(1, "Ada".into())]), &basis, &Mutex::default(), false).unwrap();
    is(&id, "Bob", "Ada");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_user_goes_on_working_while_a_record_is_written() {
    let s = Stage::new("meanwhile").await;
    let m = &s.meetings;
    let written = |tasks: &[&str]| Written {
        title: "Budgit".into(),
        summary: Summary { overview: "The budgit.".into(), actions: tasks.iter().zip(0..).map(|(t, i)| task(t, "Ada", i)).collect(), ..Default::default() },
        ..Default::default()
    };
    let done = |id: &str| m.view(id).unwrap().meeting.summary.unwrap().actions.iter().map(|a| a.done).collect::<Vec<_>>();
    let id = finished(m, &["The budgit.", "Yes.", "And the budgit again."], written(&["Send it", "Book it", "Print it"]).summary);
    m.set_done(&id, 0, true).unwrap();
    m.set_done(&id, 1, true).unwrap();
    let (basis, earlier) = (m.store.transcript(&id), Mutex::default());
    // In the draft, the first is called something else, and the user takes one tick away and sets another.
    m.accept(&id, written(&["Mail it", "Book it", "Print it"]), &basis, &earlier, true).unwrap();
    assert_eq!(done(&id), [true, true, false]);
    m.set_done(&id, 1, false).unwrap();
    m.set_done(&id, 2, true).unwrap();
    assert_eq!(m.places(&id, "budgit").unwrap(), 3);
    assert_eq!(m.replace(&id, " budgit", "budget ").unwrap(), 3);
    m.accept(&id, written(&["Send it", "Book it", "Print it"]), &basis, &earlier, false).unwrap();
    assert_eq!(done(&id), [true, false, true]);
    let v = m.view(&id).unwrap();
    assert_eq!((v.meeting.summary.unwrap().overview.as_str(), v.lines[2].text.as_str()), ("The budget.", "And the budget again."));
    // What comes later is corrected, too.
    let mut text = "One more budgit".to_string();
    m.store.transcript(&id).correct(&mut text);
    assert_eq!(text, "One more budget");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_that_hears_nothing_loses_nothing() {
    let s = Stage::new("deaf").await;
    let right = s.settings.read().providers.custom.base_url.clone();
    let answer = |v: Value| async move { format!("{}/v1", testing::serve(move |_, _| (200, "application/json", v.to_string())).await) };
    s.settings.write().providers.custom.base_url = answer(json!({ "text": "" })).await;
    // Even a short one is kept: somebody spoke.
    let id = s.import(4.0);
    let v = s.until("a failure", &id, |v| v.meeting.state == State::Failed && v.work.is_none()).await;
    let t = v.meeting.trouble.unwrap();
    assert!(t.is_about("models") && t.text.contains("made out no words"), "{}", t.text);
    s.settings.write().providers.custom.base_url = right;
    s.meetings.retry(&id).unwrap();
    assert_eq!(s.written(&id).await.lines.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_meeting_that_nobody_sums_up() {
    let s = Stage::new("nobody").await;
    {
        let mut settings = s.settings.write();
        settings.meetings.llm = ModelRef::new("", "");
        settings.meetings.keep_audio_days = Some(0);
        settings.meetings.folder = s.root.join("notes").to_string_lossy().into_owned();
    }
    let m = &s.meetings;
    let id = s.import(4.0);
    let v = s.written(&id).await;
    assert!(v.lines.len() == 2 && v.meeting.summary.is_none() && v.meeting.trouble.is_none(), "{:?}", v.meeting);
    assert!(s.told(&News::Heard(id.clone())) && !s.told(&News::Written(id.clone())) && !s.told(&News::Stuck(id.clone())));
    assert!(s.world.lock().asked.is_empty());
    // The sound goes once it is written down, and what was said is in the folder.
    assert!(!v.sound && ![Track::Mic, Track::System].iter().any(|t| t.path(&m.store.dir(&id)).exists()));
    let file = std::fs::read_dir(s.root.join("notes")).unwrap().next().unwrap().unwrap().path();
    assert!(std::fs::read_to_string(file).unwrap().contains("I'll send the budgit"));
    // Somebody does it later on.
    s.settings.write().meetings.llm = ModelRef::new("custom", "pen");
    m.summarize(&id, None, None).unwrap();
    assert_eq!(s.until("the record", &id, |v| v.meeting.summary.is_some() && v.work.is_none()).await.meeting.title, "Budgit for Ada");
}

/// What was missing for a summary, or in its way, doesn't matter any more once nobody is to write
/// one.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_after_all() {
    let s = Stage::new("nobody-after-all").await;
    let m = &s.meetings;
    let (nobody, pen) = (ModelRef::new("", ""), ModelRef::new("custom", "pen"));
    let choose = |llm: &ModelRef| s.settings.write().meetings.llm = llm.clone();
    let fine = |v: &View| v.meeting.state == State::Ready && v.meeting.trouble.is_none() && v.meeting.summary.is_none();

    choose(&ModelRef::new("openrouter", "anthropic/claude-sonnet-5.6"));
    let id = s.import(4.0);
    assert!(s.written(&id).await.meeting.trouble.is_some(), "there is no key");
    choose(&nobody);
    m.nobody_writes();
    assert!(fine(&m.view(&id).unwrap()));
    // It isn't asked for in the window then, but it wouldn't do any harm.
    let stuck = || s.news.lock().iter().filter(|n| **n == News::Stuck(id.clone())).count();
    let before = stuck();
    m.summarize(&id, None, None).unwrap();
    assert!(fine(&s.written(&id).await));

    // It waits for a connection.
    s.settings.write().providers.custom.base_url = "http://127.0.0.1:9/v1".into();
    choose(&pen);
    m.summarize(&id, None, None).unwrap();
    s.until("a hitch", &id, |v| v.work.as_ref().is_some_and(|w| w.hitch.is_some())).await;
    choose(&nobody);
    assert!(fine(&s.written(&id).await));

    // OpenDictate ended while the summary was being written.
    m.store.change(&id, |m| m.state = State::Summarizing).unwrap();
    m.recover();
    assert!(fine(&s.written(&id).await) && stuck() == before);

    // A folder that can't be written to has nothing to do with it.
    m.store.change(&id, |m| m.trouble = Some(Trouble { text: "Full".into(), fix: Some(FOLDER.into()), ..Default::default() })).unwrap();
    m.nobody_writes();
    assert!(m.view(&id).unwrap().meeting.trouble.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_disk_is_waited_for() {
    let s = Stage::new("disk").await;
    let m = &s.meetings;
    let right = s.settings.read().providers.custom.base_url.clone();
    s.settings.write().providers.custom.base_url = "http://127.0.0.1:9/v1".into();
    let id = s.import(4.0);
    s.until("a hitch", &id, |v| v.work.as_ref().is_some_and(|w| w.hitch.is_some())).await;
    // A folder where the transcript should be can't be replaced.
    let blocked = m.store.dir(&id).join("transcript.json");
    std::fs::create_dir(&blocked).unwrap();
    s.settings.write().providers.custom.base_url = right;
    s.until("another hitch", &id, |v| v.work.as_ref().is_some_and(|w| w.hitch.as_ref().is_some_and(|h| !h.text.contains("reach")))).await;
    std::fs::remove_dir(&blocked).unwrap();
    let v = s.written(&id).await;
    assert!(v.lines.len() == 2 && v.meeting.summary.is_some());
    assert_eq!(s.world.lock().clips, 1, "written down, and paid for, once");

    // The same with the record. It names a speaker, which belongs in the transcript.
    let id = finished(m, &["Hi, I'm Ada.", "Hello."], Summary::default());
    let (transcript, details) = (m.store.dir(&id).join("transcript.json"), m.store.dir(&id).join("meeting.json"));
    for file in [&transcript, &details] {
        std::fs::remove_file(file).unwrap();
        std::fs::create_dir(file).unwrap();
    }
    let before = s.world.lock().asked.len();
    m.summarize(&id, None, None).unwrap_err();
    std::fs::remove_dir(&details).unwrap();
    m.summarize(&id, None, None).unwrap();
    let v = s.until("a hitch", &id, |v| v.work.as_ref().is_some_and(|w| w.hitch.is_some())).await;
    let hitch = v.work.unwrap().hitch.unwrap().text;
    assert!(hitch.starts_with("This could not be saved: ") && hitch.ends_with('.') && v.meeting.trouble.is_none(), "{hitch}");
    std::fs::remove_dir(&transcript).unwrap();
    let v = s.written(&id).await;
    assert!(v.meeting.summary.is_some_and(|s| s.overview == "Speaker 2 sends Ada the budgit.") && v.speakers[0].label == "Ada");
    assert_eq!(s.world.lock().asked.len(), before + 2, "a draft and a check, once");

    // Without room for the details, it is done all the same, and saved later.
    s.world.lock().records = vec![299];
    std::fs::remove_file(&details).unwrap();
    std::fs::create_dir(&details).unwrap();
    m.sum_up(&id).await.unwrap();
    assert!(!m.store.is_saved(&id) && s.told(&News::Stuck(id.clone())));
    assert!(m.rename(&id, "Weekly").unwrap_err().to_string().ends_with(". OpenDictate keeps trying."));
    std::fs::remove_dir(&details).unwrap();
    m.store.settle();
    let next = Stage::open(s.root.clone(), s.settings.clone(), s.world.clone());
    let meeting = next.meetings.view(&id).unwrap().meeting;
    assert!(meeting.title == "Weekly" && meeting.state == State::Ready && meeting.trouble.is_some_and(|t| t.text.contains("could not be read")));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_record_waits_for_a_connection() {
    let s = Stage::new("offline").await;
    let m = &s.meetings;
    let right = s.settings.read().providers.custom.base_url.clone();
    // The model that writes is somewhere else, and not there.
    {
        let mut set = s.settings.write();
        set.providers.groq.base_url = "http://127.0.0.1:9/v1".into();
        set.providers.groq.api_key = "k".into();
        set.meetings.llm = ModelRef::new("groq", "pen");
    }
    let id = s.import(4.0);
    let v = s.until("a hitch", &id, |v| v.work.as_ref().is_some_and(|w| w.doing == Doing::Writing && w.hitch.is_some())).await;
    assert!(v.meeting.state == State::Summarizing && v.meeting.trouble.is_none() && !s.told(&News::Stuck(id.clone())));
    s.settings.write().providers.groq.base_url = right;
    assert!(s.written(&id).await.meeting.summary.is_some());
    m.delete(&id).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn answers_that_get_lost_are_not_asked_for_without_end() {
    let s = Stage::new("lost").await;
    let m = &s.meetings;
    // The model that writes hangs up each time: it gets four chances.
    s.world.lock().records = vec![0; 40];
    let id = s.import(4.0);
    let v = s.written(&id).await;
    assert!(v.meeting.summary.is_none() && v.meeting.trouble.unwrap().text.contains("broke off"));
    assert_eq!(s.world.lock().asked.len(), 4);
    // What can't be read won't be any better the next time.
    s.world.lock().records = vec![299; 40];
    m.summarize(&id, None, None).unwrap();
    let v = s.written(&id).await;
    assert!(v.meeting.trouble.unwrap().text.contains("could not be read"));
    assert_eq!(s.world.lock().asked.len(), 5);
    // The same with speech, where it is worth a little more patience.
    let clips = s.world.lock().clips;
    s.world.lock().speech = vec![0; 40];
    let id = s.import(4.0);
    let v = s.until("the end of patience", &id, |v| v.meeting.state == State::Failed && v.work.is_none()).await;
    assert!(v.meeting.trouble.unwrap().text.contains("broke off") && s.told(&News::Stuck(id)));
    assert_eq!(s.world.lock().clips - clips, 12);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_side_of_a_call_is_heard_once() {
    let s = Stage::new("half").await;
    let m = &s.meetings;
    // The clip of the others is too long for the model today.
    s.world.lock().longest = Some(300_000);
    let id = m.store.add(Meeting { started: now_ms(), kind: Kind::Computer, state: State::Transcribing, ..Default::default() }).unwrap().id;
    m.store.rewrite(&id, |t| t.speakers.push(Speaker { id: ME, me: true, ..Default::default() })).unwrap();
    let pcm = |on: std::ops::Range<f32>, pitch: f32| -> Vec<u8> {
        (0..samples(20.0)).flat_map(|i| (if on.contains(&secs(i)) { (i as f32 * pitch).sin() * 6000.0 } else { 0.0 } as i16).to_le_bytes()).collect()
    };
    std::fs::write(Track::Mic.path(&m.store.dir(&id)), pcm(1.0..4.0, 0.4)).unwrap();
    std::fs::write(Track::System.path(&m.store.dir(&id)), pcm(5.0..18.0, 0.17)).unwrap();
    m.resume(&id, samples(20.0) as u64);
    s.until("a few attempts", &id, |_| s.world.lock().clips > 4).await;
    let before = s.world.lock().clips;
    s.world.lock().longest = None;
    let v = s.written(&id).await;
    assert!(v.lines.iter().any(|l| l.speaker == Some(ME)) && v.lines.iter().any(|l| l.speaker != Some(ME)));
    // The user's side was heard the first time, and paid for once.
    assert_eq!(s.world.lock().clips, before + 1);
}

/// Nobody says beforehand whether it is a call or a meeting around a table.
#[tokio::test(flavor = "multi_thread")]
async fn it_shows_by_itself_who_is_there() {
    let s = Stage::new("where").await;
    let m = &s.meetings;
    let record = |near: std::ops::Range<f32>, far: std::ops::Range<f32>| {
        let id = m.store.add(Meeting { started: now_ms(), kind: Kind::Computer, state: State::Transcribing, ..Default::default() }).unwrap().id;
        m.store.rewrite(&id, |t| *t = blank(Kind::Computer, &s.settings.read())).unwrap();
        for (track, on, pitch) in [(Track::Mic, near, 0.4), (Track::System, far, 0.17)] {
            let pcm = (0..samples(20.0)).flat_map(|i| (if on.contains(&secs(i)) { (i as f32 * pitch).sin() * 6000.0 } else { 0.0 } as i16).to_le_bytes());
            std::fs::write(track.path(&m.store.dir(&id)), pcm.collect::<Vec<u8>>()).unwrap();
        }
        m.resume(&id, samples(20.0) as u64);
        id
    };
    // Nothing comes from the computer, or only a short sound: anybody may have spoken.
    for far in [0.0..0.0, 17.0..18.5] {
        let v = s.written(&record(1.0..16.0, far)).await;
        assert!(!v.meeting.call && !v.lines.is_empty() && v.lines.iter().all(|l| l.speaker.is_none()), "{:?}", v.lines);
        assert!(v.lines[0].near);
    }
    // Somebody is in the computer: at the microphone is the user.
    let v = s.written(&record(1.0..6.0, 7.0..18.0)).await;
    assert!(v.meeting.call && v.lines[0].speaker == Some(ME) && v.lines.iter().any(|l| l.speaker.is_none() && !l.near), "{:?}", v.lines);

    // Others sat there as well: from the sound that was kept, everything is written down again.
    let (id, clips) = (v.meeting.id, s.world.lock().clips);
    m.replace(&id, "budgit", "budget").unwrap();
    m.tell_apart(&id).unwrap();
    assert!(m.view(&id).unwrap().meeting.summary.is_none() && m.listen_again(&id).is_err());
    let v = s.written(&id).await;
    assert!(!v.meeting.call && v.sound && v.meeting.secs == 20.0 && s.world.lock().clips > clips, "{:?}", v.meeting);
    assert!(v.meeting.summary.is_some() && v.lines.iter().all(|l| l.speaker != Some(ME) && !l.text.contains("budgit")), "{:?}", v.lines);
    m.delete_sound(&id).unwrap();
    assert!(m.listen_again(&id).is_err() && !m.view(&id).unwrap().lines.is_empty());
}

/// Writing it down again can fail like the first time. What is there is only given up for something better.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_try_costs_nothing() {
    let s = Stage::new("second").await;
    let m = &s.meetings;
    let id = s.import(9.0);
    let first = s.written(&id).await;
    let same = |v: &View| {
        let (now, then) = (&v.meeting, &first.meeting);
        v.lines == first.lines && v.sound && (now.summary == then.summary, &now.people, now.secs, now.kind, &now.voices) == (true, &then.people, then.secs, then.kind, &then.voices)
    };
    let failed = |v: &View| v.work.is_none() && v.meeting.trouble.is_some();

    // The key doesn't work any more.
    s.world.lock().speech = vec![401];
    m.listen_again(&id).unwrap();
    let v = s.until("the way back", &id, failed).await;
    let t = v.meeting.trouble.clone().unwrap();
    assert!(same(&v) && v.meeting.state == State::Ready && t.is_about("models") && t.text.starts_with("It couldn’t be transcribed again"), "{v:?}");
    assert!(s.told(&News::Stuck(id.clone())) && Track::Mic.len(&m.store.dir(&id)) == 0);
    // Trying again means that, and not the summary. This time nobody is made out.
    let right = s.settings.read().providers.custom.base_url.clone();
    let deaf = testing::serve(|_, _| (200, "application/json", json!({ "text": "" }).to_string())).await;
    s.settings.write().providers.custom.base_url = format!("{deaf}/v1");
    m.retry(&id).unwrap();
    s.until("the second try", &id, |v| v.meeting.state == State::Transcribing).await;
    let v = s.until("the way back", &id, failed).await;
    assert!(same(&v) && v.meeting.trouble.as_ref().unwrap().text.contains("made out no words"), "{v:?}");

    // OpenDictate is closed in the middle of it, and nothing of the attempt is left.
    m.store.put_aside(&id).unwrap();
    m.store.rewrite(&id, |t| t.lines.truncate(1)).unwrap();
    m.store.change(&id, |m| (m.state, m.trouble, m.summary) = (State::Transcribing, None, None)).unwrap();
    let next = Stage::open(s.root.clone(), s.settings.clone(), s.world.clone());
    next.meetings.recover();
    let v = next.until("the way back", &id, failed).await;
    assert!(same(&v) && v.meeting.trouble.as_ref().unwrap().text.contains("closed in the middle"), "{v:?}");

    // And now it works.
    s.settings.write().providers.custom.base_url = right;
    let clips = s.world.lock().clips;
    next.meetings.retry(&id).unwrap();
    next.until("the last try", &id, |v| v.meeting.state == State::Transcribing).await;
    let v = next.written(&id).await;
    assert!(v.meeting.trouble.is_none() && v.meeting.summary.is_some() && !v.lines.is_empty() && s.world.lock().clips > clips, "{v:?}");
    assert!(!next.meetings.store.is_aside(&id));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_was_half_read_is_read_again() {
    let s = Stage::new("half-read").await;
    std::fs::create_dir_all(&s.root).unwrap();
    let file = s.root.join("Weekly.wav");
    let pcm: Vec<f32> = (0..samples(9.0)).map(|i| if i % 16_000 < 12_000 { (i as f32 * 0.4).sin() * 0.2 } else { 0.0 }).collect();
    let recording = crate::audio::encode_wav(&pcm, 16_000).unwrap();
    std::fs::write(&file, &recording).unwrap();
    // The app ended when a third of it was there, or nothing at all.
    let interrupted = |started: u64, there: f32| {
        let id = s.meetings.store.add(Meeting { started, kind: Kind::File, state: State::Transcribing, source: Some(file.clone()), ..Default::default() }).unwrap().id;
        std::fs::write(Track::Mic.path(&s.meetings.store.dir(&id)), vec![1u8; samples(there) * 2]).unwrap();
        id
    };
    let ids = [interrupted(1_000_000, 3.0), interrupted(2_000_000, 0.0)];
    let again = Stage::open(s.root.clone(), s.settings.clone(), s.world.clone());
    again.meetings.recover();
    for id in &ids {
        let v = again.written(id).await;
        assert!((v.meeting.secs - 9.0).abs() < 0.1 && v.meeting.source.is_none(), "{:?}", v.meeting);
        assert!(!v.lines.is_empty() && v.sound);
    }
    // Now the file is gone. Nothing disappears without a word, and it can be put back.
    let id = interrupted(3_000_000, 3.0);
    std::fs::remove_file(&file).unwrap();
    let third = Stage::open(s.root.clone(), s.settings.clone(), s.world.clone());
    third.meetings.recover();
    let stuck = |v: &View| v.meeting.state == State::Failed && v.work.is_none();
    let v = third.until("the end of it", &id, stuck).await;
    assert!(v.meeting.trouble.unwrap().text.contains("Open it again") && third.told(&News::Stuck(id.clone())));
    third.meetings.retry(&id).unwrap();
    third.until("the same again", &id, stuck).await;
    std::fs::write(&file, &recording).unwrap();
    // Two clicks are one.
    third.meetings.retry(&id).unwrap();
    third.meetings.retry(&id).unwrap();
    assert!((third.written(&id).await.meeting.secs - 9.0).abs() < 0.1);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_deleted_in_the_middle_goes_on_when_it_is_back() {
    let s = Stage::new("middle").await;
    // Nobody answers, so that it is still being written down.
    s.settings.write().providers.custom.base_url = "http://127.0.0.1:9/v1".into();
    let id = s.import(4.0);
    s.meetings.delete(&id).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(s.meetings.view(&id).is_err() && !s.meetings.store.dir(&id).exists() && s.meetings.deleted().len() == 1);
    let other = Stage::new("middle-ears").await;
    s.settings.write().providers.custom.base_url = other.settings.read().providers.custom.base_url.clone();
    s.meetings.restore(&id).unwrap();
    assert!(!s.written(&id).await.lines.is_empty());
    // For good.
    s.meetings.delete(&id).await.unwrap();
    s.meetings.forget(Some(&id)).unwrap();
    assert!(s.meetings.deleted().is_empty() && s.meetings.restore(&id).is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn several_files_one_after_the_other() {
    let s = Stage::new("queue").await;
    std::fs::create_dir_all(&s.root).unwrap();
    let file = |name: &str, bytes: &[u8]| {
        let path = s.root.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    let pcm: Vec<f32> = (0..samples(4.0)).map(|i| (i as f32 * 0.4).sin() * 0.2).collect();
    let sound = crate::audio::encode_wav(&pcm, 16_000).unwrap();
    let ids = s.meetings.take(vec![file("First.wav", &sound), file("Broken.mp3", b"no sound"), file("Last.wav", &sound)]).unwrap();
    // All of them are there at once, and those that wait say so.
    assert!(ids.len() == 3 && s.meetings.list().len() == 3 && s.meetings.list().iter().all(|b| b.state != State::Ready));
    s.until("the broken one", &ids[1], |v| v.meeting.state == State::Failed && v.work.is_none()).await;
    for id in [&ids[0], &ids[2]] {
        let v = s.written(id).await;
        assert!((v.meeting.secs - 4.0).abs() < 0.1 && v.meeting.kind == Kind::File && !v.lines.is_empty());
    }
    // As files again, next to each other.
    let out = s.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let parts = export::Parts { summary: true, transcript: true, notes: true, names: true, times: true };
    let both = [ids[0].clone(), ids[2].clone()];
    for end in [export::End::Pdf, export::End::Docx, export::End::Txt, export::End::Srt, export::End::Wav] {
        let paths = s.meetings.save_all(&both, &How { end, parts, language: None }, &out).unwrap();
        assert!(paths.len() == 2 && paths[0] != paths[1] && paths.iter().all(|p| std::fs::metadata(p).unwrap().len() > 60), "{paths:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_transcript_is_corrected_and_translated() {
    let s = Stage::new("translated").await;
    let m = &s.meetings;
    let id = s.import(4.0);
    let lines = s.written(&id).await.lines;
    assert!(lines.len() > 1);
    m.set_line(&id, 0, "  Hi,\nI'm Ada. ").unwrap();
    m.set_line(&id, 1, "   ").unwrap();
    m.set_line(&id, 99, "Nobody").unwrap();
    let v = m.view(&id).unwrap();
    assert!(v.lines[0].text == "Hi, I'm Ada." && v.lines[1].text == lines[1].text && v.lines.len() == lines.len());

    let asked = || s.world.lock().asked.len();
    s.world.lock().miscounts = true;
    let before = asked();
    let said = m.translate(&id, "Spanish").await.unwrap();
    assert!(said.len() == lines.len() && said[0] == "¡Hi, I'm Ada.!", "{said:?}");
    assert_eq!(asked() - before, 3, "one that was too short, and its two halves");
    // Known already, but for what has changed.
    assert!(m.translate(&id, "Spanish").await.unwrap() == said && asked() - before == 3);
    m.set_line(&id, 0, "Hello.").unwrap();
    let how = How { end: export::End::Txt, parts: export::Parts { summary: false, transcript: true, notes: false, names: true, times: false }, language: Some("Spanish".into()) };
    let text = String::from_utf8(m.file(&id, &how).unwrap()).unwrap();
    assert!(text.contains("Hello.") && text.contains(&said[1]) && !text.contains(&said[0]), "{text}");
    assert_eq!(m.translate(&id, "Spanish").await.unwrap()[0], "¡Hello.!");
    assert_eq!(asked() - before, 4);
    s.settings.write().meetings.llm = ModelRef::default();
    assert!(m.translate(&id, "German").await.is_err() && m.translate(&id, "Spanish").await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn knows_when_somebody_waits_for_an_answer() {
    use futures_util::FutureExt;
    let s = Stage::new("waiting").await;
    let m = &s.meetings;
    let id = finished(m, &["One."], Summary::default());
    assert!(!m.answering());
    let mut answer = Box::pin(m.ask(&id, "Who is it?"));
    assert!((&mut answer).now_or_never().is_none() && m.answering());
    answer.await.unwrap();
    assert!(!m.answering() && m.view(&id).unwrap().meeting.asked.len() == 1);
    // The question is dropped, or can't be answered.
    assert!(m.ask(&id, "Who?").now_or_never().is_none());
    assert!(m.ask("nobody", "Who?").await.is_err() && !m.answering());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_answer_changes_nothing() {
    let s = Stage::new("empty").await;
    let empty = json!({ "language": "en", "speakers": [], "topics": [], "decisions": [], "actions": [], "questions": [], "overview": "", "title": "" });
    let base = testing::serve(move |_, _| (200, "application/json", json!({ "choices": [{ "message": { "content": empty.to_string() } }] }).to_string())).await;
    let m = &s.meetings;
    let id = finished(m, &["One.", "Two."], two_tasks("Ada", "Bob"));
    s.settings.write().providers.custom.base_url = format!("{base}/v1");
    // The wishes are kept as well, for the next try.
    m.store.change(&id, |m| m.state = State::Failed).unwrap();
    m.summarize(&id, Some("standup".into()), Some("Keep it short".into())).unwrap();
    let v = s.written(&id).await;
    assert!(v.meeting.trouble.is_some_and(|t| t.text.contains("empty")) && v.meeting.summary.is_some_and(|s| s.actions.len() == 2));
    assert!(v.meeting.template == "standup" && v.meeting.wishes == "Keep it short");
}

#[tokio::test(flavor = "multi_thread")]
async fn says_what_no_line_shows() {
    use summary::Origin;
    let s = Stage::new("unproven").await;
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let (heard, tidy) = (asked.clone(), Arc::new(AtomicBool::new(false)));
    let tidies = tidy.clone();
    let base = testing::serve(move |_, body| {
        let body = String::from_utf8_lossy(body).into_owned();
        let mut v = record();
        v["decisions"] = json!([{ "text": "It ships on Monday.", "refs": [1] }, { "text": "It costs nothing.", "refs": [77] }, { "text": "Selin agrees.", "refs": [0] }]);
        if tidies.load(Ordering::Relaxed) && body.contains("have no refs") {
            // A model that makes it easy for itself.
            (v["topics"], v["decisions"], v["actions"]) = (json!([]), json!([]), json!([]));
        }
        heard.lock().push(body);
        (200, "application/json", json!({ "choices": [{ "message": { "content": v.to_string() } }] }).to_string())
    })
    .await;
    let m = &s.meetings;
    let id = finished(m, &["One.", "Two."], Summary::default());
    s.settings.write().providers.custom.base_url = format!("{base}/v1");
    let write = || async {
        m.summarize(&id, None, None).unwrap();
        let summary = s.written(&id).await.meeting.summary.unwrap();
        (summary.decisions.iter().map(|d| d.origin).collect::<Vec<_>>(), std::mem::take(&mut *asked.lock()))
    };
    m.set_notes(&id, "Selin agreed on the phone".into()).unwrap();
    let (origins, asked) = write().await;
    assert_eq!(origins, [None, Some(Origin::Unknown), Some(Origin::Notes)]);
    // The check was told what to look for, and nothing that is in order.
    assert!(asked.len() == 2 && !asked[0].contains("have no refs"));
    assert!(asked[1].contains("support:\\n- It costs nothing.\\n\""), "{}", asked[1]);
    // There are no notes that it could come from. A check that throws everything away is none.
    m.set_notes(&id, String::new()).unwrap();
    tidy.store(true, Ordering::Relaxed);
    let (origins, asked) = write().await;
    assert_eq!(origins, [None, Some(Origin::Unknown), Some(Origin::Unknown)]);
    assert!(asked[1].contains("- It costs nothing.\\n- Selin agrees.\\n\""), "{}", asked[1]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_draft_is_shown_once() {
    let s = Stage::new("ticks").await;
    let m = &s.meetings;
    let written = |tasks: &[(&str, u32)]| Written {
        title: "T".into(),
        summary: Summary { overview: "o".into(), actions: tasks.iter().map(|(t, l)| task(t, "Ada", *l)).collect(), ..Default::default() },
        ..Default::default()
    };
    let id = finished(m, &["One.", "Two.", "Three."], written(&[("Send the contract", 0), ("Book it", 1)]).summary);
    m.set_done(&id, 0, true).unwrap();
    let (basis, earlier) = (m.store.transcript(&id), Mutex::default());
    // The connection was lost before the draft could be checked, and there is a second one.
    for _ in 0..2 {
        m.accept(&id, written(&[("Book it", 1)]), &basis, &earlier, true).unwrap();
    }
    m.accept(&id, written(&[("Send the contract", 0), ("Book it", 1)]), &basis, &earlier, false).unwrap();
    let done: Vec<bool> = m.view(&id).unwrap().meeting.summary.unwrap().actions.iter().map(|a| a.done).collect();
    assert_eq!(done, [true, false]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_file_is_left_alone() {
    let s = Stage::new("file").await;
    let folder = s.root.join("vault");
    s.settings.write().meetings.folder = folder.display().to_string();
    let m = &s.meetings;
    let id = s.import(4.0);
    let file = s.written(&id).await.meeting.file.unwrap();
    m.rename(&id, "Another title").unwrap();
    assert!(std::fs::read_to_string(&file).unwrap().starts_with("# Another title"));
    let mine = std::fs::read_to_string(&file).unwrap() + "\nMy own thoughts.\n";
    std::fs::write(&file, &mine).unwrap();
    m.rename(&id, "A third").unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), mine);
    // A new record gets a new file.
    m.summarize(&id, None, None).unwrap();
    let next = s.written(&id).await.meeting.file.unwrap();
    assert!(next != file && next.is_file() && std::fs::read_to_string(&file).unwrap() == mine);

    // Where nothing can be written, it says so, and tries again when it's asked to.
    let blocked = s.root.join("blocked");
    std::fs::write(&blocked, "a file, not a folder").unwrap();
    s.settings.write().meetings.folder = blocked.display().to_string();
    let id = s.import(4.0);
    let v = s.written(&id).await;
    assert!(v.meeting.trouble.unwrap().is_about(FOLDER) && v.meeting.summary.is_some());
    std::fs::remove_file(&blocked).unwrap();
    m.retry(&id).unwrap();
    let v = m.view(&id).unwrap();
    assert!(v.meeting.trouble.is_none() && v.meeting.file.unwrap().starts_with(&blocked));
}

/// Five hours, read in parts: a part that fails is the only one to be read again.
#[tokio::test(flavor = "multi_thread")]
async fn parts_are_read_once() {
    let s = Stage::new("parts").await;
    let read: Arc<Mutex<Vec<String>>> = Arc::default();
    let (seen, busy) = (read.clone(), Arc::new(Mutex::new(true)));
    let down = busy.clone();
    let base = testing::serve(move |_, body| {
        let body = String::from_utf8_lossy(body).into_owned();
        let part = body.find("Part ").map(|at| body[at + 5..].split(". ").next().unwrap().to_string()).filter(|p| p.contains(" of "));
        if *down.lock() && part.as_deref().is_some_and(|p| p.starts_with("2 of")) {
            return (400, "application/json", json!({ "error": { "message": "no" } }).to_string());
        }
        seen.lock().extend(part);
        (200, "application/json", json!({ "choices": [{ "message": { "content": record().to_string() } }] }).to_string())
    })
    .await;
    {
        let mut set = s.settings.write();
        set.providers.groq.base_url = format!("{base}/v1");
        set.providers.groq.api_key = "k".into();
        set.meetings.llm = ModelRef::new("groq", "pen");
    }
    let m = &s.meetings;
    let id = finished(m, &["Twelve words or so are said in five seconds, give or take."; 3600], Summary::default());
    m.store.change(&id, |m| m.summary = None).unwrap();
    m.summarize(&id, None, None).unwrap();
    let v = s.written(&id).await;
    assert!(v.meeting.trouble.is_some() && v.meeting.summary.is_none());
    let first = std::mem::take(&mut *read.lock());
    assert!(first.len() >= 3, "{first:?}");
    *busy.lock() = false;
    m.retry(&id).unwrap();
    assert!(s.written(&id).await.meeting.summary.is_some());
    assert_eq!(std::mem::take(&mut *read.lock()), [format!("2 of {}", first.len() + 1)]);
    // Written again because the user wants another one: everything is read again.
    m.summarize(&id, None, None).unwrap();
    s.written(&id).await;
    assert_eq!(read.lock().len(), first.len() + 1);
}

#[test]
fn notices_when_everyone_has_left() {
    let book = |done: f32, end: f32| Transcript { done: samples(done) as u64, lines: vec![Line { end, ..Default::default() }], ..Default::default() };
    let noise = |book: Transcript, voices: f32| Transcript { voices, ..book };
    let silent = |done: f32| Transcript { done: samples(done) as u64, ..Default::default() };
    let long = samples(3000.0) as u64;
    assert_eq!(forgotten(&book(1000.0, 50.0), long, 15), Some((Why::Quiet, Some(samples(55.0) as u64))));
    // Not written down that far, talked until a moment ago, or not wanted.
    assert_eq!(forgotten(&book(900.0, 50.0), long, 15), None);
    assert_eq!(forgotten(&book(1000.0, 500.0), long, 15), None);
    assert_eq!(forgotten(&book(1000.0, 50.0), long, 0), None);
    assert_eq!(forgotten(&book(1000.0, 900.0), samples(8.1 * 3600.0) as u64, 15), Some((Why::TooLong, None)));
    // There is something, but no words: it takes longer, and what may be speech stays.
    assert_eq!(forgotten(&noise(book(1000.0, 50.0), 950.0), long, 15), None);
    assert_eq!(forgotten(&noise(book(2800.0, 50.0), 2750.0), long, 15), Some((Why::Quiet, Some(samples(2755.0) as u64))));
    // Never any words: is the model deaf? Without any sound, all of it is kept, and that isn't much.
    assert_eq!(forgotten(&noise(silent(2990.0), 2980.0), long, 15), None);
    assert_eq!(forgotten(&silent(1000.0), long, 15), Some((Why::Quiet, None)));
}

#[test]
fn small_things() {
    assert!(loudness(0.0) == 0.0 && loudness(0.03) > 0.5 && loudness(1.0) == 1.0);
    let folder = std::env::temp_dir().join(format!("od-free-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.md"), "mine").unwrap();
    assert_eq!(free_path(&folder, "a.md"), folder.join("a 2.md"));
    let denied = anyhow::Error::from(std::io::Error::from_raw_os_error(13)).context("over there");
    assert!(format!("{denied:#}").contains("os error") && !in_words(&denied).contains("os error") && in_words(&denied).len() > 14);
    assert_eq!(in_words(&anyhow!("Try again.").context("No")), "No: Try again.");
    assert!(in_words(&denied).ends_with("d."), "{}", in_words(&denied));
    let _ = std::fs::remove_dir_all(folder);
}
