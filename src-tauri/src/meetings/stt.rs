//! Speech-to-text with times and speakers. Providers differ a lot in what they return, so each
//! model is asked for as much as it can give: speakers and times, times only, or just the text.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{anyhow, bail, Result};
use base64::Engine;
use parking_lot::Mutex;
use serde_json::{json, Value};

use crate::providers::{backoff, failure_in, in_service, is_gone, refused, retryable, with_hints, Endpoint, SttStyle, ATTEMPTS};

/// A piece of speech: a word, or a few sentences. Times are seconds from the start of the audio.
#[derive(Debug, Clone, PartialEq)]
pub struct Spoken {
    pub start: f32,
    pub end: f32,
    pub text: String,
    /// The model's own name for the voice; only means something within one request.
    pub voice: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Heard {
    pub text: String,
    /// Empty when the model doesn't say when things were said.
    pub spoken: Vec<Spoken>,
    /// `spoken` holds single words.
    pub words: bool,
    pub language: Option<String>,
    /// US dollars, when the provider says.
    pub cost: f64,
}

#[derive(Clone)]
pub struct Request<'a> {
    pub model: &'a str,
    pub wav: Arc<Vec<u8>>,
    pub secs: f32,
    pub language: Option<&'a str>,
    /// Names and terms to listen for.
    pub terms: &'a [String],
    pub speakers: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Detail {
    Text,
    Times,
    Speakers,
}

/// What a model can do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Abilities {
    /// Says who is speaking, and then also when.
    pub speakers: bool,
    /// Says when something was said, but not by whom.
    pub times: bool,
    pub terms: bool,
}

impl Abilities {
    /// The most to ask for. Whoever is speaking doesn't matter when there is only one person to
    /// hear, but some models give the times only together with the speakers.
    pub fn best(self, speakers: bool) -> Detail {
        if self.speakers && (speakers || !self.times) {
            Detail::Speakers
        } else if self.times {
            Detail::Times
        } else {
            Detail::Text
        }
    }

    fn without(self, detail: Detail) -> Self {
        match detail {
            Detail::Speakers => Self { speakers: false, ..self },
            Detail::Times => Self { times: false, ..self },
            Detail::Text => self,
        }
    }
}

static KNOWN: Mutex<Option<HashMap<String, (Abilities, Instant)>>> = Mutex::new(None);
/// Found out by being refused, which may have had another reason: worth another try after a while.
const TRUSTED: Duration = Duration::from_secs(30 * 60);

fn remember(ep: &Endpoint, model: &str, abilities: Abilities) {
    KNOWN.lock().get_or_insert_with(HashMap::new).insert(format!("{}:{model}", ep.info.id), (abilities, Instant::now()));
}

fn remembered(ep: &Endpoint, model: &str) -> Option<(Abilities, Instant)> {
    KNOWN.lock().as_ref()?.get(&format!("{}:{model}", ep.info.id)).copied()
}

/// What has been found out about a model so far.
pub fn known(ep: &Endpoint, model: &str) -> Option<Abilities> {
    remembered(ep, model).map(|(a, _)| a)
}

/// What a model can do. OpenRouter publishes it; for the rest it follows from the model's name.
pub async fn abilities(http: &reqwest::Client, ep: &Endpoint, model: &str) -> Abilities {
    if ep.info.stt == SttStyle::Local {
        return crate::local::abilities(model);
    }
    let model = in_service(ep, model);
    let before = remembered(ep, model);
    if let Some((a, _)) = before.filter(|(_, when)| when.elapsed() < TRUSTED) {
        return a;
    }
    let name = model.to_lowercase();
    let can = |speakers, times, terms| Abilities { speakers, times, terms };
    let guess = match ep.info.id {
        "openai" if name.contains("diarize") => can(true, false, false),
        "openai" if name.contains("whisper") => can(false, true, true),
        "openai" => can(false, false, true),
        "mistral" => can(true, true, false),
        // Whisper servers; those that can't do times say so and are asked again for the text.
        _ => can(false, true, true),
    };
    if ep.info.id != "openrouter" {
        return guess;
    }
    let ask = http.get(ep.url(&format!("audio/transcriptions/models/{model}"))).timeout(Duration::from_secs(10)).send();
    let answer: Option<Value> = match ask.await {
        Ok(r) if r.status().is_success() => r.json().await.ok(),
        _ => None,
    };
    let Some(parameters) = answer.as_ref().and_then(|v| v.pointer("/output_modalities/0/supported_parameters")) else {
        // What was known before is better than a guess.
        return before.map_or(guess, |(a, _)| a);
    };
    let verbose = parameters.pointer("/response_format/values").and_then(Value::as_array).is_some_and(|v| v.iter().any(|x| x == "verbose_json"));
    let abilities = can(verbose && parameters.get("diarize").is_some(), verbose, parameters.get("keyterms").is_some());
    remember(ep, model, abilities);
    abilities
}

pub async fn transcribe(http: &reqwest::Client, ep: &Endpoint, req: &Request<'_>) -> Result<Heard> {
    if req.model.trim().is_empty() {
        bail!("No speech-to-text model selected for meetings");
    }
    if ep.info.stt == SttStyle::Local {
        return crate::local::hear(req).await;
    }
    if ep.info.stt == SttStyle::None {
        bail!("{} does not offer speech-to-text. Pick another provider for transcription.", ep.info.name);
    }
    let mut can = abilities(http, ep, req.model).await;
    let mut language = req.language;
    let mut stepped_down = false;
    // A computer of one's own may be slower than people speak.
    let timeout = Duration::from_secs(if ep.info.id == "custom" { 120 + req.secs as u64 * 6 } else { 60 + req.secs as u64 });
    let mut attempt = 1;
    loop {
        let model = in_service(ep, req.model);
        let detail = can.best(req.speakers);
        let sent = build(http, ep, &Request { model, language, ..req.clone() }, detail, can.terms)?.timeout(timeout).send().await;
        let resp = match sent {
            Ok(r) => r,
            // Only if nothing was sent: everything else may have to be paid.
            Err(e) if attempt < ATTEMPTS && e.is_connect() => {
                log::warn!("transcription attempt {attempt} got no answer ({e}); retrying");
                tokio::time::sleep(Duration::from_secs(u64::from(attempt) * 2)).await;
                attempt += 1;
                continue;
            }
            Err(e) => return Err(ep.unreachable(&e)),
        };
        let status = resp.status();
        if (retryable(status) || status.as_u16() == 524) && attempt < ATTEMPTS {
            let wait = backoff(resp, attempt).await;
            log::warn!("transcription attempt {attempt} failed ({status}); retrying in {wait:?}");
            tokio::time::sleep(wait).await;
            attempt += 1;
            continue;
        }
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            if is_gone(ep, model, status.as_u16(), &body) {
                can = abilities(http, ep, req.model).await;
                continue;
            }
            if matches!(status.as_u16(), 400 | 404 | 415 | 422) && detail > Detail::Text {
                let why: String = body.chars().take(160).collect();
                if language.is_some() && body.to_lowercase().contains("language") {
                    log::info!("'{model}' doesn't take the language together with {detail:?} ({status}: {why})");
                    language = None;
                } else {
                    can = can.without(detail);
                    stepped_down = true;
                    log::info!("'{model}' can't give that much detail ({status}: {why}); asking for {:?}", can.best(req.speakers));
                }
                continue;
            }
            return Err(refused(ep.who(), status.as_u16(), &body).into());
        }
        let v: Value = resp.json().await.map_err(|_| anyhow!("The transcription could not be read."))?;
        if let Some((code, text)) = failure_in(&v) {
            if attempt < ATTEMPTS && reqwest::StatusCode::from_u16(code).is_ok_and(retryable) {
                log::warn!("transcription attempt {attempt} failed upstream ({code}); retrying");
                tokio::time::sleep(Duration::from_secs(u64::from(attempt))).await;
                attempt += 1;
                continue;
            }
            return Err(refused(ep.who(), code, &text).into());
        }
        // Silence is an empty text; no text at all is no answer.
        if ["text", "segments", "words"].iter().all(|k| v.get(k).is_none()) {
            log::warn!("{} answered without a transcription: {}", ep.who(), v.to_string().chars().take(200).collect::<String>());
            bail!("The transcription could not be read.");
        }
        if stepped_down {
            // It was the detail then, and not the sound.
            remember(ep, model, can);
        }
        return Ok(parse(&v));
    }
}

fn build(http: &reqwest::Client, ep: &Endpoint, req: &Request, detail: Detail, terms: bool) -> Result<reqwest::RequestBuilder> {
    if ep.info.stt == SttStyle::OpenRouterJson {
        let mut body = json!({
            "model": req.model,
            "input_audio": { "data": base64::engine::general_purpose::STANDARD.encode(req.wav.as_slice()), "format": "wav" },
            "temperature": 0,
        });
        if let Some(l) = req.language {
            body["language"] = json!(l);
        }
        if detail > Detail::Text {
            body["response_format"] = json!("verbose_json");
            body["timestamp_granularities"] = json!(["segment", "word"]);
        }
        if detail == Detail::Speakers {
            body["diarize"] = json!(true);
        }
        if terms && !req.terms.is_empty() {
            body["keyterms"] = json!(req.terms);
        }
        return Ok(ep.auth(http.post(ep.url("audio/transcriptions"))).json(&body));
    }
    let part = reqwest::multipart::Part::bytes(req.wav.as_ref().clone()).file_name("audio.wav").mime_str("audio/wav")?;
    let mut form = reqwest::multipart::Form::new().part("file", part).text("model", req.model.to_string());
    let mistral = ep.info.id == "mistral";
    form = match detail {
        Detail::Speakers if mistral => form.text("diarize", "true").text("timestamp_granularities", "segment"),
        Detail::Speakers => form.text("response_format", "diarized_json").text("chunking_strategy", "auto"),
        Detail::Times if mistral => form.text("timestamp_granularities", "segment"),
        Detail::Times => form.text("response_format", "verbose_json").text("timestamp_granularities[]", "segment"),
        Detail::Text => form.text("response_format", "json"),
    };
    // OpenAI's models begin with 0 by themselves.
    if detail < Detail::Speakers && ep.info.id != "openai" {
        form = form.text("temperature", "0");
    }
    let form = with_hints(form, ep, req.model, req.language, if terms { req.terms } else { &[] });
    Ok(ep.auth(http.post(ep.url("audio/transcriptions"))).multipart(form))
}

fn voice(v: &Value) -> Option<String> {
    ["speaker", "speaker_label", "speaker_id"].iter().find_map(|k| match &v[*k] {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    })
}

fn parse(v: &Value) -> Heard {
    let list = |key: &str, text_keys: [&str; 2]| -> Vec<Spoken> {
        let items = v[key].as_array().cloned().unwrap_or_default();
        items
            .iter()
            .filter(|w| w["type"].as_str().is_none_or(|t| !matches!(t, "spacing" | "audio_event")))
            .filter_map(|w| {
                let text = text_keys.iter().find_map(|k| w[*k].as_str())?.trim().to_string();
                let seconds = |key: &str| w[key].as_f64().map(|x| x as f32);
                Some(Spoken { start: seconds("start")?, end: seconds("end")?, text, voice: voice(w) }).filter(|w| !w.text.is_empty())
            })
            .collect()
    };
    let text = v["text"].as_str().unwrap_or_default().trim().to_string();
    let segments = list("segments", ["text", "text"]);
    let words = with_voices(list("words", ["word", "text"]), &segments);
    // Words are more exact, but some models return them without their punctuation.
    let marks = |s: &str| s.chars().filter(|c| matches!(c, '.' | ',' | '?' | '!' | ':' | '。' | '、' | '？' | '，')).count();
    let written: usize = words.iter().map(|w| marks(&w.text)).sum();
    let exact = !words.is_empty() && written * 10 >= marks(&text) * 7;
    Heard {
        text,
        spoken: if exact || segments.is_empty() { words } else { segments },
        words: exact,
        language: v["language"].as_str().filter(|l| !l.is_empty()).map(str::to_string),
        cost: v.pointer("/usage/cost").and_then(Value::as_f64).unwrap_or(0.0),
    }
}

/// Some models tell the speaker of a segment, but not of its words.
fn with_voices(mut words: Vec<Spoken>, segments: &[Spoken]) -> Vec<Spoken> {
    if words.iter().all(|w| w.voice.is_none()) {
        for w in &mut words {
            let middle = (w.start + w.end) / 2.0;
            w.voice = segments.iter().find(|s| (s.start..=s.end).contains(&middle)).and_then(|s| s.voice.clone());
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers;

    /// What OpenAI documents for its model that tells voices apart: other formats than
    /// `diarized_json` give no times, and a longer recording needs `chunking_strategy`.
    #[tokio::test]
    async fn asks_the_model_that_only_knows_speakers() {
        let base = crate::testing::serve(|_, body| {
            let body = String::from_utf8_lossy(body);
            if body.contains("diarized_json") && body.contains("chunking_strategy") {
                (200, "application/json", json!({ "text": "Hi.", "segments": [{ "start": 0.1, "end": 0.9, "text": "Hi.", "speaker": "A" }] }).to_string())
            } else {
                (400, "application/json", json!({ "error": { "message": "response_format is not compatible with this model" } }).to_string())
            }
        })
        .await;
        let ep = Endpoint { info: providers::info("openai").unwrap(), base_url: base, api_key: "k".into() };
        let http = providers::client();
        for speakers in [false, true, true] {
            let request = Request { model: "gpt-4o-transcribe-diarize", wav: Arc::default(), secs: 90.0, language: None, terms: &[], speakers };
            assert_eq!(transcribe(&http, &ep, &request).await.unwrap().spoken.len(), 1, "with speakers: {speakers}");
        }
    }

    #[tokio::test]
    async fn an_answer_without_a_text_is_no_silence() {
        let ask = |answer: Value| async move {
            let base = crate::testing::serve(move |_, _| (200, "application/json", answer.to_string())).await;
            let ep = Endpoint { info: providers::info("custom").unwrap(), base_url: base, api_key: String::new() };
            transcribe(&providers::client(), &ep, &Request { model: "ears", wav: Arc::default(), secs: 3.0, language: None, terms: &[], speakers: false }).await
        };
        assert_eq!(ask(json!({ "text": "" })).await.unwrap(), Heard::default());
        assert!(ask(json!({ "error": { "message": "The model is overloaded", "code": 503 } })).await.unwrap_err().to_string().contains("has a problem at the moment"));
        assert!(ask(json!({ "status": "queued" })).await.is_err());
    }

    /// A refusal rules out what was asked for, and only once something else has worked.
    #[tokio::test]
    async fn finds_out_what_a_model_can_do() {
        let base = crate::testing::serve(|_, body| {
            let body = String::from_utf8_lossy(body);
            let refuse = |why: &str| (422, "application/json", json!({ "message": why }).to_string());
            if body.contains("broken") {
                refuse("The sound can't be read")
            } else if body.contains("\"language\"") && body.contains("timestamp_granularities") {
                refuse("language and timestamp_granularities can't be used together")
            } else if body.contains("diarize") {
                refuse("diarize isn't supported")
            } else {
                (200, "application/json", json!({ "text": "Hi.", "segments": [{ "start": 0, "end": 1, "text": "Hi." }] }).to_string())
            }
        })
        .await;
        let ep = Endpoint { info: providers::info("mistral").unwrap(), base_url: base, api_key: "k".into() };
        let http = providers::client();
        let ask = |model: &'static str, wav: &str| {
            let request = Request { model, wav: Arc::new(wav.as_bytes().to_vec()), secs: 3.0, language: Some("tr"), terms: &[], speakers: true };
            let (http, ep) = (&http, &ep);
            async move { transcribe(http, ep, &request).await }
        };
        assert!(ask("small", "broken").await.is_err());
        assert_eq!(known(&ep, "small"), None, "the sound was at fault");
        assert_eq!(ask("small", "fine").await.unwrap().spoken.len(), 1);
        assert_eq!(known(&ep, "small").unwrap().best(true), Detail::Times);
    }

    #[test]
    fn reads_segments() {
        let v = json!({ "text": "Hi. Hello.", "language": "en", "usage": { "cost": 0.01 }, "segments": [
            { "start": 0.0, "end": 1.0, "text": " Hi.", "speaker": 0 },
            { "start": 1.5, "end": 2.0, "text": "Hello.", "speaker": 1 },
            { "start": 2.0, "end": 2.1, "text": "  " },
        ]});
        let h = parse(&v);
        assert_eq!(h.spoken.len(), 2);
        assert!(!h.words);
        assert_eq!(h.spoken[1], Spoken { start: 1.5, end: 2.0, text: "Hello.".into(), voice: Some("1".into()) });
        assert_eq!((h.cost, h.language.as_deref()), (0.01, Some("en")));
    }

    #[test]
    fn prefers_words_with_punctuation() {
        let word = |text: &str, start: f64| json!({ "word": text, "start": start, "end": start + 0.3, "speaker_label": "speaker_0" });
        let segments = json!([{ "start": 0, "end": 5, "text": "Well, yes. No.", "speaker": "A" }]);
        let h = parse(&json!({ "text": "Well, yes. No.", "segments": segments, "words": [word("Well,", 0.0), word("yes.", 0.4), json!({"text": "(laughs)", "type": "audio_event", "start": 0.7, "end": 0.8}), word("No.", 0.8)] }));
        assert!(h.words);
        assert_eq!(h.spoken.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["Well,", "yes.", "No."]);
        assert_eq!(h.spoken[0].voice.as_deref(), Some("speaker_0"));
        // Whisper's words come bare.
        let h = parse(&json!({ "text": "Well, yes. No.", "segments": segments, "words": [{ "word": "Well", "start": 0, "end": 1 }, { "word": "yes", "start": 1, "end": 2 }, { "word": "No", "start": 2, "end": 3 }] }));
        assert!(!h.words);
        assert_eq!(h.spoken[0].text, "Well, yes. No.");
    }

    #[test]
    fn words_get_the_voice_of_their_segment() {
        let h = parse(&json!({ "text": "Yes. No.",
            "segments": [{ "start": 0, "end": 1, "text": "Yes.", "speaker": "A" }, { "start": 1.2, "end": 2, "text": "No.", "speaker": "B" }],
            "words": [{ "word": "Yes.", "start": 0.1, "end": 0.9 }, { "word": "No.", "start": 1.3, "end": 1.9 }] }));
        assert_eq!(h.spoken.iter().map(|w| w.voice.clone().unwrap()).collect::<Vec<_>>(), ["A", "B"]);
    }

    #[test]
    fn plain_text_has_no_times() {
        let h = parse(&json!({ "text": " just text " }));
        assert_eq!(h.text, "just text");
        assert!(h.spoken.is_empty());
    }

    #[test]
    fn asks_for_as_much_as_there_is() {
        let can = |speakers, times| Abilities { speakers, times, terms: false };
        assert_eq!([can(true, true).best(true), can(true, true).best(false)], [Detail::Speakers, Detail::Times]);
        assert_eq!([can(true, false).best(false), can(false, true).best(true)], [Detail::Speakers, Detail::Times]);
        assert_eq!(can(true, true).without(Detail::Speakers).without(Detail::Times).best(true), Detail::Text);
    }

    #[tokio::test]
    async fn remembers_what_a_model_can_do() {
        let up = std::sync::Arc::new(Mutex::new(true));
        let state = up.clone();
        let base = crate::testing::serve(move |_, _| {
            let parameters = json!({ "diarize": {}, "keyterms": {}, "response_format": { "values": ["json", "verbose_json"] } });
            let good = json!({ "output_modalities": [{ "supported_parameters": parameters }] });
            if *state.lock() { (200, "application/json", good.to_string()) } else { (429, "application/json", "{}".into()) }
        })
        .await;
        let ep = Endpoint { info: crate::providers::info("openrouter").unwrap(), base_url: base, api_key: "k".into() };
        let http = crate::providers::client();
        assert!(abilities(&http, &ep, "microsoft/remembered").await.speakers);
        // Half an hour later nobody answers the question.
        *up.lock() = false;
        if let Some((_, when)) = KNOWN.lock().as_mut().and_then(|k| k.get_mut("openrouter:microsoft/remembered")) {
            *when = when.checked_sub(TRUSTED).unwrap();
        }
        assert!(abilities(&http, &ep, "microsoft/remembered").await.speakers);
        assert!(!abilities(&http, &ep, "microsoft/new").await.speakers);
    }
}
