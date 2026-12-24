//! Signs in to, and asks, a stand-in for OpenAI's servers.

use std::{collections::HashMap, sync::Arc};

use futures_util::FutureExt;
use ring::signature::{KeyPair, RsaKeyPair, RSA_PKCS1_SHA256};

use super::*;
use crate::providers::{msg, Schema};

/// Made for these tests; it protects nothing.
const KEY: &str = "MIIEvAIBADANBgkqhkiG9w0BAQEFAASCBKYwggSiAgEAAoIBAQDIQkT/CyWvRBKKhfqjehURIo/6ebX/OAZ8DKdwFR0bq9KzT1Nkvrp6Py3YCJfh2pUMJi2GFYPxyw+lGTFFDIHNRNbm+fpHsGjOMQp/2MrruJL0ys7vgTNPjXbubZdsRm9c/1wGGVG3t8qLkpUqc6SBX3u4yOJqyRKUJkHg28dSEGHSOSYS7498bvya1U9FSrPYvPa1F87DlC85YTjPu55+rmP/o2putyNGUKlEX9mywUSWTrDctYbFCqaU8TciNeZRofXMfTD5pfbwrwlr2gsN7vg9IOA0P9yEXj2CUpPdGYGbK0miv03lr8u3bL95H0dozKP2dQ9IFW422COmiNmjAgMBAAECggEASId35cdrxqao8HLF7B9zMdmKu/UI7X6lGpiarAV5nWQF09uPIJXThCMNv4idObeo89V/92gjeZdJ+0m8hn2ZJXchPlabRwulachpPRSPqgAXeYFaoXPx2YYq5P/cL+LywoPaGHtjFV8DhLl6PP3VPuYOMUbQekyI5g9VHNN8xUN1dNwJB7eiCEal8t+tFW4MdZatyTJIc6/E8QVwHeuMiE/MAE11F04EDqsOUyVyHDHWuCfliFBehFFCWHtDmwTOVzOgqf2ZB+yW8gKTDJ5fNARyzBJeO0nIiNK1Jnh0krZb3fiCi8dnvMX2twlgyyBz654TUygaCibFHRj9HVHJwQKBgQDt0lsDXt1z70L7fuI9gIV7+wuJ11X9qJgt6LwdfwCMRHoMZEP/79h+QeIelgJOcw4n4pohZwD2psqG4iSqNv8NFzXNqxX2iq27Lx+wIXh8/NQ19dOvJ4sf9oFuk87H50HE6rvdlHGsMjiH23dkw5SpeEhnOAb3Uupl8W6/09biHwKBgQDXkOR0+fPNucXHXqvjCOZUjw5QpznRYtrzwpkv/Kbw4XWci6dRP++xOAnL1//I1jhM/6YXAdnDZ9oQ7OSURXYUM8HsRrIs09wIAHGG2zvlA4TQE/56J/iZftB95lgEyUoTnX3/jXZnwq0naxmYRCckwUxsh/LpmYcEbtkD+0J//QKBgFEda1+F7sCJPe5rw5y4hk7YPIJCSRkgdO9Lr0XcOIKfJIWveSYFV3EQ5aALCDRbt9tQxcNYz5JRJ0jEPz8zTODZJsfEb9RMTp9GnmdDs0XmMjdJZm8abLB1MoZVsbSrItqYOYWFCRRzeKaV624Z6022MfPKv02CIWKt61lQVr1/AoGAP0xAiUjMGmCufriB6Iy4daP8JBq2k5FfkaxWpwydSKYrjuhDHUyU6Yj293BZn3On3JRFBQR6GTLpiYbGJ/OtlIkOLH8l2pvrRD49F8hQchLycNcuJliOWyQtvIpi1iT1J4Vbdirn1dgIWEbOoTOB+vz3n/bbkVSPnPGfr9eb01ECgYA2DzbnIMhrYyaK8LbyalH2HbKxO5RSHSzr1TU9oXkNXB+fQ7l7IxZywzPf6PWjRXzaOze7nf8zKqJ4wz1qKKtF8s0QUvporHiSaEiEa1V/MXnjF5QACpmVICP/RU3D0C5A34wx++BW6ZMDjPXM01gvQjtBX0KlklSFFyzBPV7n2g==";

fn key() -> RsaKeyPair {
    let der = base64::engine::general_purpose::STANDARD.decode(KEY).unwrap();
    RsaKeyPair::from_pkcs8(&der).unwrap()
}

fn jwks() -> Value {
    let public = RsaPublicKeyComponents::<Vec<u8>>::from(key().public_key());
    let encode = |bytes: &[u8]| URL_SAFE_NO_PAD.encode(bytes);
    json!({ "keys": [
        { "kty": "RSA", "kid": "other", "n": "AQAB", "e": "AQAB" },
        { "kty": "RSA", "kid": "k1", "alg": "RS256", "n": encode(&public.n), "e": encode(&public.e) },
    ]})
}

fn id_token(claims: &Value) -> String {
    let part = |v: &Value| URL_SAFE_NO_PAD.encode(v.to_string());
    let signed = format!("{}.{}", part(&json!({ "alg": "RS256", "kid": "k1", "typ": "JWT" })), part(claims));
    let key = key();
    let mut signature = vec![0; key.public().modulus_len()];
    key.sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), signed.as_bytes(), &mut signature).unwrap();
    format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature))
}

/// What the stand-in remembers and how it is told to behave.
#[derive(Default)]
struct World {
    issuer: String,
    nonce: String,
    challenge: String,
    scope: String,
    /// Give no refresh token, as without `offline_access`.
    brief: bool,
    refreshes: usize,
    revoked: usize,
    asked: Vec<Value>,
    /// Answers for `/responses`, first one first: status and body.
    answers: Vec<(u16, String)>,
    refresh_error: Option<&'static str>,
    /// Happens while the browser's answer is traded for tokens.
    meanwhile: Option<Box<dyn FnOnce() + Send>>,
}

type Shared = Arc<Mutex<World>>;

async fn serve() -> (String, Shared) {
    let world: Shared = Arc::new(Mutex::new(World { scope: SCOPES.into(), ..Default::default() }));
    let shared = world.clone();
    let base = crate::testing::serve(move |head, body| route(&shared, head, &String::from_utf8_lossy(body))).await;
    world.lock().issuer.clone_from(&base);
    (base, world)
}

fn route(world: &Shared, head: &str, body: &str) -> (u16, &'static str, String) {
    let mut w = world.lock();
    let target = head.split(' ').nth(1).unwrap_or_default();
    let bearer = head.lines().find_map(|l| l.strip_prefix("authorization: Bearer ")).unwrap_or_default().to_string();
    let form: HashMap<String, String> =
        reqwest::Url::parse(&format!("http://x/?{body}")).map(|u| u.query_pairs().into_owned().collect()).unwrap_or_default();
    let json = |v: Value| (200, "application/json", v.to_string());
    match target {
        "/.well-known/jwks.json" => json(jwks()),
        "/api/accounts/oauth/token" => match form["grant_type"].as_str() {
            "authorization_code" => {
                assert_eq!(form["code"], "the-code");
                assert_eq!(challenge(&form["code_verifier"]), w.challenge);
                let claims = json!({ "iss": w.issuer, "aud": form["client_id"], "sub": "user-1", "email": "me@example.com", "nonce": w.nonce, "exp": files::now_secs() + 600 });
                w.refreshes = 0;
                if let Some(f) = w.meanwhile.take() {
                    f();
                }
                let refresh = (!w.brief).then_some("refresh-0");
                json(json!({ "access_token": "access-0", "refresh_token": refresh, "id_token": id_token(&claims), "expires_in": 3600, "scope": w.scope }))
            }
            _ => {
                if let Some(code) = w.refresh_error {
                    return (400, "application/json", json!({ "error": code }).to_string());
                }
                assert_eq!(form["refresh_token"], format!("refresh-{}", w.refreshes), "each refresh token works once");
                w.refreshes += 1;
                json(json!({ "access_token": format!("access-{}", w.refreshes), "refresh_token": format!("refresh-{}", w.refreshes), "expires_in": 3600 }))
            }
        },
        "/api/accounts/oauth/revoke" => {
            w.revoked += 1;
            (200, "text/plain", String::new())
        }
        "/v1/models" => json(json!({ "models": [
            { "slug": "gpt-6.2-sol", "display_name": "GPT-6.2 Sol", "visibility": "list", "supported_reasoning_levels": [{ "effort": "low" }, { "effort": "medium" }] },
            { "slug": "secret", "display_name": "Secret", "visibility": "hide" },
        ]})),
        "/v1/responses" => {
            let mut asked: Value = serde_json::from_str(body).unwrap();
            asked["bearer"] = json!(bearer);
            w.asked.push(asked);
            let (status, answer) = if w.answers.is_empty() { (200, spoken(&["Mer", "haba"])) } else { w.answers.remove(0) };
            (status, if status == 200 { "text/event-stream" } else { "application/json" }, answer)
        }
        _ => (404, "text/plain", String::new()),
    }
}

fn spoken(parts: &[&str]) -> String {
    let mut out = String::from("event: response.created\ndata: {\"type\":\"response.created\"}\n\n");
    for p in parts {
        out += &format!("event: x\ndata: {}\n\n", json!({ "type": "response.output_text.delta", "delta": p }));
    }
    out + "data: {\"type\":\"response.completed\",\"response\":{}}\n\n"
}

fn account(base: &str) -> (Arc<ChatGpt>, PathBuf) {
    let path = std::env::temp_dir().join(format!("od-chatgpt-{}-{}.json", std::process::id(), token()));
    (Arc::new(ChatGpt::with_servers(path.clone(), crate::providers::client(), base, &format!("{base}/v1"))), path)
}

/// Plays the browser: agrees to everything and goes back to the app.
fn browser(world: &Shared, answer: &'static str) -> impl FnOnce(&str) -> Result<()> {
    let world = world.clone();
    move |url| {
        let url = reqwest::Url::parse(url)?;
        let q: HashMap<String, String> = url.query_pairs().into_owned().collect();
        {
            let mut w = world.lock();
            w.nonce = q["nonce"].clone();
            w.challenge = q["code_challenge"].clone();
        }
        let back = format!("{}?state={}&{}", q["redirect_uri"], q["state"], answer);
        let wrong = format!("{}?state=guess&code=stolen&client_id=x", q["redirect_uri"]);
        tokio::spawn(async move {
            let http = reqwest::Client::new();
            // Someone else's answer changes nothing.
            assert_eq!(http.get(wrong).send().await.unwrap().status().as_u16(), 404);
            let page = http.get(back).send().await.unwrap().text().await.unwrap();
            assert!(page.contains("close this tab"));
        });
        Ok(())
    }
}

const YES: &str = "code=the-code&client_id=oaiapp_1";

fn options(reasoning: Reasoning) -> ChatOptions {
    ChatOptions { temperature: Some(0.2), reasoning, schema: None, timeout: Duration::from_secs(5) }
}

#[tokio::test]
async fn signs_in_asks_and_signs_out() {
    let (base, world) = serve().await;
    let (chatgpt, path) = account(&base);
    assert_eq!(chatgpt.status().access, Access::SignedOut);

    let status = chatgpt.sign_in(Which::Last, browser(&world, YES)).await.unwrap();
    assert_eq!(status.access, Access::Ready);
    assert_eq!(status.email.as_deref(), Some("me@example.com"));
    assert!(!status.signing_in);

    let models = chatgpt.models().await.unwrap();
    assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["gpt-6.2-sol"]);

    let answer = chatgpt.chat("gpt-6.2-sol", &[msg("system", "Be brief"), msg("user", "Hi")], &options(Reasoning::Off)).await.unwrap();
    assert_eq!(answer, "Merhaba");
    {
        let asked = &world.lock().asked[0];
        assert_eq!(asked["instructions"], "Be brief");
        assert_eq!(asked["input"], json!([{ "role": "user", "content": "Hi" }]));
        assert_eq!(asked["reasoning"]["effort"], "low", "the least this model accepts");
        assert_eq!((&asked["store"], &asked["stream"]), (&json!(false), &json!(true)));
        assert!(asked.get("temperature").is_none());
        assert_eq!(asked["bearer"], "access-0");
    }

    // A restart keeps the account.
    let again = ChatGpt::with_servers(path.clone(), crate::providers::client(), &base, &format!("{base}/v1"));
    assert_eq!(again.status().access, Access::Ready);

    assert!(chatgpt.sign_out().await);
    assert_eq!(world.lock().revoked, 1);
    let status = chatgpt.status();
    assert!(status.access == Access::SignedOut && status.known);
    let error = chatgpt.chat("gpt-6.2-sol", &[msg("user", "Hi")], &options(Reasoning::Off)).await.unwrap_err();
    assert!(matches!(error.downcast_ref(), Some(Problem::SignedOut)));
    assert!(!std::fs::read_to_string(&path).unwrap().contains("access-0"));
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn returns_to_the_registered_client() {
    let (base, world) = serve().await;
    let (chatgpt, path) = account(&base);
    chatgpt.sign_in(Which::Last, browser(&world, YES)).await.unwrap();
    chatgpt.sign_out().await;
    let look = |known: bool| {
        let next = browser(&world, YES);
        move |url: &str| {
            let q: HashMap<String, String> = reqwest::Url::parse(url)?.query_pairs().into_owned().collect();
            assert_eq!(q["client_id"], if known { "oaiapp_1" } else { NEW_CLIENT });
            assert_eq!(q.contains_key("agent_name_hint"), !known);
            assert!(q["ext_agent_host_id"].starts_with("urn:uuid:"));
            next(url)
        }
    };
    assert_eq!(chatgpt.sign_in(Which::Last, look(true)).await.unwrap().access, Access::Ready);
    // An answer for another registration is refused.
    let error = chatgpt.sign_in(Which::Last, browser(&world, "code=the-code&client_id=oaiapp_2")).await.unwrap_err();
    assert!(error.to_string().contains("different registration"));
    assert_eq!(chatgpt.status().access, Access::Ready, "the working sign-in is kept");
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn refusing_leaves_things_as_they_were() {
    let (base, world) = serve().await;
    let (chatgpt, path) = account(&base);
    let error = chatgpt.sign_in(Which::Last, browser(&world, "error=access_denied")).await.unwrap_err();
    assert!(error.to_string().contains("wasn't given access"));
    assert_eq!(chatgpt.status().access, Access::SignedOut);
    // Signed in, but without leave to use the plan.
    world.lock().scope = "openid email".into();
    world.lock().brief = true;
    assert_eq!(chatgpt.sign_in(Which::Last, browser(&world, YES)).await.unwrap().access, Access::PlanOff);
    let error = chatgpt.chat("m", &[msg("user", "Hi")], &options(Reasoning::Default)).await.unwrap_err();
    assert!(matches!(error.downcast_ref(), Some(Problem::PlanOff)));
    // Asking for it again has to bring up the question, or nothing would ever change.
    world.lock().scope = SCOPES.into();
    world.lock().brief = false;
    let next = browser(&world, YES);
    let look = move |url: &str| {
        assert!(url.contains("prompt=consent"));
        next(url)
    };
    assert_eq!(chatgpt.sign_in(Which::Last, look).await.unwrap().access, Access::Ready);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn keeps_the_registration_of_every_account() {
    let (base, world) = serve().await;
    let (chatgpt, path) = account(&base);
    chatgpt.sign_in(Which::Last, browser(&world, YES)).await.unwrap();
    let status = chatgpt.sign_in(Which::New, browser(&world, "code=the-code&client_id=oaiapp_2")).await.unwrap();
    let first = Known { id: "oaiapp_1".into(), email: "me@example.com".into() };
    assert_eq!((status.access, &status.others), (Access::Ready, &vec![first]));
    let ids = || {
        let store = chatgpt.store.lock();
        (store.account.as_ref().unwrap().client_id.clone(), store.others.iter().map(|a| a.client_id.clone()).collect::<Vec<_>>())
    };
    assert_eq!(ids(), ("oaiapp_2".into(), vec!["oaiapp_1".into()]));
    assert!(chatgpt.store.lock().others[0].refresh_token.is_empty(), "one session at a time");
    // Back to the first one, without registering again.
    let next = browser(&world, YES);
    let look = move |url: &str| {
        assert!(url.contains("client_id=oaiapp_1") && !url.contains(NEW_CLIENT) && !url.contains("prompt="));
        next(url)
    };
    chatgpt.sign_in(Which::Other("oaiapp_1".into()), look).await.unwrap();
    assert_eq!(ids(), ("oaiapp_1".into(), vec!["oaiapp_2".into()]));
    while world.lock().revoked < 2 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn a_new_sign_in_replaces_the_one_before() {
    let (base, world) = serve().await;
    let (chatgpt, path) = account(&base);
    let first = tokio::spawn({
        let chatgpt = chatgpt.clone();
        async move { chatgpt.sign_in(Which::Last, |_| Ok(())).await }
    });
    while !chatgpt.status().signing_in {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    chatgpt.sign_in(Which::Last, browser(&world, YES)).await.unwrap();
    assert!(first.await.unwrap().unwrap_err().to_string().contains("cancelled"));
    assert!(!chatgpt.status().signing_in);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn cancelled_is_cancelled() {
    let (base, world) = serve().await;
    let (chatgpt, path) = account(&base);
    let cancel = || {
        let chatgpt = chatgpt.clone();
        Some(Box::new(move || chatgpt.cancel_sign_in()) as Box<dyn FnOnce() + Send>)
    };
    let revoked = |times: usize| {
        let world = world.clone();
        async move {
            while world.lock().revoked < times {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
    };
    // Before the browser is there.
    let early = chatgpt.clone();
    let asked = chatgpt.sign_in(Which::Last, move |_| {
        early.cancel_sign_in();
        Ok(())
    });
    let error = tokio::time::timeout(Duration::from_secs(5), asked).await.unwrap().unwrap_err();
    assert!(error.to_string().contains("cancelled"));
    // When the user has agreed, but there is no session yet: the tokens are given back.
    world.lock().meanwhile = cancel();
    let error = chatgpt.sign_in(Which::Last, browser(&world, YES)).await.unwrap_err();
    assert!(error.to_string().contains("cancelled") && !chatgpt.status().signing_in);
    tokio::time::timeout(Duration::from_secs(5), revoked(1)).await.unwrap();
    assert_eq!(chatgpt.status().access, Access::SignedOut);
    assert!(!std::fs::read_to_string(&path).unwrap().contains("refresh-0"));
    // Someone else's tokens are given back, too, and those of a session in use are left alone.
    chatgpt.sign_in(Which::Last, browser(&world, YES)).await.unwrap();
    world.lock().meanwhile = cancel();
    chatgpt.sign_in(Which::Last, browser(&world, YES)).await.unwrap_err();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!((chatgpt.status().access, world.lock().revoked), (Access::Ready, 1));
    assert_eq!(chatgpt.access_token(None).await.unwrap(), "access-0");
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn says_when_the_session_is_not_saved() {
    let (base, world) = serve().await;
    let (chatgpt, path) = account(&base);
    let told: Arc<Mutex<Vec<bool>>> = Arc::default();
    let heard = told.clone();
    chatgpt.on_change(move |s| heard.lock().push(s.unsaved));
    // As on a full disk: nothing new can be written.
    let mut blocked = path.clone().into_os_string();
    blocked.push(".tmp");
    std::fs::create_dir(&blocked).unwrap();
    assert!(chatgpt.sign_in(Which::Last, browser(&world, YES)).await.unwrap().unsaved);
    chatgpt.settle();
    assert!(chatgpt.status().unsaved && told.lock().last() == Some(&true) && !path.exists());
    std::fs::remove_dir(&blocked).unwrap();
    chatgpt.settle();
    assert!(!chatgpt.status().unsaved && told.lock().last() == Some(&false));
    let saved = || std::fs::read_to_string(&path).unwrap_or_default();
    assert!(saved().contains("refresh-0"));
    // A new token that can't be saved.
    std::fs::create_dir(&blocked).unwrap();
    chatgpt.store.lock().account.as_mut().unwrap().expires_at = 0;
    assert_eq!(chatgpt.access_token(None).await.unwrap(), "access-1");
    assert!(told.lock().last() == Some(&true) && saved().contains("refresh-0"));
    // Signing out leaves nothing behind, even then.
    chatgpt.sign_out().await;
    assert!(!path.exists() && chatgpt.status().unsaved);
    std::fs::remove_dir(&blocked).unwrap();
    chatgpt.settle();
    assert!(saved().contains("oaiapp_1") && !saved().contains("refresh-") && !chatgpt.status().unsaved);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn renews_tokens_once() {
    let (base, world) = serve().await;
    let (chatgpt, path) = account(&base);
    chatgpt.sign_in(Which::Last, browser(&world, YES)).await.unwrap();
    chatgpt.store.lock().account.as_mut().unwrap().expires_at = 0;
    let ask = || chatgpt.access_token(None);
    let (a, b, c) = tokio::join!(ask(), ask(), ask());
    assert_eq!([a.unwrap(), b.unwrap(), c.unwrap()], ["access-1", "access-1", "access-1"]);
    assert_eq!(world.lock().refreshes, 1);
    // A token the server no longer takes is renewed too.
    world.lock().answers = vec![(401, json!({ "error": { "code": "subscription_sharing_invalid_user" } }).to_string())];
    assert_eq!(chatgpt.chat("gpt-6.2-sol", &[msg("user", "Hi")], &options(Reasoning::Default)).await.unwrap(), "Merhaba");
    assert_eq!(world.lock().asked.last().unwrap()["bearer"], "access-2");
    // When the session is over, the user has to sign in again.
    chatgpt.store.lock().account.as_mut().unwrap().expires_at = 0;
    world.lock().refresh_error = Some("refresh_token_reused");
    assert!(matches!(chatgpt.access_token(None).await.unwrap_err().downcast_ref(), Some(Problem::SignedOut)));
    assert_eq!(chatgpt.status().access, Access::SignedOut);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn keeps_new_tokens_nobody_waits_for() {
    let (base, world) = serve().await;
    let (chatgpt, path) = account(&base);
    chatgpt.sign_in(Which::Last, browser(&world, YES)).await.unwrap();
    chatgpt.store.lock().account.as_mut().unwrap().expires_at = 0;
    // The user presses Esc as soon as the request is under way.
    assert!(chatgpt.access_token(None).now_or_never().is_none());
    let kept = async {
        while chatgpt.store.lock().account.as_ref().unwrap().refresh_token != "refresh-1" {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), kept).await.unwrap();
    assert_eq!(chatgpt.access_token(None).await.unwrap(), "access-1");
    // The end of an old session is not the end of a new one.
    assert!(!chatgpt.forget("refresh-0"));
    assert_eq!(chatgpt.status().access, Access::Ready);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn says_when_the_plan_stops_working() {
    let (base, world) = serve().await;
    let (chatgpt, path) = account(&base);
    let told: Arc<Mutex<Vec<Access>>> = Arc::default();
    let heard = told.clone();
    chatgpt.on_change(move |s| heard.lock().push(s.access));
    chatgpt.sign_in(Which::Last, browser(&world, YES)).await.unwrap();
    assert_eq!(told.lock().last(), Some(&Access::Ready));
    let ask = |answers: Vec<(u16, &str)>| {
        world.lock().answers = answers.into_iter().map(|(status, code)| (status, json!({ "error": { "code": code } }).to_string())).collect();
        let chatgpt = chatgpt.clone();
        async move { chatgpt.chat("gpt-6.2-sol", &[msg("user", "Hi")], &options(Reasoning::Default)).await }
    };
    // Refused with a new token as well.
    ask(vec![(401, "x"), (401, "x")]).await.unwrap_err();
    assert_eq!((chatgpt.status().access, told.lock().last().copied()), (Access::SignedOut, Some(Access::SignedOut)));
    // It was only for a moment.
    ask(vec![]).await.unwrap();
    assert_eq!(told.lock().last(), Some(&Access::Ready));
    ask(vec![(403, "chatpass_v2_scope_not_authorized")]).await.unwrap_err();
    assert_eq!(told.lock().last(), Some(&Access::PlanOff));
    assert!(!chatgpt.used_up());
    ask(vec![(429, "subscription_sharing_usage_limit_exceeded")]).await.unwrap_err();
    assert!(chatgpt.used_up());
    ask(vec![]).await.unwrap();
    assert!(!chatgpt.used_up());
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn explains_what_went_wrong() {
    let (base, world) = serve().await;
    let (chatgpt, path) = account(&base);
    chatgpt.sign_in(Which::Last, browser(&world, YES)).await.unwrap();
    let ask = |answers: Vec<(u16, String)>, options: ChatOptions| {
        world.lock().answers = answers;
        world.lock().asked.clear();
        let chatgpt = chatgpt.clone();
        async move { chatgpt.chat("gpt-6.2-sol", &[msg("user", "Hi")], &options).await }
    };
    let coded = |code: &str| json!({ "error": { "code": code, "message": "No." } }).to_string();
    let error = ask(vec![(429, coded("subscription_sharing_usage_limit_exceeded"))], options(Reasoning::Off)).await.unwrap_err();
    assert!(matches!(error.downcast_ref(), Some(Problem::UsageLimit)));
    assert_eq!(world.lock().asked.len(), 1, "waiting doesn't help");
    // The same, told in the middle of the stream.
    let event = json!({ "type": "response.failed", "response": { "error": { "code": "subscription_sharing_usage_limit_exceeded", "message": "No." } } });
    let error = ask(vec![(200, format!("data: {event}\n\n"))], options(Reasoning::Off)).await.unwrap_err();
    assert!(matches!(error.downcast_ref(), Some(Problem::UsageLimit)));
    // Busy: ask again.
    assert_eq!(ask(vec![(503, coded("subscription_sharing_usage_unavailable"))], options(Reasoning::Off)).await.unwrap(), "Merhaba");
    // Cut off: not half an answer.
    let error = ask(vec![(200, "data: {\"type\":\"response.output_text.delta\",\"delta\":\"Mer\"}\n\n".into())], options(Reasoning::Off)).await.unwrap_err();
    assert!(error.to_string().contains("broke off"));
    // Options a model doesn't know are left out.
    let schema = Schema { name: "x", schema: json!({ "type": "object" }) };
    let refused = |param: &str| (400, json!({ "error": { "code": "subscription_sharing_unsupported_capability", "param": param } }).to_string());
    let with_schema = ChatOptions { schema: Some(schema), ..options(Reasoning::Medium) };
    assert_eq!(ask(vec![refused("reasoning.effort"), refused("text.format")], with_schema).await.unwrap(), "Merhaba");
    {
        let asked = &world.lock().asked;
        assert_eq!(asked[0]["text"]["format"]["type"], "json_schema");
        assert_eq!(asked[0]["reasoning"]["effort"], "medium");
        assert!(asked[2].get("reasoning").is_none() && asked[2].get("text").is_none());
    }
    let _ = std::fs::remove_file(path);
}

#[test]
fn checks_identities() {
    let good = json!({ "iss": ISSUER, "aud": ["a", "b"], "sub": "s", "nonce": "n", "exp": 1000 });
    let check = |claims: &Value, now: u64| check_id_token(&id_token(claims), &jwks(), ISSUER, "b", "n", now);
    assert_eq!(check(&good, 900).unwrap()["sub"], "s");
    assert!(check(&good, 2000).is_err());
    for (field, value) in [("iss", json!("https://evil")), ("aud", json!("c")), ("nonce", json!("m")), ("sub", json!(""))] {
        let mut bad = good.clone();
        bad[field] = value;
        assert!(check(&bad, 900).is_err(), "{field}");
    }
    let token = id_token(&good);
    let mut parts: Vec<&str> = token.split('.').collect();
    let other = URL_SAFE_NO_PAD.encode(json!({ "iss": ISSUER, "aud": "b", "sub": "someone else", "nonce": "n", "exp": 1000 }).to_string());
    parts[1] = &other;
    assert!(check_id_token(&parts.join("."), &jwks(), ISSUER, "b", "n", 900).is_err());
    assert!(check_id_token("a.b", &jwks(), ISSUER, "b", "n", 900).is_err());
}

#[test]
fn splits_events() {
    let mut pending = b"event: a\ndata: 1\n\n: ping\n\ndata: 2\r\ndata: 3\r\n\r\ndata: hal".to_vec();
    assert_eq!(next_event(&mut pending).as_deref(), Some("1"));
    assert_eq!(next_event(&mut pending).as_deref(), Some("2\n3"));
    assert_eq!(next_event(&mut pending), None);
    pending.extend(b"f\n\n");
    assert_eq!(next_event(&mut pending).as_deref(), Some("half"));
}
