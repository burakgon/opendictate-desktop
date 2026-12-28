//! "Continue with ChatGPT": text requests on the user's own ChatGPT plan instead of an API key.
//!
//! This is OpenAI's sign-in for open-source apps (<https://developers.openai.com/siwc>). The
//! system browser asks the user, OpenAI registers this copy of OpenDictate as a client of theirs,
//! and the tokens it hands back work with the Responses API. That covers text; speech-to-text is
//! not part of it. What OpenDictate uses is shown, and can be limited, in ChatGPT's own settings.

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, OnceLock,
    },
    time::{Duration, Instant},
};

use anyhow::{anyhow, bail, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use parking_lot::Mutex;
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
    signature::{RsaPublicKeyComponents, RSA_PKCS1_2048_8192_SHA256},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{mpsc, Notify},
};

use crate::{
    files,
    providers::{ChatMessage, ChatOptions, ModelInfo, Reasoning, Unreachable},
};

pub const PROVIDER: &str = "chatgpt";

const ISSUER: &str = "https://auth.openai.com";
const API: &str = "https://api.openai.com/v1";
const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";
const SCOPES: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
/// Asks OpenAI to register a new client; the callback then names the one it issued.
const NEW_CLIENT: &str = "dynamic_agent_client";
const CALLBACK: &str = "/auth/callback";
const PORT: u16 = 1455;
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const ATTEMPTS: u32 = 3;
/// How long to leave the plan alone, where nobody asked for it, after its limit was reached.
const PAUSE: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Account {
    /// Issued by OpenAI for this user and workspace; reused for later sign-ins.
    client_id: String,
    subject: String,
    email: String,
    id_token: String,
    access_token: String,
    refresh_token: String,
    scopes: Vec<String>,
    /// Unix seconds.
    expires_at: u64,
}

impl Account {
    fn may_use_plan(&self) -> bool {
        !self.refresh_token.is_empty() && self.scopes.iter().any(|s| s == PLAN_SCOPE)
    }

    /// What is kept without a session: enough to come back to the same registration.
    fn signed_out(self) -> Self {
        Self { client_id: self.client_id, subject: self.subject, email: self.email, ..Default::default() }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Store {
    /// Tells this installation apart from others. Random, not derived from the user or machine.
    host_id: String,
    account: Option<Account>,
    /// Used before, and signed out. Each keeps its registration.
    others: Vec<Account>,
    /// The "you're using your ChatGPT plan" note is shown once.
    welcomed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    SignedOut,
    Ready,
    /// Signed in, but the user didn't let OpenDictate use the plan.
    PlanOff,
}

/// Which account to sign in to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Which {
    /// The one used last, or a first one.
    Last,
    /// One of [`Status::others`], by its ID.
    Other(String),
    New,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Known {
    pub id: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub access: Access,
    pub email: Option<String>,
    /// There is a registration to sign in to again.
    pub known: bool,
    /// Accounts used before this one.
    pub others: Vec<Known>,
    pub signing_in: bool,
    pub welcomed: bool,
    /// The last change is not on the disk yet, and would be lost if OpenDictate ended now.
    pub unsaved: bool,
}

/// Errors people can do something about, told apart so the UI can offer the right button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    SignedOut,
    PlanOff,
    UsageLimit,
    NotEligible,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Problem::SignedOut => "You’re signed out of ChatGPT. Sign in again in the settings, under Accounts.",
            Problem::PlanOff => "OpenDictate isn’t allowed to use your ChatGPT plan yet. Turn it on in the settings, under Accounts.",
            Problem::UsageLimit => {
                "ChatGPT usage limit reached. Check your plan and OpenDictate’s own limit at chatgpt.com/settings/usage, or choose another model."
            }
            Problem::NotEligible => "This ChatGPT account or workspace can’t be used by other apps. Choose another model.",
        })
    }
}

impl std::error::Error for Problem {}

#[derive(Debug, Clone, Default)]
struct Model {
    slug: String,
    name: String,
    /// Reasoning efforts it accepts, weakest first. Empty when the catalogue doesn't say.
    efforts: Vec<String>,
}

pub struct ChatGpt {
    path: PathBuf,
    http: reqwest::Client,
    issuer: String,
    api: String,
    store: Mutex<Store>,
    /// One refresh at a time: each one replaces the refresh token.
    refreshing: tokio::sync::Mutex<()>,
    /// Sign-ins under way; a new one replaces the one before.
    signing_in: AtomicUsize,
    /// Goes up with every sign-in and whenever one is cancelled: only the last one counts.
    attempt: AtomicUsize,
    cancel: Notify,
    unsaved: AtomicBool,
    models: Mutex<Vec<Model>>,
    /// Why, and when, the plan was refused; empty again once it works.
    refused: Mutex<Option<(Problem, Instant)>>,
    on_change: OnceLock<Box<dyn Fn(Status) + Send + Sync>>,
}

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    SystemRandom::new().fill(&mut bytes).expect("the system’s random generator");
    bytes
}

fn token() -> String {
    URL_SAFE_NO_PAD.encode(random::<32>())
}

fn new_host_id() -> String {
    let mut b = random::<16>();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("urn:uuid:{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, verifier.as_bytes()))
}

/// What the browser brought back.
#[derive(Debug, Default)]
struct Callback {
    code: String,
    client_id: Option<String>,
}

/// A sign-in the user has agreed to, before there are tokens.
struct Agreed {
    attempt: usize,
    /// Who is expected, if they were here before.
    known: Option<Account>,
    client_id: String,
    code: String,
    verifier: String,
    nonce: String,
    redirect: String,
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: Option<String>,
    id_token: Option<String>,
    expires_in: Option<u64>,
    scope: Option<String>,
}

impl ChatGpt {
    pub fn load(path: PathBuf, http: reqwest::Client) -> Self {
        Self::with_servers(path, http, ISSUER, API)
    }

    fn with_servers(path: PathBuf, http: reqwest::Client, issuer: &str, api: &str) -> Self {
        let store = files::read_json(&path).unwrap_or_default();
        Self {
            path,
            http,
            issuer: issuer.into(),
            api: api.into(),
            store: Mutex::new(store),
            refreshing: tokio::sync::Mutex::new(()),
            signing_in: AtomicUsize::new(0),
            attempt: AtomicUsize::new(0),
            cancel: Notify::new(),
            unsaved: AtomicBool::new(false),
            models: Mutex::new(vec![]),
            refused: Mutex::new(None),
            on_change: OnceLock::new(),
        }
    }

    pub fn status(&self) -> Status {
        let refused = self.refused.lock().map(|(problem, _)| problem);
        let store = self.store.lock();
        let account = store.account.as_ref();
        Status {
            access: match account.filter(|a| !a.id_token.is_empty()) {
                None => Access::SignedOut,
                Some(a) if !a.may_use_plan() => Access::PlanOff,
                // The tokens look fine, but the server doesn't think so.
                Some(_) if refused == Some(Problem::SignedOut) => Access::SignedOut,
                Some(_) if refused == Some(Problem::PlanOff) => Access::PlanOff,
                Some(_) => Access::Ready,
            },
            email: account.map(|a| a.email.clone()).filter(|e| !e.is_empty()),
            known: account.is_some_and(|a| !a.client_id.is_empty()),
            others: store.others.iter().map(|a| Known { id: a.client_id.clone(), email: a.email.clone() }).collect(),
            signing_in: self.signing_in.load(Ordering::Relaxed) > 0,
            welcomed: store.welcomed,
            unsaved: self.unsaved.load(Ordering::Relaxed),
        }
    }

    /// `f` is called with the new status whenever something about it changes.
    pub fn on_change(&self, f: impl Fn(Status) + Send + Sync + 'static) {
        let _ = self.on_change.set(Box::new(f));
    }

    fn changed(&self) {
        if let Some(f) = self.on_change.get() {
            f(self.status());
        }
    }

    pub fn welcomed(&self) {
        {
            let mut store = self.store.lock();
            store.welcomed = true;
            self.save(&store);
        }
        self.changed();
    }

    fn save(&self, store: &Store) {
        let saved = files::write_json(&self.path, store);
        if let Err(e) = &saved {
            log::error!("could not save the ChatGPT sign-in: {e}");
        }
        self.unsaved.store(saved.is_err(), Ordering::Relaxed);
    }

    /// Saves what could not be saved before. Call this every now and then.
    pub fn settle(&self) {
        if self.unsaved.load(Ordering::Relaxed) {
            self.save(&self.store.lock());
            if !self.unsaved.load(Ordering::Relaxed) {
                log::info!("saved the ChatGPT sign-in at last");
                self.changed();
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Signing in and out
    // -----------------------------------------------------------------------------------------

    pub fn cancel_sign_in(&self) {
        self.next_attempt();
    }

    fn next_attempt(&self) -> usize {
        let attempt = self.attempt.fetch_add(1, Ordering::SeqCst) + 1;
        self.cancel.notify_waiters();
        attempt
    }

    /// Fails if the user has cancelled this sign-in, or has begun another one.
    fn still(&self, attempt: usize) -> Result<()> {
        if self.attempt.load(Ordering::SeqCst) == attempt { Ok(()) } else { bail!("Sign-in cancelled") }
    }

    /// Runs the whole sign-in: opens the browser with `open` and waits for it to come back.
    pub async fn sign_in(self: &Arc<Self>, which: Which, open: impl FnOnce(&str) -> Result<()>) -> Result<Status> {
        // A second click starts over: the first browser tab may be gone.
        let attempt = self.next_attempt();
        self.signing_in.fetch_add(1, Ordering::Relaxed);
        self.changed();
        let result = self.authorize(attempt, which, open).await;
        self.signing_in.fetch_sub(1, Ordering::Relaxed);
        self.changed();
        result?;
        // So that the model list is there when the user looks at it.
        if let Err(e) = self.models().await {
            log::warn!("could not list the ChatGPT models: {e:#}");
        }
        Ok(self.status())
    }

    async fn authorize(self: &Arc<Self>, attempt: usize, which: Which, open: impl FnOnce(&str) -> Result<()>) -> Result<()> {
        let mut cancelled = std::pin::pin!(self.cancel.notified());
        // They said no to plan use before and now ask for it.
        let ask_again = which == Which::Last && self.status().access == Access::PlanOff;
        let (host_id, known) = {
            let mut store = self.store.lock();
            if store.host_id.is_empty() {
                store.host_id = new_host_id();
                self.save(&store);
            }
            let known = match &which {
                Which::Last => store.account.clone(),
                Which::Other(id) => store.others.iter().find(|a| a.client_id == *id).cloned(),
                Which::New => None,
            };
            (store.host_id.clone(), known.filter(|a| !a.client_id.is_empty()))
        };
        let listener = match TcpListener::bind(("127.0.0.1", PORT)).await {
            Ok(l) => l,
            // Another app is signing in; only the port may differ between sign-ins.
            Err(_) => TcpListener::bind(("127.0.0.1", 0)).await?,
        };
        let redirect = format!("http://127.0.0.1:{}{CALLBACK}", listener.local_addr()?.port());
        let (state, nonce, verifier) = (token(), token(), token());
        let resource = API.to_string();
        let code_challenge = challenge(&verifier);
        let mut query: Vec<(&str, &str)> = vec![
            ("response_type", "code"),
            ("redirect_uri", &redirect),
            ("scope", SCOPES),
            ("resource", &resource),
            ("state", &state),
            ("nonce", &nonce),
            ("code_challenge_method", "S256"),
            ("code_challenge", &code_challenge),
            ("ext_agent_host_id", &host_id),
        ];
        match &known {
            Some(a) => {
                query.push(("client_id", &a.client_id));
                if !a.id_token.is_empty() {
                    query.push(("id_token_hint", &a.id_token));
                }
                if !a.email.is_empty() {
                    query.push(("login_hint", &a.email));
                }
                if ask_again {
                    query.push(("prompt", "consent"));
                }
            }
            None => query.extend([("client_id", NEW_CLIENT), ("agent_name_hint", "OpenDictate")]),
        }
        let url = reqwest::Url::parse_with_params(&format!("{}/api/accounts/authorize", self.issuer), &query)?;
        // It may have been cancelled before `cancelled` began to listen.
        self.still(attempt)?;
        open(url.as_str())?;

        let callback = tokio::select! {
            r = wait_for_callback(listener, &state, &self.issuer) => r?,
            _ = &mut cancelled => bail!("Sign-in cancelled"),
            _ = tokio::time::sleep(SIGN_IN_TIMEOUT) => bail!("The sign-in took too long. Try again."),
        };
        let client_id = match (&known, callback.client_id) {
            (Some(a), Some(id)) if id != a.client_id => bail!("ChatGPT answered for a different registration. Try again."),
            (Some(a), _) => a.client_id.clone(),
            (None, Some(id)) if !id.is_empty() && id != NEW_CLIENT => id,
            (None, _) => bail!("ChatGPT didn’t finish registering OpenDictate. Try again."),
        };
        // This goes on when it is cancelled: tokens that arrive after that have to be given back.
        let (this, agreed) = (self.clone(), Agreed { attempt, known, client_id, code: callback.code, verifier, nonce, redirect });
        let exchange = tokio::spawn(async move { this.exchange(agreed).await });
        tokio::select! {
            done = exchange => done?,
            _ = cancelled => bail!("Sign-in cancelled"),
        }
    }

    async fn exchange(self: &Arc<Self>, agreed: Agreed) -> Result<()> {
        let tokens = self
            .token_request(&[
                ("grant_type", "authorization_code"),
                ("client_id", &agreed.client_id),
                ("code", &agreed.code),
                ("code_verifier", &agreed.verifier),
                ("redirect_uri", &agreed.redirect),
                ("resource", API),
            ])
            .await?
            .map_err(|code| anyhow!("ChatGPT didn’t accept the sign-in ({code}). Try again."))?;
        let unused = Account { client_id: agreed.client_id.clone(), refresh_token: tokens.refresh_token.clone().unwrap_or_default(), ..Default::default() };
        let adopted = self.adopt(agreed, tokens).await;
        // A session of the same registration might end along with the tokens nobody needs.
        let shared = || self.store.lock().account.as_ref().is_some_and(|a| a.client_id == unused.client_id && !a.refresh_token.is_empty());
        if adopted.is_err() && !shared() {
            let this = self.clone();
            tokio::spawn(async move { this.revoke(&unused).await });
        }
        adopted
    }

    /// Makes new tokens the session.
    async fn adopt(self: &Arc<Self>, agreed: Agreed, tokens: Tokens) -> Result<()> {
        let Agreed { attempt, known, client_id, nonce, .. } = agreed;
        let id_token = tokens.id_token.clone().ok_or_else(|| anyhow!("ChatGPT sent no identity. Try again."))?;
        let claims = self.verify_id_token(&id_token, &client_id, &nonce).await?;
        let subject = claims["sub"].as_str().unwrap_or_default().to_string();
        if known.as_ref().is_some_and(|a| !a.subject.is_empty() && a.subject != subject) {
            bail!("That is a different ChatGPT account. Choose “Another account” to switch.");
        }
        let account = Account {
            client_id,
            subject,
            email: claims["email"].as_str().unwrap_or_default().to_string(),
            id_token,
            access_token: tokens.access_token,
            refresh_token: tokens.refresh_token.unwrap_or_default(),
            scopes: tokens.scope.unwrap_or_default().split_whitespace().map(str::to_string).collect(),
            expires_at: files::now_secs() + tokens.expires_in.unwrap_or(3600),
        };
        let before = {
            let mut store = self.store.lock();
            self.still(attempt)?;
            let id = account.client_id.clone();
            store.others.retain(|a| a.client_id != id);
            let before = store.account.replace(account).filter(|a| a.client_id != id);
            if let Some(b) = &before {
                store.others.insert(0, b.clone().signed_out());
            }
            self.save(&store);
            before
        };
        self.models.lock().clear();
        *self.refused.lock() = None;
        log::info!("signed in with ChatGPT");
        if let Some(b) = before {
            // One session at a time is enough.
            let this = self.clone();
            tokio::spawn(async move { this.revoke(&b).await });
        }
        Ok(())
    }

    /// Ends the session at OpenAI and forgets the tokens; the registration stays for next time.
    /// Returns whether OpenAI confirmed it.
    pub async fn sign_out(&self) -> bool {
        // Not while the token to end the session with is being replaced.
        let _one = self.refreshing.lock().await;
        let Some(account) = self.store.lock().account.clone() else { return true };
        let confirmed = self.revoke(&account).await;
        self.forget(&account.refresh_token);
        log::info!("signed out of ChatGPT (confirmed: {confirmed})");
        confirmed
    }

    async fn revoke(&self, account: &Account) -> bool {
        if account.refresh_token.is_empty() {
            return true;
        }
        let form = [("token", account.refresh_token.as_str()), ("token_type_hint", "refresh_token"), ("client_id", &account.client_id)];
        for attempt in 1..=ATTEMPTS {
            let sent = self.http.post(format!("{}/api/accounts/oauth/revoke", self.issuer)).form(&form).timeout(Duration::from_secs(10)).send().await;
            match sent {
                Ok(r) if r.status().is_success() => return true,
                Ok(r) if r.status().is_client_error() => return false,
                _ => tokio::time::sleep(Duration::from_millis(400 * u64::from(attempt))).await,
            }
        }
        false
    }

    /// Forgets the session `refresh_token` belongs to. `false` when there is another one by now.
    fn forget(&self, refresh_token: &str) -> bool {
        {
            let mut store = self.store.lock();
            let Some(account) = store.account.take_if(|a| a.refresh_token == refresh_token) else { return false };
            store.account = Some(account.signed_out());
            self.save(&store);
            if self.unsaved.load(Ordering::Relaxed) {
                // There may be no room for writing, but there is for deleting: the tokens must go.
                let _ = std::fs::remove_file(&self.path);
            }
        }
        self.models.lock().clear();
        *self.refused.lock() = None;
        self.changed();
        true
    }

    /// Posts to the token endpoint. The inner error is OAuth's machine-readable code.
    async fn token_request(&self, form: &[(&str, &str)]) -> Result<std::result::Result<Tokens, String>> {
        let resp = self
            .http
            .post(format!("{}/api/accounts/oauth/token", self.issuer))
            .form(form)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| unreachable(&e))?;
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if status.is_success() {
            return Ok(Ok(serde_json::from_str(&body).map_err(|_| anyhow!("ChatGPT’s answer to the sign-in could not be read."))?));
        }
        let code = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|v| v["error"].as_str().or_else(|| v.pointer("/error/code").and_then(Value::as_str)).map(str::to_string));
        match code {
            Some(code) => Ok(Err(code)),
            None => bail!("ChatGPT didn’t answer the sign-in (HTTP {}). Try again later.", status.as_u16()),
        }
    }

    async fn verify_id_token(&self, id_token: &str, client_id: &str, nonce: &str) -> Result<Value> {
        let jwks: Value = self
            .http
            .get(format!("{}/.well-known/jwks.json", self.issuer))
            .timeout(Duration::from_secs(15))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        check_id_token(id_token, &jwks, &self.issuer, client_id, nonce, files::now_secs())
    }

    fn valid_token(&self) -> Result<Option<String>> {
        let store = self.store.lock();
        let account = store.account.as_ref().filter(|a| !a.id_token.is_empty()).ok_or(Problem::SignedOut)?;
        if !account.may_use_plan() {
            return Err(Problem::PlanOff.into());
        }
        Ok((account.expires_at > files::now_secs() + 120).then(|| account.access_token.clone()))
    }

    fn current_token(&self) -> Result<String> {
        self.valid_token()?.ok_or_else(|| Problem::SignedOut.into())
    }

    /// An access token that is good for the next request. `rejected` is one the server refused.
    async fn access_token(self: &Arc<Self>, rejected: Option<&str>) -> Result<String> {
        if let Some(t) = self.valid_token()?.filter(|t| Some(t.as_str()) != rejected) {
            return Ok(t);
        }
        // Whoever asked may stop waiting: Esc was pressed, or time is up. The answer has to be
        // kept all the same, because from now on only the refresh token in it is good.
        let (this, rejected) = (self.clone(), rejected.map(str::to_string));
        tokio::spawn(async move { this.renew(rejected.as_deref()).await }).await?
    }

    async fn renew(&self, rejected: Option<&str>) -> Result<String> {
        let usable = |t: Option<String>| t.filter(|t| Some(t.as_str()) != rejected);
        let _one = self.refreshing.lock().await;
        if let Some(t) = usable(self.valid_token()?) {
            return Ok(t);
        }
        let account = self.store.lock().account.clone().ok_or(Problem::SignedOut)?;
        let answer = self
            .token_request(&[
                ("grant_type", "refresh_token"),
                ("client_id", &account.client_id),
                ("refresh_token", &account.refresh_token),
                ("resource", API),
            ])
            .await?;
        let tokens = match answer {
            Ok(t) => t,
            Err(code) => {
                const DEAD: [&str; 6] = [
                    "invalid_grant",
                    "invalid_refresh_token",
                    "token_expired",
                    "refresh_token_expired",
                    "refresh_token_invalidated",
                    "refresh_token_reused",
                ];
                log::warn!("ChatGPT sign-in could not be renewed: {code}");
                if DEAD.contains(&code.as_str()) {
                    return if self.forget(&account.refresh_token) { Err(Problem::SignedOut.into()) } else { self.current_token() };
                }
                bail!("ChatGPT didn’t renew the sign-in ({code}). Try again later.");
            }
        };
        let mut store = self.store.lock();
        let Some(current) = store.account.as_mut().filter(|a| a.refresh_token == account.refresh_token) else {
            // Signed out, or signed in anew, meanwhile: these tokens are no longer wanted.
            drop(store);
            return self.current_token();
        };
        current.access_token = tokens.access_token.clone();
        current.expires_at = files::now_secs() + tokens.expires_in.unwrap_or(3600);
        if let Some(t) = tokens.refresh_token {
            current.refresh_token = t;
        }
        if let Some(t) = tokens.id_token {
            current.id_token = t;
        }
        if let Some(s) = tokens.scope {
            current.scopes = s.split_whitespace().map(str::to_string).collect();
        }
        let before = self.unsaved.load(Ordering::Relaxed);
        self.save(&store);
        drop(store);
        if self.unsaved.load(Ordering::Relaxed) != before {
            self.changed();
        }
        Ok(tokens.access_token)
    }

    // -----------------------------------------------------------------------------------------
    // Using the plan
    // -----------------------------------------------------------------------------------------

    /// Whether asking is pointless for a while, because the plan or OpenDictate's share of it is
    /// used up.
    pub fn used_up(&self) -> bool {
        matches!(*self.refused.lock(), Some((Problem::UsageLimit, when)) if when.elapsed() < PAUSE)
    }

    fn remember(&self, problem: Option<Problem>) {
        let before = std::mem::replace(&mut *self.refused.lock(), problem.map(|p| (p, Instant::now())));
        if before.map(|(p, _)| p) != problem {
            self.changed();
        }
    }

    /// The models this account may use, in OpenAI's order.
    pub async fn models(self: &Arc<Self>) -> Result<Vec<ModelInfo>> {
        let mut resp = None;
        let mut rejected = None;
        for _ in 0..2 {
            let token = self.access_token(rejected.as_deref()).await?;
            let r = self.http.get(format!("{}/models", self.api)).bearer_auth(&token).timeout(Duration::from_secs(20)).send().await.map_err(|e| unreachable(&e))?;
            let refused = r.status() == reqwest::StatusCode::UNAUTHORIZED;
            resp = Some(r);
            if !refused {
                break;
            }
            rejected = Some(token);
        }
        let resp = resp.expect("asked at least once");
        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            return Err(failure(status, &resp.text().await.unwrap_or_default()));
        }
        let models = parse_models(&resp.json().await?);
        *self.models.lock() = models.clone();
        Ok(models.into_iter().map(|m| ModelInfo { id: m.slug, name: m.name, price: Some("included in your plan".into()) }).collect())
    }

    /// The effort to ask for: never less than a model accepts, nothing when that is unknown.
    async fn effort(self: &Arc<Self>, model: &str, want: Reasoning) -> Option<String> {
        if want == Reasoning::Default {
            return None;
        }
        if self.models.lock().is_empty() {
            let _ = self.models().await;
        }
        let models = self.models.lock();
        let efforts = &models.iter().find(|m| m.slug == model)?.efforts;
        let named = |name: &str| efforts.iter().find(|e| *e == name).cloned();
        match want {
            Reasoning::Off => ["none", "minimal", "low"].into_iter().find_map(named),
            Reasoning::Low => named("low"),
            Reasoning::Medium => named("medium"),
            Reasoning::High => named("high"),
            Reasoning::Default => None,
        }
    }

    pub async fn chat(self: &Arc<Self>, model: &str, messages: &[ChatMessage], options: &ChatOptions) -> Result<String> {
        let result = self.respond(model, messages, options).await;
        match &result {
            Ok(_) => self.remember(None),
            Err(e) => {
                if let Some(problem) = e.downcast_ref::<Problem>() {
                    self.remember(Some(*problem));
                }
            }
        }
        result
    }

    async fn respond(self: &Arc<Self>, model: &str, messages: &[ChatMessage], options: &ChatOptions) -> Result<String> {
        if model.trim().is_empty() {
            bail!("No language model selected");
        }
        let mut effort = self.effort(model, options.reasoning).await;
        let mut schema = options.schema.as_ref();
        let system: Vec<&str> = messages.iter().filter(|m| m.role == "system").map(|m| m.content.as_str()).collect();
        let input: Vec<Value> =
            messages.iter().filter(|m| m.role != "system").map(|m| json!({ "role": m.role, "content": m.content })).collect();
        let mut attempt = 1;
        let mut rejected: Option<String> = None;
        loop {
            let token = self.access_token(rejected.as_deref()).await?;
            // The plan route takes neither a temperature nor a length limit.
            let mut body = json!({ "model": model, "instructions": system.join("\n\n"), "input": input, "store": false, "stream": true });
            if let Some(e) = &effort {
                body["reasoning"] = json!({ "effort": e });
            }
            if let Some(s) = schema {
                body["text"] = json!({ "format": { "type": "json_schema", "name": s.name, "strict": true, "schema": s.schema } });
            }
            let resp = self.http.post(format!("{}/responses", self.api)).bearer_auth(&token).json(&body).timeout(options.timeout).send().await;
            let resp = resp.map_err(|e| unreachable(&e))?;
            let status = resp.status().as_u16();
            let failed = if resp.status().is_success() {
                match read_stream(resp).await? {
                    Ok(text) => return Ok(text),
                    Err(event) => (status, event),
                }
            } else {
                (status, resp.text().await.unwrap_or_default())
            };
            let code = error_code(&failed.1);
            let param = error_param(&failed.1);
            if status == 401 && rejected.is_none() {
                rejected = Some(token);
                continue;
            }
            if status == 400 && effort.is_some() && (param.contains("reasoning") || failed.1.contains("reasoning")) {
                effort = None;
                continue;
            }
            if status == 400 && schema.is_some() && (param.starts_with("text") || failed.1.contains("json_schema")) {
                // The prompt describes the format as well.
                schema = None;
                continue;
            }
            let busy = matches!(status, 408 | 500 | 502 | 503 | 504 | 529)
                || (status == 429 && code != "subscription_sharing_usage_limit_exceeded")
                || matches!(code.as_str(), "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable" | "server_error");
            if busy && attempt < ATTEMPTS {
                log::warn!("ChatGPT attempt {attempt} failed ({status} {code}); retrying");
                tokio::time::sleep(Duration::from_millis(700 * u64::from(attempt * attempt))).await;
                attempt += 1;
                continue;
            }
            return Err(failure(failed.0, &failed.1));
        }
    }
}

fn unreachable(e: &reqwest::Error) -> anyhow::Error {
    Unreachable::new("ChatGPT", "Check your internet connection.", e).into()
}

fn error_code(body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    ["/error/code", "/response/error/code", "/code"].iter().find_map(|p| v.pointer(p).and_then(Value::as_str)).unwrap_or_default().to_string()
}

fn error_param(body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    ["/error/param", "/param"].iter().find_map(|p| v.pointer(p).and_then(Value::as_str)).unwrap_or_default().to_string()
}

fn failure(status: u16, body: &str) -> anyhow::Error {
    match error_code(body).as_str() {
        "subscription_sharing_usage_limit_exceeded" => Problem::UsageLimit.into(),
        "subscription_sharing_user_not_eligible" => Problem::NotEligible.into(),
        "chatpass_v2_scope_not_authorized" | "chatpass_v2_invalid_authorization_context" => Problem::PlanOff.into(),
        _ if status == 401 => Problem::SignedOut.into(),
        _ => crate::providers::refused("ChatGPT", status, body).into(),
    }
}

fn parse_models(v: &Value) -> Vec<Model> {
    let items = v["models"].as_array().or_else(|| v["data"].as_array()).cloned().unwrap_or_default();
    items
        .iter()
        .filter(|m| m["visibility"].as_str().unwrap_or("list") == "list")
        .filter_map(|m| {
            let slug = m["slug"].as_str().or_else(|| m["id"].as_str())?.to_string();
            let efforts = m["supported_reasoning_levels"]
                .as_array()
                .map(|l| l.iter().filter_map(|e| e["effort"].as_str().or_else(|| e.as_str()).map(str::to_string)).collect())
                .unwrap_or_default();
            Some(Model { name: m["display_name"].as_str().unwrap_or(&slug).to_string(), slug, efforts })
        })
        .collect()
}

/// Reads a Responses stream to its end. Only `response.completed` is success; anything else
/// comes back as the event that ended it.
async fn read_stream(mut resp: reqwest::Response) -> Result<std::result::Result<String, String>> {
    let mut pending: Vec<u8> = Vec::new();
    let mut text = String::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| unreachable(&e))? {
        pending.extend_from_slice(&chunk);
        while let Some(event) = next_event(&mut pending) {
            let v: Value = serde_json::from_str(&event).unwrap_or_default();
            match v["type"].as_str().unwrap_or_default() {
                "response.output_text.delta" => text.push_str(v["delta"].as_str().unwrap_or_default()),
                "response.completed" => {
                    if text.is_empty() {
                        text = output_text(&v["response"]);
                    }
                    return Ok(Ok(text));
                }
                "response.incomplete" => {
                    let why = v.pointer("/response/incomplete_details/reason").and_then(Value::as_str).unwrap_or("unknown");
                    bail!("ChatGPT stopped before it was done ({why}).");
                }
                "response.failed" | "error" => return Ok(Err(event)),
                _ => {}
            }
        }
    }
    Err(Unreachable::broke_off("ChatGPT").into())
}

fn output_text(response: &Value) -> String {
    let items = response["output"].as_array().cloned().unwrap_or_default();
    items
        .iter()
        .flat_map(|i| i["content"].as_array().cloned().unwrap_or_default())
        .filter_map(|c| c["text"].as_str().map(str::to_string))
        .collect()
}

/// Takes the data of the next complete server-sent event out of `pending`.
fn next_event(pending: &mut Vec<u8>) -> Option<String> {
    loop {
        let (end, skip) = (0..pending.len()).find_map(|i| match &pending[i..] {
            [b'\n', b'\n', ..] => Some((i, 2)),
            [b'\r', b'\n', b'\r', b'\n', ..] => Some((i, 4)),
            _ => None,
        })?;
        let event: Vec<u8> = pending.drain(..end + skip).take(end).collect();
        let event = String::from_utf8_lossy(&event);
        let data: Vec<&str> = event.lines().filter_map(|l| l.strip_prefix("data:")).map(|d| d.strip_prefix(' ').unwrap_or(d)).collect();
        if !data.is_empty() {
            return Some(data.join("\n"));
        }
    }
}

/// Checks signature, issuer, audience, expiry and nonce of an ID token; returns its claims.
fn check_id_token(id_token: &str, jwks: &Value, issuer: &str, client_id: &str, nonce: &str, now: u64) -> Result<Value> {
    let bad = |what: &str| anyhow!("ChatGPT’s identity could not be verified ({what}). Try again.");
    let mut parts = id_token.split('.');
    let (Some(header), Some(payload), Some(signature), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return Err(bad("format"));
    };
    let decode = |s: &str| URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).map_err(|_| bad("encoding"));
    let head: Value = serde_json::from_slice(&decode(header)?)?;
    if head["alg"] != "RS256" {
        return Err(bad("algorithm"));
    }
    let kid = head["kid"].as_str().ok_or_else(|| bad("key"))?;
    let keys = jwks["keys"].as_array().ok_or_else(|| bad("keys"))?;
    let key = keys.iter().find(|k| k["kid"] == kid && k["kty"] == "RSA").ok_or_else(|| bad("key"))?;
    let part = |name: &str| key[name].as_str().ok_or_else(|| bad("key")).and_then(decode);
    let public = RsaPublicKeyComponents { n: part("n")?, e: part("e")? };
    public
        .verify(&RSA_PKCS1_2048_8192_SHA256, format!("{header}.{payload}").as_bytes(), &decode(signature)?)
        .map_err(|_| bad("signature"))?;
    let claims: Value = serde_json::from_slice(&decode(payload)?)?;
    let audience = &claims["aud"];
    let for_us = audience == client_id || audience.as_array().is_some_and(|a| a.iter().any(|x| x == client_id));
    if claims["iss"] != issuer {
        return Err(bad("issuer"));
    }
    if !for_us {
        return Err(bad("audience"));
    }
    if claims["exp"].as_u64().unwrap_or(0) + 60 < now {
        return Err(bad("expired"));
    }
    if claims["nonce"] != nonce {
        return Err(bad("nonce"));
    }
    if claims["sub"].as_str().unwrap_or_default().is_empty() {
        return Err(bad("subject"));
    }
    Ok(claims)
}

// ---------------------------------------------------------------------------------------------
// The loopback page the browser returns to
// ---------------------------------------------------------------------------------------------

async fn wait_for_callback(listener: TcpListener, state: &str, issuer: &str) -> Result<Callback> {
    let (tx, mut rx) = mpsc::channel::<Result<Callback>>(2);
    loop {
        tokio::select! {
            // Browsers open spare connections that never send anything: each gets its own task.
            conn = listener.accept() => {
                let Ok((stream, _)) = conn else { continue };
                let (tx, state, issuer) = (tx.clone(), state.to_string(), issuer.to_string());
                tokio::spawn(async move {
                    if let Some(result) = answer(stream, &state, &issuer).await {
                        let _ = tx.send(result).await;
                    }
                });
            }
            Some(result) = rx.recv() => return result,
        }
    }
}

async fn answer(mut stream: TcpStream, state: &str, issuer: &str) -> Option<Result<Callback>> {
    let mut request = Vec::new();
    let read = async {
        let mut chunk = [0u8; 4096];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") && request.len() < 32 * 1024 {
            match stream.read(&mut chunk).await {
                Ok(n) if n > 0 => request.extend_from_slice(&chunk[..n]),
                _ => break,
            }
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(10), read).await;
    let line = String::from_utf8_lossy(&request).lines().next().unwrap_or_default().to_string();
    let result = parse_callback(&line, state, issuer);
    let (status, title, text) = match &result {
        Some(Ok(_)) => ("200 OK", "Back to OpenDictate", "ChatGPT said yes. You can close this tab."),
        Some(Err(_)) => ("200 OK", "Nothing was changed", "OpenDictate wasn’t given access. You can close this tab."),
        None => ("404 Not Found", "Nothing here", "This page only finishes a sign-in to OpenDictate."),
    };
    let page = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"color-scheme\" content=\"light dark\"><title>OpenDictate</title>\
<style>body{{font:15px/1.5 system-ui,sans-serif;margin:0;min-height:100vh;display:grid;place-content:center;padding:24px}}\
h1{{font-size:22px;font-weight:600;margin:0 0 4px}}p{{margin:0;opacity:.65}}</style><h1>{title}</h1><p>{text}</p></html>"
    );
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
    result
}

/// `None` for anything that isn't the answer to this very sign-in.
fn parse_callback(request_line: &str, state: &str, issuer: &str) -> Option<Result<Callback>> {
    let mut words = request_line.split(' ');
    let (Some("GET"), Some(target)) = (words.next(), words.next()) else { return None };
    let url = reqwest::Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if url.path() != CALLBACK {
        return None;
    }
    let get = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    if get("state").as_deref() != Some(state) || get("iss").is_some_and(|i| i != issuer) {
        return None;
    }
    if let Some(error) = get("error") {
        return Some(Err(match error.as_str() {
            "access_denied" => anyhow!("OpenDictate wasn’t given access to ChatGPT."),
            _ => anyhow!("ChatGPT couldn’t sign you in ({error})."),
        }));
    }
    let code = get("code").filter(|c| !c.is_empty())?;
    Some(Ok(Callback { code, client_id: get("client_id") }))
}

#[cfg(test)]
mod tests;
