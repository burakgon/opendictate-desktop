//! Whole meetings, with sound from files and stand-ins for the models.

use std::time::Instant;

use serde_json::{json, Value};

use super::*;
use crate::{settings::ModelRef, testing};

/// How the stand-ins behave, and what they were asked.
#[derive(Default)]
struct World {
    speech: Vec<u16>,
    records: Vec<u16>,
    clips: usize,
    asked: Vec<String>,
}

struct Stage {
    meetings: Arc<Meetings>,
    settings: Arc<RwLock<Settings>>,
    world: Arc<Mutex<World>>,
    news: Arc<Mutex<Vec<News>>>,
    root: PathBuf,
}

/// Two people take turns; the clip says what was heard in which second.
fn hear(clip: usize) -> Value {
    json!({ "text": "Hi, I'm Ada. Hello Ada.", "language": "en", "segments": [
        { "start": 0.3, "end": 0.9, "text": format!("Hi, I'm Ada, clip {clip}."), "speaker": "a" },
        { "start": 1.0, "end": 2.6, "text": "Hello Ada. I'll send the budgit on Friday.", "speaker": "b" },
    ]})
}

fn record() -> Value {
    json!({
        "language": "en",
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
            let refuse = |status| (status, "application/json", json!({ "error": { "message": "no" } }).to_string());
            let json = |v: Value| (200, "application/json", v.to_string());
            if head.contains("/audio/transcriptions") {
                let status = if w.speech.is_empty() { 200 } else { w.speech.remove(0) };
                w.clips += 1;
                return if status == 200 { json(hear(w.clips)) } else { refuse(status) };
            }
            let status = if w.records.is_empty() { 200 } else { w.records.remove(0) };
            w.asked.push(String::from_utf8_lossy(body).into_owned());
            let answer = if String::from_utf8_lossy(body).contains("You answer questions") { "It is Ada. [1]".to_string() } else { record().to_string() };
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
            assert!(begun.elapsed() < Duration::from_secs(25), "waited for {what} in vain: {:?} {:?}", v.meeting, v.work);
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
        self.meetings.import("", 1_767_880_800_000, |out| Ok(out(&pcm)?)).unwrap()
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
    let wav = |name: &str, on: std::ops::Range<f32>| {
        let pcm: Vec<f32> = (0..samples(20.0)).map(|i| if on.contains(&secs(i)) { (i as f32 * 0.4).sin() * 0.2 } else { 0.0 }).collect();
        let path = s.root.join(name);
        std::fs::create_dir_all(&s.root).unwrap();
        std::fs::write(&path, crate::audio::encode_wav(&pcm, 16_000).unwrap()).unwrap();
        path
    };
    std::env::set_var("OPENDICTATE_TEST_AUDIO", wav("mic.wav", 0.2..0.8));
    std::env::set_var("OPENDICTATE_TEST_SYSTEM_AUDIO", wav("system.wav", 1.0..2.4));

    let m = &s.meetings;
    let id = m.start(Kind::Computer, false).await.unwrap();
    assert!(m.start(Kind::Room, false).await.is_err(), "one at a time");
    s.until("some sound", &id, |_| m.now().is_some_and(|n| n.secs > 1.0 && n.system > 0.3)).await;
    m.set_notes(&id, "Ask about the budget".into()).unwrap();
    m.mute(true);
    assert!(m.now().unwrap().muted);
    m.pause(true);
    tokio::time::sleep(Duration::from_millis(400)).await;
    let paused = m.now().unwrap().secs;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(m.now().unwrap().secs, paused);
    m.pause(false);
    s.until("more sound", &id, |_| m.now().is_some_and(|n| n.secs > 2.8)).await;
    assert_eq!(m.stop().await.as_deref(), Some(id.as_str()));
    assert!(m.now().is_none() && m.stop().await.is_none());

    let v = s.written(&id).await;
    assert!(v.meeting.secs > 2.7 && v.meeting.secs < 6.0, "{}", v.meeting.secs);
    // Both tracks were heard; the microphone is the user.
    assert_eq!(v.lines.iter().filter(|l| l.speaker == Some(ME)).count(), 2, "{:?}", v.lines);
    assert_eq!(v.lines.len(), 4);
    assert!(v.speakers.iter().any(|p| p.me && p.label == "Grace"));
    assert_eq!(v.meeting.title, "Budgit for Ada");
    assert!(v.sound && !Track::Mic.path(&m.store.dir(&id)).exists());
    assert!(s.world.lock().asked[0].contains("Ask about the budget"));
    assert_eq!(s.world.lock().asked.len(), 2, "a draft and a check");
    for n in [News::Started(id.clone()), News::Stopped(id.clone(), Why::Asked), News::Written(id.clone())] {
        assert!(s.told(&n), "{n:?}");
    }
    m.delete(&id).await.unwrap();
    assert!(m.view(&id).is_err() && m.list().is_empty());

    // Started by mistake: nothing said, nothing left.
    std::env::set_var("OPENDICTATE_TEST_AUDIO", wav("silence.wav", 30.0..31.0));
    let id = m.start(Kind::Room, false).await.unwrap();
    tokio::time::sleep(Duration::from_millis(900)).await;
    m.stop().await;
    let begun = Instant::now();
    while m.view(&id).is_ok() {
        assert!(begun.elapsed() < Duration::from_secs(5));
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
    assert!(asked.contains("Keep it short") && asked.contains("A stand-up."));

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
    // It is from January 2026: its sound has been kept long enough by then.
    next.meetings.sweep(1_767_880_800_000 + 29 * 24 * 3600 * 1000);
    assert!(next.meetings.view(&id).unwrap().sound);
    next.meetings.sweep(1_767_880_800_000 + 31 * 24 * 3600 * 1000);
    assert!(!next.meetings.view(&id).unwrap().sound);
}

#[test]
fn notices_when_everyone_has_left() {
    let book = |done: f32, end: f32| Transcript { done: samples(done) as u64, lines: vec![Line { end, ..Default::default() }], ..Default::default() };
    let long = samples(3000.0) as u64;
    assert_eq!(forgotten(&book(1000.0, 50.0), long, 15), Some((Why::Quiet, Some(samples(55.0) as u64))));
    // Not written down that far, talked until a moment ago, or not wanted.
    assert_eq!(forgotten(&book(900.0, 50.0), long, 15), None);
    assert_eq!(forgotten(&book(1000.0, 500.0), long, 15), None);
    assert_eq!(forgotten(&book(1000.0, 50.0), long, 0), None);
    assert_eq!(forgotten(&book(1000.0, 900.0), samples(8.1 * 3600.0) as u64, 15), Some((Why::TooLong, None)));
}

#[test]
fn small_things() {
    assert!(loudness(0.0) == 0.0 && loudness(0.03) > 0.5 && loudness(1.0) == 1.0);
    let folder = std::env::temp_dir().join(format!("od-free-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.md"), "mine").unwrap();
    assert_eq!(free_path(&folder, "a.md"), folder.join("a 2.md"));
    let _ = std::fs::remove_dir_all(folder);
}
