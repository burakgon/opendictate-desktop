//! A whole meeting from WAV files to its record, with real models. Not part of the normal tests:
//!
//! ```sh
//! OD_SETTINGS=~/path/to/settings.json OD_MIC=me.wav OD_SYSTEM=others.wav \
//!   cargo test --lib rehearsal -- --ignored --nocapture
//! ```
//!
//! `OD_SETTINGS` provides the API keys; `OD_MODELS` is a folder with models for this computer
//! (`OD_STT=local:whisper-large-v3-turbo`), which the engine runs (`cargo build` first). Leave out `OD_SYSTEM` for a meeting in a room. `OD_STT` and
//! `OD_LLM` choose the models as `provider:model`, `OD_ECHO=0.5` lets the microphone hear the
//! others, `OD_LIVE=1` writes it down as if it were still being recorded, `OD_TRANSCRIPT` reads
//! the lines from a file instead (or writes them there).

use std::{sync::Arc, time::Instant};

use super::{
    capture::Track,
    echo, export,
    speech::{samples, RATE},
    summary::{self, Input, Writer},
    transcribe::{Scribe, Speaker, Transcript, ME},
};
use crate::{
    audio, files,
    llm::Llm,
    providers::{self, Endpoint},
    settings::{ModelRef, Settings},
};

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn model(name: &str, default: &str) -> ModelRef {
    let v = var(name).unwrap_or_else(|| default.into());
    let (provider, model) = v.split_once(':').expect("provider:model");
    ModelRef::new(provider, model)
}

fn wav(path: &str) -> Vec<f32> {
    let a = audio::decode_wav(&std::fs::read(path).expect(path)).expect(path);
    audio::resample_to_16k(&a.samples, a.sample_rate)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses real models"]
async fn rehearsal() {
    let settings = var("OD_SETTINGS").map(|p| Settings::load(p.as_ref())).unwrap_or_default();
    if let Some(dir) = var("OD_MODELS") {
        crate::local::rehearse(dir.into());
    }
    let http = providers::client();
    let mut book = var("OD_TRANSCRIPT").and_then(|p| files::read_json::<Transcript>(p.as_ref())).unwrap_or_default();
    let computer = var("OD_SYSTEM").is_some() || book.speakers.iter().any(|s| s.me);
    if book.lines.is_empty() {
        let dir = std::env::temp_dir().join(format!("od-rehearsal-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut mic = wav(&var("OD_MIC").expect("OD_MIC"));
        let store = |track: Track, audio: &[f32]| {
            let bytes: Vec<u8> = audio.iter().flat_map(|v| ((v.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes()).collect();
            files::write_private(&track.path(&dir), &bytes).unwrap();
        };
        if let Some(path) = var("OD_SYSTEM") {
            let mut system = wav(&path);
            system.resize(mic.len(), 0.0);
            if let Some(level) = var("OD_ECHO").and_then(|l| l.parse().ok()) {
                let echo = echo::tests::room(&system, level, 0.09);
                mic.iter_mut().zip(echo).for_each(|(m, e)| *m += e);
            }
            store(Track::System, &system);
            book.speakers.push(Speaker { id: ME, me: true, ..Default::default() });
        }
        store(Track::Mic, &mic);
        let stt = model("OD_STT", "openrouter:microsoft/mai-transcribe-2.5");
        let scribe = Scribe {
            http: http.clone(),
            endpoint: Arc::new(Endpoint::resolve(&settings.providers, &stt.provider).unwrap()),
            model: stt.model,
            language: var("OD_LANGUAGE"),
            terms: Arc::new(var("OD_TERMS").map(|t| t.split(',').map(|s| s.trim().to_string()).collect()).unwrap_or_default()),
            dir: dir.clone(),
            computer,
            call: computer,
            company: false,
            memory: Arc::default(),
        };
        let begun = Instant::now();
        let total = mic.len() as u64;
        let mut available = if var("OD_LIVE").is_some() { 0 } else { total };
        loop {
            match scribe.step(&book, available, available == total).await.unwrap() {
                Some(piece) => {
                    piece.add_to(&mut book);
                    println!("written down up to {} after {:.1} s", summary::clock(book.done as f32 / RATE as f32), begun.elapsed().as_secs_f32());
                }
                None if available == total => break,
                None => available = (available + samples(5.0) as u64).min(total),
            }
        }
        assert_eq!(book.done, samples(mic.len() as f32 / RATE as f32) as u64);
        println!("{} lines, ${:.4}, language {:?}", book.lines.len(), book.cost, book.language);
        if let Some(path) = var("OD_TRANSCRIPT") {
            files::write_json(path.as_ref(), &book).unwrap();
        }
        let _ = std::fs::remove_dir_all(dir);
    }
    let labels = book.labels();
    for (i, l) in book.lines.iter().enumerate() {
        let who = l.speaker.and_then(|s| labels.get(&s)).map_or("?", String::as_str);
        println!("[{}] {} {who}: {}", i + 1, summary::clock(l.start), l.text);
    }
    if var("OD_LLM").as_deref() == Some("none") {
        return;
    }
    let llm = Llm { http: http.clone(), chatgpt: Arc::new(crate::chatgpt::ChatGpt::load(std::env::temp_dir().join("od-none.json"), http)) };
    let model = model("OD_LLM", "openrouter:anthropic/claude-sonnet-5.6");
    let notebook = Default::default();
    let mut writer = Writer::new(&llm, &settings.providers, &model, crate::providers::Reasoning::Medium, var("OD_CHECK").as_deref() != Some("0"), &notebook);
    if let Some(part) = var("OD_PART").and_then(|p| p.parse().ok()) {
        writer.part = part;
    }
    let started = var("OD_STARTED").and_then(|s| s.parse().ok()).unwrap_or_else(crate::history::now_ms);
    let template = summary::templates().into_iter().find(|t| Some(&t.id) == var("OD_TEMPLATE").as_ref()).map(|t| t.prompt).unwrap_or_default();
    let (notes, terms) = (var("OD_NOTES").unwrap_or_default(), var("OD_TERMS").unwrap_or_default());
    let input = Input { transcript: &book, started, computer, notes: &notes, template_id: "auto", template: &template, kinds: &summary::templates()[1..], instructions: "", language: "", terms: &terms };
    let begun = Instant::now();
    let progress = |step| println!("{step:?} after {:.1} s", begun.elapsed().as_secs_f32());
    let written = writer.write(&input, progress, |draft| println!("draft: {}", draft.title)).await.unwrap();
    println!("done after {:.1} s; names: {:?}\n", begun.elapsed().as_secs_f32(), written.names);
    let mut named = book.clone();
    for (id, name) in &written.names {
        if let Some(s) = named.speakers.iter_mut().find(|s| s.id == *id) {
            s.name.clone_from(name);
        }
    }
    let labels = named.labels();
    let doc = export::Document {
        title: &written.title,
        started,
        secs: book.lines.last().map_or(0.0, |l| l.end),
        summary: Some(&written.summary),
        notes: &notes,
        transcript: None,
        people: named.people().iter().map(|p| labels[&p.id].clone()).collect(),
        me: "",
        translated: None,
    };
    println!("{}", doc.markdown());
    let s = &written.summary;
    let points = s.topics.iter().flat_map(|t| &t.points).chain(&s.decisions).chain(&s.questions).map(|p| (&p.text, &p.refs, p.origin));
    for (text, refs, origin) in points.chain(s.actions.iter().map(|a| (&a.task, &a.refs, a.origin))) {
        println!("{:?} {} {text}", refs.iter().map(|r| r + 1).collect::<Vec<_>>(), origin.map(|o| format!("{o:?}")).unwrap_or_default());
    }
    println!("due dates: {:?}", s.actions.iter().map(|a| a.due_date.as_deref()).collect::<Vec<_>>());
    if let Some(question) = var("OD_ASK") {
        println!("\n{question}\n{}", writer.answer(&input, &doc.markdown(), &[], &question).await.unwrap());
    }
}
