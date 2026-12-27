//! Speech-to-text and LLM clients for OpenAI-compatible APIs (OpenRouter, OpenAI, Groq, ...).

use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};

use crate::{
    meetings::stt,
    settings::{ProviderConfig, Providers},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SttStyle {
    /// OpenRouter: JSON body with base64 `input_audio`.
    OpenRouterJson,
    /// OpenAI-style multipart upload to `/audio/transcriptions`.
    Multipart,
    /// A model on this computer.
    Local,
    None,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub base_url: &'static str,
    pub stt: SttStyle,
    pub llm: bool,
    pub key_url: &'static str,
    pub key_hint: &'static str,
    pub needs_key: bool,
}

pub const PROVIDERS: &[ProviderInfo] = &[
    ProviderInfo {
        id: crate::local::PROVIDER,
        name: "This computer",
        base_url: "",
        stt: SttStyle::Local,
        llm: false,
        key_url: "",
        key_hint: "",
        needs_key: false,
    },
    ProviderInfo {
        id: "openrouter",
        name: "OpenRouter",
        base_url: "https://openrouter.ai/api/v1",
        stt: SttStyle::OpenRouterJson,
        llm: true,
        key_url: "https://openrouter.ai/keys",
        key_hint: "sk-or-v1-...",
        needs_key: true,
    },
    ProviderInfo {
        id: "openai",
        name: "OpenAI",
        base_url: "https://api.openai.com/v1",
        stt: SttStyle::Multipart,
        llm: true,
        key_url: "https://platform.openai.com/api-keys",
        key_hint: "sk-...",
        needs_key: true,
    },
    ProviderInfo {
        id: "groq",
        name: "Groq",
        base_url: "https://api.groq.com/openai/v1",
        stt: SttStyle::Multipart,
        llm: true,
        key_url: "https://console.groq.com/keys",
        key_hint: "gsk_...",
        needs_key: true,
    },
    ProviderInfo {
        id: "mistral",
        name: "Mistral",
        base_url: "https://api.mistral.ai/v1",
        stt: SttStyle::Multipart,
        llm: true,
        key_url: "https://console.mistral.ai/api-keys",
        key_hint: "",
        needs_key: true,
    },
    ProviderInfo {
        id: "gemini",
        name: "Google Gemini",
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        stt: SttStyle::None,
        llm: true,
        key_url: "https://aistudio.google.com/apikey",
        key_hint: "AIza...",
        needs_key: true,
    },
    ProviderInfo {
        id: "anthropic",
        name: "Anthropic",
        base_url: "https://api.anthropic.com/v1",
        stt: SttStyle::None,
        llm: true,
        key_url: "https://console.anthropic.com/settings/keys",
        key_hint: "sk-ant-...",
        needs_key: true,
    },
    ProviderInfo {
        id: crate::chatgpt::PROVIDER,
        name: "ChatGPT",
        base_url: "",
        stt: SttStyle::None,
        llm: true,
        key_url: "",
        key_hint: "",
        needs_key: false,
    },
    ProviderInfo {
        id: "custom",
        name: "Custom (OpenAI-compatible)",
        base_url: "http://localhost:8000/v1",
        stt: SttStyle::Multipart,
        llm: true,
        key_url: "",
        key_hint: "optional",
        needs_key: false,
    },
];

pub fn info(id: &str) -> Option<&'static ProviderInfo> {
    PROVIDERS.iter().find(|p| p.id == id)
}

/// Models that are going to be shut down, OpenAI's on 26 February and Mistral's on 30 April 2027,
/// and the ones that take their place.
const RETIRING: &[(&str, &str, &str)] = &[
    ("openai", "whisper-1", "gpt-transcribe"),
    ("openai", "gpt-4o-transcribe", "gpt-transcribe"),
    ("openai", "gpt-4o-mini-transcribe", "gpt-transcribe"),
    ("openai", "gpt-4o-transcribe-diarize", "gpt-transcribe"),
    ("mistral", "voxtral-mini-latest", "voxtral-mini-transcribe-3"),
    ("mistral", "voxtral-mini-2602", "voxtral-mini-transcribe-3"),
];
/// Those of them that turned out to be gone.
static GONE: parking_lot::Mutex<Vec<&str>> = parking_lot::Mutex::new(vec![]);

/// The model that is asked when the user has chosen `model`: usually that one.
pub fn in_service<'a>(ep: &Endpoint, model: &'a str) -> &'a str {
    let successor = RETIRING.iter().find(|(provider, old, _)| *provider == ep.info.id && *old == model);
    successor.filter(|(_, old, _)| GONE.lock().contains(old)).map_or(model, |(_, _, new)| new)
}

/// Whether a provider refused because it has shut `model` down: from now on its successor is
/// asked instead, and what the user has chosen goes on working.
pub fn is_gone(ep: &Endpoint, model: &str, status: u16, body: &str) -> bool {
    let body = body.to_lowercase();
    let unknown = status == 404 || matches!(status, 400 | 410 | 422) && ["model_not_found", "invalid_model", "invalid model", "deprecated"].iter().any(|w| body.contains(w));
    let Some((_, old, new)) = RETIRING.iter().find(|(provider, old, _)| unknown && *provider == ep.info.id && *old == model) else { return false };
    log::warn!("{} has shut '{old}' down; using '{new}'", ep.info.name);
    let mut gone = GONE.lock();
    if !gone.contains(old) {
        gone.push(old);
    }
    true
}

/// Nobody answered, or nothing that can be used.
#[derive(Debug)]
pub struct Unreachable {
    text: String,
    why: Lost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lost {
    /// There is no connection at all: the computer is offline, the server isn't running, or the
    /// address is wrong. Nothing was sent, so it costs nothing to go on trying.
    Offline,
    /// The connection broke off. What was asked may have to be paid all the same.
    BrokeOff,
    TooSlow,
    Unreadable,
}

impl Unreachable {
    pub fn new(who: &str, hint: &str, e: &reqwest::Error) -> Self {
        log::info!("no answer from {who}: {e:?}");
        let why = if e.is_connect() {
            Lost::Offline
        } else if e.is_timeout() {
            Lost::TooSlow
        } else if std::error::Error::source(e).is_some_and(|s| s.is::<serde_json::Error>()) {
            Lost::Unreadable
        } else {
            Lost::BrokeOff
        };
        let text = match why {
            Lost::Offline => format!("Couldn’t reach {who}. {hint}"),
            Lost::BrokeOff => format!("The connection to {who} broke off."),
            Lost::TooSlow => format!("{who} took too long to answer."),
            Lost::Unreadable => format!("{who}’s answer could not be read."),
        };
        Self { text, why }
    }

    pub fn broke_off(who: &str) -> Self {
        Self { text: format!("The connection to {who} broke off."), why: Lost::BrokeOff }
    }

    /// It will be possible, but not yet.
    pub fn not_yet(text: String) -> Self {
        Self { text, why: Lost::Offline }
    }
}

/// Whether something failed only because there is no connection at the moment.
pub fn offline(e: &anyhow::Error) -> bool {
    e.downcast_ref::<Unreachable>().is_some_and(|u| u.why == Lost::Offline)
}

/// Whether the same may well work a little later.
pub fn passing(e: &anyhow::Error) -> bool {
    offline(e) || e.downcast_ref::<Unreachable>().is_some_and(|u| u.why == Lost::BrokeOff) || e.downcast_ref::<Refused>().is_some_and(Refused::may_pass)
}

impl std::fmt::Display for Unreachable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Unreachable {}

/// The provider said no.
#[derive(Debug)]
pub struct Refused {
    pub status: u16,
    text: String,
}

impl Refused {
    /// Something has to be changed in the settings first.
    pub fn until_settled(text: String) -> Self {
        Self { status: 404, text }
    }

    /// A key, the account or the choice of model is wrong: trying again won't help.
    pub fn needs_settings(&self) -> bool {
        matches!(self.status, 401..=404)
    }

    /// The provider is busy or has a problem, which usually passes.
    fn may_pass(&self) -> bool {
        reqwest::StatusCode::from_u16(self.status).is_ok_and(retryable)
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Refused {}

/// A resolved endpoint: base URL + key + behaviour.
pub struct Endpoint {
    pub info: &'static ProviderInfo,
    pub base_url: String,
    pub api_key: String,
}

impl Endpoint {
    pub fn resolve(providers: &Providers, id: &str) -> Result<Self> {
        if id.is_empty() {
            return Err(Refused::until_settled("No model is chosen for this. Choose one in the settings, under Speech and AI.".into()).into());
        }
        let info = info(id).ok_or_else(|| anyhow!("unknown provider '{id}'"))?;
        if info.stt == SttStyle::Local {
            return Ok(Self { info, base_url: String::new(), api_key: String::new() });
        }
        let cfg: &ProviderConfig = providers.get(id).ok_or_else(|| anyhow!("unknown provider '{id}'"))?;
        let base_url = if cfg.base_url.trim().is_empty() { info.base_url.to_string() } else { normalize_base_url(&cfg.base_url) };
        let api_key = cfg.api_key.trim().to_string();
        if info.needs_key && api_key.is_empty() {
            return Err(Refused { status: 401, text: format!("There is no key for {} yet. Add it in the settings, under Speech and AI.", info.name) }.into());
        }
        Ok(Self { info, base_url: base_url.trim_end_matches('/').to_string(), api_key })
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}/{}", self.base_url, path.trim_start_matches('/'))
    }

    /// What to call it in a sentence.
    pub fn who(&self) -> &str {
        if self.info.id == "custom" { &self.base_url } else { self.info.name }
    }

    pub fn unreachable(&self, e: &reqwest::Error) -> anyhow::Error {
        let hint = if self.info.id == "custom" { "Is the server running?" } else { "Check your internet connection." };
        Unreachable::new(self.who(), hint, e).into()
    }

    pub fn auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let mut req = req;
        if !self.api_key.is_empty() {
            req = req.bearer_auth(&self.api_key);
        }
        match self.info.id {
            "openrouter" => req
                .header("HTTP-Referer", "https://github.com/burakgon/opendictate-desktop")
                .header("X-Title", "OpenDictate"),
            "anthropic" => req.header("x-api-key", &self.api_key).header("anthropic-version", "2023-06-01"),
            _ => req,
        }
    }
}

/// Accepts pasted endpoint URLs such as `http://host:8000/v1/audio/transcriptions` and
/// reduces them to the API root.
pub fn normalize_base_url(url: &str) -> String {
    let mut u = url.trim().trim_end_matches('/').to_string();
    for suffix in ["/audio/transcriptions", "/audio/translations", "/chat/completions", "/completions", "/responses", "/models"] {
        if u.to_lowercase().ends_with(suffix) {
            u.truncate(u.len() - suffix.len());
            break;
        }
    }
    u.trim_end_matches('/').to_string()
}

pub fn client() -> reqwest::Client {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .pool_idle_timeout(Duration::from_secs(90))
        .user_agent(concat!("OpenDictate/", env!("CARGO_PKG_VERSION")));
    knowing_whom_to_trust(client).build().expect("failed to build HTTP client")
}

/// A Linux system without certificates of authorities can't tell who a server is, and then nothing can be
/// reached. It gets those that browsers bring along.
pub fn knowing_whom_to_trust(client: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    #[cfg(target_os = "linux")]
    {
        static NOBODY: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| reqwest::Client::builder().build().is_err());
        if *NOBODY {
            let known = webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter();
            return client.tls_certs_only(known.filter_map(|c| reqwest::Certificate::from_der(c).ok()));
        }
    }
    client
}

/// Opens (and pools) a TLS connection ahead of time so the real request starts faster.
pub async fn warm_up(http: &reqwest::Client, ep: &Endpoint) {
    if ep.base_url.is_empty() {
        return;
    }
    let _ = http.head(&ep.base_url).timeout(Duration::from_secs(5)).send().await;
}

/// What a refusal means, in plain words. The provider's own go to the log, and to the user where
/// they are the only explanation there is.
pub fn refused(who: &str, status: u16, body: &str) -> Refused {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let detail = ["/error/message", "/response/error/message", "/message", "/error", "/detail"]
        .iter()
        .find_map(|p| v.pointer(p))
        .map(|m| m.as_str().map_or_else(|| m.to_string(), str::to_string))
        .unwrap_or_else(|| body.trim().to_string());
    let detail: String = detail.chars().take(300).collect();
    log::warn!("{who} answered {status}: {detail}");
    // OpenAI says both with the status for too many requests.
    let status = match status {
        _ if body.contains("insufficient_quota") => 402,
        429 if detail.starts_with("Request too large") => 413,
        _ => status,
    };
    let text = match status {
        401 => format!("{who} didn’t accept the key."),
        402 => format!("There is no credit left at {who}."),
        413 => format!("That was too large for {who}."),
        429 => format!("{who} is getting too many requests at the moment. Try again in a little while."),
        500..=599 => format!("{who} has a problem at the moment. Try again in a little while."),
        _ if detail.is_empty() => format!("{who} refused ({status})."),
        404 => format!("{who} doesn’t know this model or address: {detail}"),
        _ => format!("{who} refused: {detail}"),
    };
    Refused { status, text }
}

/// Whether there was more to read than the model, or what is paid for, allows.
pub fn too_large(e: &anyhow::Error) -> bool {
    e.downcast_ref::<Refused>().is_some_and(|r| {
        let text = r.text.to_lowercase();
        r.status == 413 || matches!(r.status, 400 | 422) && ["context", "too long", "too large", "tokens", "reduce the length"].iter().any(|w| text.contains(w))
    })
}

pub async fn error_from(resp: reqwest::Response, ep: &Endpoint) -> anyhow::Error {
    let status = resp.status().as_u16();
    refused(ep.who(), status, &resp.text().await.unwrap_or_default()).into()
}

/// Adds the language and the names to listen for to a request with a recording. OpenAI's present
/// models have fields of their own for both.
pub fn with_hints(form: reqwest::multipart::Form, ep: &Endpoint, model: &str, language: Option<&str>, terms: &[String]) -> reqwest::multipart::Form {
    let language = language.map(str::to_string);
    if ep.info.id == "openai" && model.starts_with("gpt-transcribe") {
        let form = language.into_iter().fold(form, |f, l| f.text("languages[]", l));
        // With one of these characters in it, OpenAI refuses the whole request.
        let terms = terms.iter().map(|t| t.replace(['<', '>', '\r', '\n'], " ").trim().to_string()).filter(|t| !t.is_empty());
        return terms.fold(form, |f, t| f.text("keywords[]", t));
    }
    let form = language.into_iter().fold(form, |f, l| f.text("language", l));
    if terms.is_empty() { form } else { form.text("prompt", terms.join(", ")) }
}

pub struct SttRequest<'a> {
    pub model: &'a str,
    pub wav: Vec<u8>,
    pub language: Option<&'a str>,
    /// Names and terms to listen for.
    pub terms: &'a [String],
}

/// Statuses worth retrying: rate limits and transient upstream failures.
pub fn retryable(status: reqwest::StatusCode) -> bool {
    matches!(status.as_u16(), 408 | 429 | 500 | 502 | 503 | 504 | 529)
}

/// OpenRouter also reports a failure upstream with the status for success. Its real status, and
/// what it says.
pub fn failure_in(v: &Value) -> Option<(u16, String)> {
    let e = v.get("error").filter(|e| !e.is_null())?;
    let code = e.get("code").and_then(|c| c.as_u64().or_else(|| c.as_str()?.parse().ok())).unwrap_or(502);
    Some((code as u16, v.to_string()))
}

/// How long to wait before attempt `attempt` (1-based), honouring a provider's hint.
pub async fn backoff(resp: reqwest::Response, attempt: u32) -> Duration {
    let header = resp
        .headers()
        .get("retry-after")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.parse::<f64>().ok());
    let body: Option<Value> = resp.json().await.ok();
    let hinted = header.or_else(|| {
        body.as_ref()
            .and_then(|v| v.pointer("/error/metadata/retry_after_seconds").or_else(|| v.pointer("/error/metadata/retry_after_seconds_raw")))
            .and_then(|v| v.as_f64())
    });
    let default = 0.6 * f64::from(attempt) * f64::from(attempt);
    Duration::from_secs_f64(hinted.unwrap_or(default).clamp(0.3, 4.0))
}

pub const ATTEMPTS: u32 = 3;

pub async fn transcribe(http: &reqwest::Client, ep: &Endpoint, req: SttRequest<'_>) -> Result<String> {
    if req.model.trim().is_empty() {
        bail!("No speech-to-text model selected");
    }
    if ep.info.stt == SttStyle::Local {
        return crate::local::dictate(req.model, &req.wav, req.language, req.terms).await;
    }
    let timeout = Duration::from_secs(30 + (req.wav.len() as u64 / 32_000) / 2);
    let build = |model: &str| -> Result<reqwest::RequestBuilder> {
        Ok(match ep.info.stt {
            SttStyle::None | SttStyle::Local => bail!("{} does not offer speech-to-text. Pick another provider for transcription.", ep.info.name),
            SttStyle::OpenRouterJson => {
                let mut body = json!({
                    "model": model,
                    "input_audio": {
                        "data": base64::engine::general_purpose::STANDARD.encode(&req.wav),
                        "format": "wav",
                    },
                    "temperature": 0,
                });
                if let Some(lang) = req.language {
                    body["language"] = json!(lang);
                }
                if !req.terms.is_empty() && stt::known(ep, model).is_some_and(|a| a.terms) {
                    body["keyterms"] = json!(req.terms);
                }
                ep.auth(ep.http_post(http, "audio/transcriptions")).json(&body).timeout(timeout)
            }
            SttStyle::Multipart => {
                let part = reqwest::multipart::Part::bytes(req.wav.clone()).file_name("audio.wav").mime_str("audio/wav")?;
                let form = reqwest::multipart::Form::new()
                    .part("file", part)
                    .text("model", model.to_string())
                    .text("response_format", "json");
                // OpenAI's models begin with 0 by themselves.
                let form = if ep.info.id == "openai" { form } else { form.text("temperature", "0") };
                let form = with_hints(form, ep, model, req.language, req.terms);
                ep.auth(ep.http_post(http, "audio/transcriptions")).multipart(form).timeout(timeout)
            }
        })
    };
    let mut attempt = 1;
    let resp = loop {
        let model = in_service(ep, req.model);
        let resp = build(model)?.send().await.map_err(|e| ep.unreachable(&e))?;
        let status = resp.status();
        if retryable(status) && attempt < ATTEMPTS {
            let wait = backoff(resp, attempt).await;
            log::warn!("transcription attempt {attempt} was rate limited or failed upstream; retrying in {wait:?}");
            tokio::time::sleep(wait).await;
            attempt += 1;
            continue;
        }
        if status.is_success() {
            break resp;
        }
        let body = resp.text().await.unwrap_or_default();
        if !is_gone(ep, model, status.as_u16(), &body) {
            return Err(refused(ep.who(), status.as_u16(), &body).into());
        }
    };
    let v: Value = resp.json().await?;
    if let Some((code, text)) = failure_in(&v) {
        return Err(refused(ep.who(), code, &text).into());
    }
    let text = v
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("unexpected transcription response: {}", v.to_string().chars().take(200).collect::<String>()))?;
    Ok(text.trim().to_string())
}

impl Endpoint {
    fn http_post(&self, http: &reqwest::Client, path: &str) -> reqwest::RequestBuilder {
        http.post(self.url(path))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatMessage {
    pub role: &'static str,
    pub content: String,
}

pub fn msg(role: &'static str, content: impl Into<String>) -> ChatMessage {
    ChatMessage { role, content: content.into() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reasoning {
    /// Ask the model not to think (fastest). Steps up automatically if a model insists.
    Off,
    Low,
    Medium,
    High,
    /// Don't send any reasoning parameter.
    Default,
}

impl Reasoning {
    /// One level below, for the lighter part of a job. What is off stays off.
    pub fn less(self) -> Self {
        match self {
            Self::High => Self::Medium,
            Self::Medium => Self::Low,
            same => same,
        }
    }
}

/// A JSON schema the answer has to follow, for models that support it.
#[derive(Debug, Clone)]
pub struct Schema {
    pub name: &'static str,
    pub schema: Value,
}

/// How to ask a language model.
#[derive(Debug, Clone)]
pub struct ChatOptions {
    pub temperature: Option<f32>,
    pub reasoning: Reasoning,
    pub schema: Option<Schema>,
    pub timeout: Duration,
}

/// Candidate request variants for a reasoning preference, tried in order.
fn reasoning_variants(provider: &str, pref: Reasoning) -> Vec<Option<(&'static str, Value)>> {
    match (provider, pref) {
        (_, Reasoning::Default) => vec![None],
        ("openrouter", Reasoning::Off) => vec![
            Some(("reasoning", json!({ "enabled": false }))),
            Some(("reasoning", json!({ "effort": "minimal" }))),
            None,
        ],
        ("openrouter", Reasoning::Low) => vec![Some(("reasoning", json!({ "effort": "low" }))), None],
        ("openrouter", Reasoning::Medium) => vec![Some(("reasoning", json!({ "effort": "medium" }))), None],
        ("openrouter", Reasoning::High) => vec![Some(("reasoning", json!({ "effort": "high" }))), None],
        ("openai", Reasoning::Off) => vec![
            Some(("reasoning_effort", json!("none"))),
            Some(("reasoning_effort", json!("minimal"))),
            None,
        ],
        ("openai", Reasoning::Low) => vec![Some(("reasoning_effort", json!("low"))), None],
        ("openai", Reasoning::Medium) => vec![Some(("reasoning_effort", json!("medium"))), None],
        ("openai", Reasoning::High) => vec![Some(("reasoning_effort", json!("high"))), None],
        _ => vec![None],
    }
}

/// Remembers which reasoning variant a model accepted, so later requests don't retry.
fn reasoning_cache() -> &'static parking_lot::Mutex<std::collections::HashMap<String, usize>> {
    static CACHE: std::sync::OnceLock<parking_lot::Mutex<std::collections::HashMap<String, usize>>> = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

pub async fn chat(http: &reqwest::Client, ep: &Endpoint, model: &str, messages: &[ChatMessage], options: &ChatOptions) -> Result<String> {
    if model.trim().is_empty() {
        bail!("No language model selected");
    }
    let reasoning = options.reasoning;
    let variants = reasoning_variants(ep.info.id, reasoning);
    let cache_key = format!("{}:{model}:{reasoning:?}", ep.info.id);
    let start = reasoning_cache().lock().get(&cache_key).copied().unwrap_or(0).min(variants.len() - 1);
    let anthropic = ep.info.id == "anthropic";
    // Claude 4.7 and later refuse requests that set a temperature.
    let mut temperature = options.temperature.filter(|_| !anthropic);
    // What Claude thinks counts too, and where it stops by default isn't documented.
    let mut limit = anthropic.then_some(32_000);
    let mut schema = options.schema.as_ref();

    let mut idx = start;
    let mut attempt = 1;
    loop {
        let mut body = json!({ "model": model, "messages": messages, "stream": false });
        if let Some(t) = temperature {
            body["temperature"] = json!(t);
        }
        if let Some((key, value)) = &variants[idx] {
            body[*key] = value.clone();
        }
        if let Some(s) = schema {
            body["response_format"] = json!({ "type": "json_schema", "json_schema": { "name": s.name, "strict": true, "schema": s.schema } });
        }
        if let Some(n) = limit {
            body["max_tokens"] = json!(n);
        }
        let resp = ep
            .auth(ep.http_post(http, "chat/completions"))
            .json(&body)
            .timeout(options.timeout)
            .send()
            .await
            .map_err(|e| ep.unreachable(&e))?;
        if retryable(resp.status()) && attempt < ATTEMPTS {
            let wait = backoff(resp, attempt).await;
            log::warn!("language model attempt {attempt} was rate limited or failed upstream; retrying in {wait:?}");
            tokio::time::sleep(wait).await;
            attempt += 1;
            continue;
        }
        if resp.status() == reqwest::StatusCode::BAD_REQUEST || resp.status() == reqwest::StatusCode::UNPROCESSABLE_ENTITY {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            let lower = text.to_lowercase();
            if lower.contains("reasoning") && idx + 1 < variants.len() {
                // e.g. "Reasoning is mandatory for this endpoint and cannot be disabled."
                log::info!("'{model}' rejected reasoning variant {idx}; stepping up");
                idx += 1;
                continue;
            }
            if lower.contains("temperature") && temperature.is_some() {
                // Some reasoning models only accept the default temperature.
                temperature = None;
                continue;
            }
            if lower.contains("max_tokens") && limit.is_some() {
                // An older model that can't write that much.
                limit = None;
                continue;
            }
            if schema.is_some() && ["response_format", "json_schema", "schema", "structured", "grammar"].iter().any(|w| lower.contains(w)) {
                // The prompt describes the format as well.
                log::info!("'{model}' doesn't support JSON schemas; asking without one");
                schema = None;
                continue;
            }
            return Err(refused(ep.who(), status.as_u16(), &text).into());
        }
        if !resp.status().is_success() {
            return Err(error_from(resp, ep).await);
        }
        if idx != start {
            reasoning_cache().lock().insert(cache_key.clone(), idx);
        }
        let v: Value = resp.json().await.map_err(|e| ep.unreachable(&e))?;
        if let Some((code, text)) = failure_in(&v) {
            if attempt < ATTEMPTS && reqwest::StatusCode::from_u16(code).is_ok_and(retryable) {
                log::warn!("language model attempt {attempt} failed upstream ({code}); retrying");
                tokio::time::sleep(Duration::from_millis(600 * u64::from(attempt * attempt))).await;
                attempt += 1;
                continue;
            }
            return Err(refused(ep.who(), code, &text).into());
        }
        let content = v.pointer("/choices/0/message/content");
        let text = match content {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(parts)) => parts
                .iter()
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join(""),
            _ => bail!("The model returned an empty response"),
        };
        // Half an answer must never replace the text the user has selected.
        match v.pointer("/choices/0/finish_reason").and_then(Value::as_str) {
            Some("length") => bail!("The model stopped before it was done: this is too long for it. Try less text, or another model."),
            Some("content_filter") => bail!("{} stopped the model from answering. Try other words, or another model.", ep.who()),
            _ => {}
        }
        return Ok(clean_llm_output(&text));
    }
}

/// Strips wrappers models like to add even when told not to.
pub fn clean_llm_output(text: &str) -> String {
    let cleaned = strip_wrappers(text);
    // Markdown-style hard breaks ("two trailing spaces") look like stray spaces when typed.
    cleaned.lines().map(str::trim_end).collect::<Vec<_>>().join("\n")
}

fn strip_wrappers(text: &str) -> String {
    let mut t = text.trim();
    // Drop <think>...</think> blocks emitted inline by some reasoning models.
    let owned;
    if let Some(end) = t.find("</think>") {
        if t.starts_with("<think>") {
            owned = t[end + "</think>".len()..].trim().to_string();
            t = &owned;
        }
    }
    // Remove a single fenced block wrapping the whole answer.
    if t.starts_with("```") && t.ends_with("```") && t.len() > 6 {
        let inner = &t[3..t.len() - 3];
        let inner = match inner.find('\n') {
            Some(nl) if !inner[..nl].contains(' ') => &inner[nl + 1..],
            _ => inner,
        };
        return inner.trim().to_string();
    }
    t.to_string()
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    /// Human-readable price, when the provider publishes comparable pricing.
    pub price: Option<String>,
}

/// "$0.10 / $0.50" per million input/output tokens, from OpenRouter's per-token prices.
fn token_price(m: &Value) -> Option<String> {
    let per_m = |key: &str| -> Option<f64> {
        let v = m.pointer(&format!("/pricing/{key}"))?;
        let x = v.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64())?;
        (x >= 0.0).then_some(x * 1_000_000.0)
    };
    let (i, o) = (per_m("prompt")?, per_m("completion")?);
    if i == 0.0 && o == 0.0 {
        return Some("free".into());
    }
    let fmt = |x: f64| if x >= 10.0 { format!("${x:.0}") } else if x >= 1.0 { format!("${x:.2}") } else { format!("${x:.3}").trim_end_matches('0').to_string() };
    Some(format!("{} / {} per M tokens", fmt(i), fmt(o)))
}

/// Lists models for a provider. `kind` is "stt" or "llm".
pub async fn list_models(http: &reqwest::Client, ep: &Endpoint, kind: &str) -> Result<Vec<ModelInfo>> {
    let path = match (ep.info.id, kind) {
        ("openrouter", "stt") => "models?output_modalities=transcription",
        _ => "models",
    };
    let resp = ep.auth(http.get(ep.url(path))).timeout(Duration::from_secs(20)).send().await.map_err(|e| ep.unreachable(&e))?;
    if !resp.status().is_success() {
        return Err(error_from(resp, ep).await);
    }
    let v: Value = resp.json().await?;
    let items = v.get("data").or_else(|| v.get("models")).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out: Vec<ModelInfo> = items
        .iter()
        .filter_map(|m| {
            let id = m.get("id").or_else(|| m.get("name")).and_then(Value::as_str)?;
            let id = id.strip_prefix("models/").unwrap_or(id).to_string();
            let name = m
                .get("name")
                .or_else(|| m.get("display_name"))
                .and_then(Value::as_str)
                .map(|s| s.strip_prefix("models/").unwrap_or(s).to_string())
                .unwrap_or_else(|| id.clone());
            if ep.info.id == "openrouter" && kind == "llm" {
                let out_mods = m.pointer("/architecture/output_modalities").and_then(Value::as_array);
                if let Some(mods) = out_mods {
                    if !mods.iter().any(|x| x == "text") {
                        return None;
                    }
                }
            }
            let price = if ep.info.id == "openrouter" && kind == "llm" { token_price(m) } else { None };
            Some(ModelInfo { id, name, price })
        })
        .filter(|m| {
            let id = m.id.to_lowercase();
            let is_stt = id.contains("whisper") || id.contains("transcribe") || id.contains("stt") || id.contains("asr");
            match (ep.info.id, kind) {
                ("openrouter", _) => true,
                (_, "stt") => is_stt || ep.info.id == "custom",
                (_, _) => {
                    !is_stt
                        && !id.contains("tts")
                        && !id.contains("embed")
                        && !id.contains("dall-e")
                        && !id.contains("image")
                        && !id.contains("moderation")
                        && !id.contains("realtime")
                        && !id.contains("audio")
                }
            }
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out.dedup_by(|a, b| a.id == b.id);
    Ok(out)
}

/// Checks that a key works by listing models.
pub async fn test_provider(http: &reqwest::Client, ep: &Endpoint) -> Result<usize> {
    if ep.info.id == "openrouter" {
        // /models is public on OpenRouter; /key actually validates the key.
        let resp = ep.auth(http.get(ep.url("key"))).timeout(Duration::from_secs(15)).send().await.map_err(|e| ep.unreachable(&e))?;
        if !resp.status().is_success() {
            return Err(error_from(resp, ep).await);
        }
    }
    let models = list_models(http, ep, "llm").await?;
    Ok(models.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_plainly_what_a_refusal_means() {
        let say = |status, body: &str| refused("OpenAI", status, body);
        assert_eq!(say(401, r#"{"error":{"message":"User not found.","code":401}}"#).to_string(), "OpenAI didn’t accept the key.");
        let broke = say(429, r#"{"error":{"message":"You exceeded your current quota","code":"insufficient_quota"}}"#);
        assert!(broke.needs_settings() && broke.to_string().contains("no credit"));
        assert!(!say(429, r#"{"error":{"message":"Rate limit reached"}}"#).needs_settings());
        assert_eq!(say(404, r#"{"error":{"message":"No such model"}}"#).to_string(), "OpenAI doesn’t know this model or address: No such model");
        assert_eq!(say(400, r#"{"detail":["too short"]}"#).to_string(), r#"OpenAI refused: ["too short"]"#);
        assert_eq!(say(403, "").to_string(), "OpenAI refused (403).");
    }

    #[test]
    fn knows_when_it_was_too_much() {
        let too_large = |status, message: &str| too_large(&refused("Groq", status, &json!({ "error": { "message": message } }).to_string()).into());
        for (status, message) in [
            (413, "Request too large for model `openai/gpt-oss-120b` on tokens per minute (TPM): Limit 8000, Requested 31204"),
            (429, "Request too large for gpt-5.6 on tokens per min (TPM): Limit 30000, Requested 33120."),
            (400, "This model's maximum context length is 32768 tokens. However, your messages resulted in 41002 tokens."),
            (400, "prompt is too long: 215000 tokens > 200000 maximum"),
            (400, "the request exceeds the available context size, try increasing it"),
            (400, "Please reduce the length of the messages or completion."),
        ] {
            assert!(too_large(status, message), "{message}");
        }
        assert!(!too_large(429, "Rate limit reached for gpt-5.6 on tokens per min (TPM)") && !too_large(400, "No such voice") && !too_large(401, "Invalid key"));
    }

    /// What a form sends, as text.
    async fn sent(form: reqwest::multipart::Form) -> String {
        let seen: std::sync::Arc<parking_lot::Mutex<String>> = Default::default();
        let heard = seen.clone();
        let base = crate::testing::serve(move |_, body| {
            *heard.lock() = String::from_utf8_lossy(body).into_owned();
            (200, "application/json", "{}".into())
        })
        .await;
        client().post(base).multipart(form).send().await.unwrap();
        let text = seen.lock().clone();
        text
    }

    #[tokio::test]
    async fn tells_every_model_in_its_own_way_what_to_listen_for() {
        let ep = |id: &str| Endpoint { info: info(id).unwrap(), base_url: String::new(), api_key: "k".into() };
        let terms = ["Ayşegül".to_string(), "a<b".to_string()];
        let new = sent(with_hints(reqwest::multipart::Form::new(), &ep("openai"), "gpt-transcribe", Some("tr"), &terms)).await;
        assert!(new.contains("languages[]") && new.contains("keywords[]") && new.contains("Ayşegül") && new.contains("a b") && !new.contains("\"language\""), "{new}");
        let old = sent(with_hints(reqwest::multipart::Form::new(), &ep("groq"), "whisper-large-v3", Some("tr"), &terms)).await;
        assert!(old.contains("\"language\"") && old.contains("Ayşegül, a<b") && !old.contains("keywords"), "{old}");
    }

    #[tokio::test]
    async fn goes_on_with_the_successor_of_a_model() {
        let asked: std::sync::Arc<parking_lot::Mutex<Vec<bool>>> = Default::default();
        let heard = asked.clone();
        let base = crate::testing::serve(move |_, body| {
            let old = String::from_utf8_lossy(body).contains("voxtral-mini-2602");
            heard.lock().push(old);
            if old { (400, "application/json", r#"{"message":"Invalid model: voxtral-mini-2602","type":"invalid_model"}"#.into()) } else { (200, "application/json", r#"{"text":"Hello."}"#.into()) }
        })
        .await;
        let ep = Endpoint { info: info("mistral").unwrap(), base_url: base, api_key: "k".into() };
        let request = || SttRequest { model: "voxtral-mini-2602", wav: vec![0; 64], language: None, terms: &[] };
        assert_eq!(transcribe(&client(), &ep, request()).await.unwrap(), "Hello.");
        assert_eq!(transcribe(&client(), &ep, request()).await.unwrap(), "Hello.");
        assert_eq!(*asked.lock(), [true, false, false], "the old one is only asked once");
        assert_eq!(in_service(&ep, "voxtral-small-latest"), "voxtral-small-latest");
        assert!(!is_gone(&ep, "voxtral-mini-latest", 400, "The file is too short"));
    }

    #[test]
    fn formats_token_prices() {
        let m = json!({"pricing": {"prompt": "0.0000001", "completion": "0.0000005"}});
        assert_eq!(token_price(&m).as_deref(), Some("$0.1 / $0.5 per M tokens"));
        let m = json!({"pricing": {"prompt": "0.000002", "completion": "0.00001"}});
        assert_eq!(token_price(&m).as_deref(), Some("$2.00 / $10 per M tokens"));
        let m = json!({"pricing": {"prompt": "0", "completion": "0"}});
        assert_eq!(token_price(&m).as_deref(), Some("free"));
        assert_eq!(token_price(&json!({"pricing": {"prompt": "-1", "completion": "-1"}})), None);
    }

    #[test]
    fn normalizes_pasted_endpoints() {
        assert_eq!(normalize_base_url("http://box:8000/v1/audio/transcriptions"), "http://box:8000/v1");
        assert_eq!(normalize_base_url("http://localhost:11434/v1/chat/completions/"), "http://localhost:11434/v1");
        assert_eq!(normalize_base_url(" https://api.groq.com/openai/v1/ "), "https://api.groq.com/openai/v1");
    }

    /// Asks a stand-in that takes `answers` one after another, and returns what it was asked.
    async fn asked(provider: &str, answers: Vec<(u16, Value)>) -> (Result<String>, Vec<Value>) {
        let heard: std::sync::Arc<parking_lot::Mutex<Vec<Value>>> = Default::default();
        let (seen, answers) = (heard.clone(), parking_lot::Mutex::new(answers));
        let base = crate::testing::serve(move |_, body| {
            seen.lock().push(serde_json::from_slice(body).unwrap());
            let (status, answer) = answers.lock().remove(0);
            (status, "application/json", answer.to_string())
        })
        .await;
        let ep = Endpoint { info: PROVIDERS.iter().find(|p| p.id == provider).unwrap(), base_url: base, api_key: "k".into() };
        let options = ChatOptions { temperature: Some(0.3), reasoning: Reasoning::Default, schema: None, timeout: Duration::from_secs(5) };
        let answer = chat(&client(), &ep, "some-model", &[msg("user", "Hi")], &options).await;
        let heard = heard.lock().clone();
        (answer, heard)
    }

    fn answer(text: &str, end: &str) -> (u16, Value) {
        (200, json!({ "choices": [{ "message": { "content": text }, "finish_reason": end }] }))
    }

    #[tokio::test]
    async fn half_an_answer_is_none() {
        assert_eq!(asked("groq", vec![answer("All of it.", "stop")]).await.0.unwrap(), "All of it.");
        let error = asked("groq", vec![answer("The first half of", "length")]).await.0.unwrap_err();
        assert!(error.to_string().contains("too long"), "{error}");
        assert!(asked("groq", vec![answer("", "content_filter")]).await.0.is_err());
    }

    #[tokio::test]
    async fn a_failure_may_look_like_success() {
        let broken = (200, json!({ "error": { "message": "Upstream error", "code": 502 } }));
        let (text, asked_for) = asked("openrouter", vec![broken.clone(), answer("Hello", "stop")]).await;
        assert_eq!((text.unwrap().as_str(), asked_for.len()), ("Hello", 2));
        let gone = (200, json!({ "error": { "message": "No credits", "code": 402 } }));
        let (text, _) = asked("openrouter", vec![gone]).await;
        assert!(text.unwrap_err().downcast_ref::<Refused>().unwrap().needs_settings());
    }

    #[tokio::test]
    async fn asks_claude_the_way_it_likes() {
        let (_, asked_for) = asked("anthropic", vec![answer("Hello", "stop")]).await;
        assert!(asked_for[0].get("temperature").is_none());
        assert_eq!(asked_for[0]["max_tokens"], 32_000);
        // An older model writes less.
        let refused = json!({ "error": { "message": "max_tokens: 32000 > 8192, which is the maximum allowed number of output tokens" } });
        let (answer, asked_for) = asked("anthropic", vec![(400, refused), answer("Hello", "stop")]).await;
        assert_eq!(answer.unwrap(), "Hello");
        assert!(asked_for[1].get("max_tokens").is_none());
        let (_, asked_for) = asked("openai", vec![self::answer("Hello", "stop")]).await;
        assert!(asked_for[0]["temperature"].is_number() && asked_for[0].get("max_tokens").is_none());
    }

    #[test]
    fn reasoning_steps_up() {
        assert_eq!(reasoning_variants("openrouter", Reasoning::Off).len(), 3);
        assert_eq!(reasoning_variants("groq", Reasoning::Off), vec![None]);
        assert_eq!(reasoning_variants("openai", Reasoning::Default), vec![None]);
    }

    #[test]
    fn strips_fences_and_think() {
        assert_eq!(clean_llm_output("```\nhello\n```"), "hello");
        assert_eq!(clean_llm_output("```text\nhello world\n```"), "hello world");
        assert_eq!(clean_llm_output("<think>hmm</think>\n\nAnswer"), "Answer");
        assert_eq!(clean_llm_output("  plain  "), "plain");
        assert_eq!(clean_llm_output("Red leaves  \nAutumn wind  \nEarth"), "Red leaves\nAutumn wind\nEarth");
    }
}
