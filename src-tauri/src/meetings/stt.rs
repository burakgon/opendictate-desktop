//! Speech-to-text with times and speakers. Providers differ a lot in what they return, so each
//! model is asked for as much as it can give: speakers and times, times only, or just the text.

use std::{collections::HashMap, sync::Arc, time::Duration};

use anyhow::{anyhow, bail, Result};
use base64::Engine;
use parking_lot::Mutex;
use serde_json::{json, Value};

use crate::providers::{backoff, error_from, retryable, Endpoint, SttStyle, ATTEMPTS};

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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Abilities {
    pub detail: Detail,
    pub terms: bool,
}

static KNOWN: Mutex<Option<HashMap<String, Abilities>>> = Mutex::new(None);

fn remember(key: &str, abilities: Abilities) {
    KNOWN.lock().get_or_insert_with(HashMap::new).insert(key.to_string(), abilities);
}

/// What has been found out about a model so far.
pub fn known(ep: &Endpoint, model: &str) -> Option<Abilities> {
    KNOWN.lock().as_ref()?.get(&format!("{}:{model}", ep.info.id)).copied()
}

/// What a model can do. OpenRouter publishes it; for the rest it follows from the model's name.
pub async fn abilities(http: &reqwest::Client, ep: &Endpoint, model: &str) -> Abilities {
    if let Some(a) = known(ep, model) {
        return a;
    }
    let key = format!("{}:{model}", ep.info.id);
    let name = model.to_lowercase();
    let guess = match ep.info.id {
        "openai" if name.contains("diarize") => Abilities { detail: Detail::Speakers, terms: false },
        "openai" if name.contains("whisper") => Abilities { detail: Detail::Times, terms: true },
        "openai" => Abilities { detail: Detail::Text, terms: true },
        "mistral" => Abilities { detail: Detail::Speakers, terms: false },
        // Whisper servers; those that can't do times say so and are asked again for the text.
        _ => Abilities { detail: Detail::Times, terms: true },
    };
    if ep.info.id != "openrouter" {
        return guess;
    }
    let ask = http.get(ep.url(&format!("audio/transcriptions/models/{model}"))).timeout(Duration::from_secs(10)).send();
    let answer: Option<Value> = match ask.await {
        Ok(r) if r.status().is_success() => r.json().await.ok(),
        _ => None,
    };
    let Some(parameters) = answer.as_ref().and_then(|v| v.pointer("/output_modalities/0/supported_parameters")) else { return guess };
    let verbose = parameters.pointer("/response_format/values").and_then(Value::as_array).is_some_and(|v| v.iter().any(|x| x == "verbose_json"));
    let detail = match (verbose, parameters.get("diarize").is_some()) {
        (true, true) => Detail::Speakers,
        (true, false) => Detail::Times,
        _ => Detail::Text,
    };
    let abilities = Abilities { detail, terms: parameters.get("keyterms").is_some() };
    remember(&key, abilities);
    abilities
}

pub async fn transcribe(http: &reqwest::Client, ep: &Endpoint, req: &Request<'_>) -> Result<Heard> {
    if req.model.trim().is_empty() {
        bail!("No speech-to-text model selected for meetings");
    }
    if ep.info.stt == SttStyle::None {
        bail!("{} does not offer speech-to-text. Pick another provider for transcription.", ep.info.name);
    }
    let known = abilities(http, ep, req.model).await;
    let mut detail = known.detail.min(if req.speakers { Detail::Speakers } else { Detail::Times });
    let timeout = Duration::from_secs(60 + req.secs as u64);
    let mut attempt = 1;
    loop {
        let sent = build(http, ep, req, detail, known.terms)?.timeout(timeout).send().await;
        let resp = match sent {
            Ok(r) => r,
            Err(e) if attempt < ATTEMPTS => {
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
        if matches!(status.as_u16(), 400 | 404 | 415 | 422) && detail > Detail::Text {
            let body = resp.text().await.unwrap_or_default();
            detail = if detail == Detail::Speakers { Detail::Times } else { Detail::Text };
            log::info!("'{}' can't give that much detail ({status}: {}); asking for {detail:?}", req.model, body.chars().take(160).collect::<String>());
            if status.as_u16() != 404 {
                remember(&format!("{}:{}", ep.info.id, req.model), Abilities { detail, ..known });
            }
            continue;
        }
        if !status.is_success() {
            return Err(error_from(resp, "Transcription").await);
        }
        let v: Value = resp.json().await.map_err(|_| anyhow!("The transcription could not be read."))?;
        return Ok(parse(&v));
    }
}

fn build(http: &reqwest::Client, ep: &Endpoint, req: &Request, detail: Detail, terms: bool) -> Result<reqwest::RequestBuilder> {
    let hint = req.terms.join(", ");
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
        Detail::Times => form.text("response_format", "verbose_json").text("timestamp_granularities[]", "segment").text("temperature", "0"),
        Detail::Text => form.text("response_format", "json").text("temperature", "0"),
    };
    if let Some(l) = req.language {
        form = form.text("language", l.to_string());
    }
    if terms && !hint.is_empty() {
        form = form.text("prompt", hint);
    }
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
    fn detail_steps_down() {
        assert!(Detail::Speakers > Detail::Times && Detail::Times > Detail::Text);
        assert_eq!(Detail::Speakers.min(Detail::Times), Detail::Times);
    }
}
