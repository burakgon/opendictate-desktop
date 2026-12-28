//! Tauri commands exposed to the settings UI.

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    audio::{self, Recorder, Sound},
    chatgpt,
    engine::{Engine, Input, Status, Trigger},
    history::{Entry, Stats},
    hotkeys::{manager::HotkeyManager, EventTx, HotkeyStatus},
    local,
    meetings::Meetings,
    platform::{self, Environment},
    providers::{self, Endpoint, ModelInfo, ProviderInfo},
    settings::{ModelRef, ProviderConfig, Settings},
    tray,
    updates::{Update, Updates},
};

pub struct AppState {
    pub settings_path: PathBuf,
    pub hotkeys: HotkeyManager,
    pub hotkey_tx: EventTx,
    pub mic_test: Arc<Recorder>,
    /// Changes whenever a test begins or ends, so that the one before knows it is over.
    pub mic_test_turn: Arc<AtomicU64>,
    pub mic_test_lock: tokio::sync::Mutex<()>,
}

type R<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
pub fn get_settings(engine: State<'_, Arc<Engine>>) -> Settings {
    engine.settings.read().clone()
}

/// Re-applies everything that depends on settings (hotkeys, tray menu, overlay).
pub fn apply_settings(app: &AppHandle, engine: &Engine, state: &AppState) {
    let settings = engine.settings.read().clone();
    let modifier_only = state.hotkeys.apply(app, &settings, state.hotkey_tx.clone());
    *engine.modifier_only.write() = modifier_only;
    tray::refresh(app);
}

/// Changes the settings from here rather than from the window, which gets to know.
pub fn change_settings(app: &AppHandle, change: impl FnOnce(&mut Settings)) -> anyhow::Result<()> {
    let (Some(engine), Some(state)) = (app.try_state::<Arc<Engine>>(), app.try_state::<AppState>()) else { return Ok(()) };
    let settings = {
        let mut s = engine.settings.write();
        change(&mut s);
        s.clone()
    };
    let _ = app.emit("od://settings", &settings);
    settings.save(&state.settings_path)
}

#[tauri::command]
pub fn save_settings(app: AppHandle, engine: State<'_, Arc<Engine>>, state: State<'_, AppState>, mut settings: Settings) -> R<()> {
    let mut old = engine.settings.read().clone();
    settings.save(&state.settings_path).map_err(err)?;
    local::commands::settings_saved(&mut old, &mut settings);
    let hotkeys_changed = serde_json::to_string(&old.hotkeys).ok() != serde_json::to_string(&settings.hotkeys).ok()
        || old.command.enabled != settings.command.enabled;
    *engine.settings.write() = settings.clone();
    if hotkeys_changed {
        let modifier_only = state.hotkeys.apply(&app, &settings, state.hotkey_tx.clone());
        *engine.modifier_only.write() = modifier_only;
    }
    tray::refresh(&app);
    if old.general.theme != settings.general.theme || old.onboarded != settings.onboarded {
        tray::sync_theme(&app, &settings);
    }
    if settings.dictation.keep_sound_days < old.dictation.keep_sound_days {
        sweep_sounds(&app, &engine);
    }
    if settings.meetings.llm.is_nobody() && !old.meetings.llm.is_nobody() {
        if let Some(meetings) = app.try_state::<Arc<Meetings>>() {
            meetings.nobody_writes();
        }
    }
    let _ = app.emit("od://settings", &settings);
    Ok(())
}

/// Deletes the sounds of dictations that have been kept long enough.
pub fn sweep_sounds(app: &AppHandle, engine: &Engine) {
    let days = engine.settings.read().dictation.keep_sound_days;
    if engine.history.sweep(days, crate::history::now_ms()) {
        let _ = app.emit("od://history", ());
    }
}

#[tauri::command]
pub fn reset_settings(app: AppHandle, engine: State<'_, Arc<Engine>>, state: State<'_, AppState>) -> R<Settings> {
    let old = engine.settings.read().clone();
    // Keep keys, the user's name and onboarding state; reset behaviour. (Which models can be used
    // is up to the window: it knows the good ones of every provider.)
    let mut fresh = Settings { providers: old.providers, onboarded: old.onboarded, ..Settings::default() };
    fresh.meetings.my_name = old.meetings.my_name;
    fresh.save(&state.settings_path).map_err(err)?;
    *engine.settings.write() = fresh.clone();
    apply_settings(&app, &engine, &state);
    tray::sync_theme(&app, &fresh);
    let _ = app.emit("od://settings", &fresh);
    Ok(fresh)
}

#[tauri::command]
pub fn default_settings() -> Settings {
    Settings::default()
}

#[derive(Serialize)]
pub struct DefaultPrompts {
    pub polish: &'static str,
    pub selection: &'static str,
    pub generate: &'static str,
}

#[tauri::command]
pub fn default_prompts() -> DefaultPrompts {
    use crate::settings::*;
    DefaultPrompts {
        polish: DEFAULT_POLISH_PROMPT,
        selection: DEFAULT_COMMAND_PROMPT_SELECTION,
        generate: DEFAULT_COMMAND_PROMPT_GENERATE,
    }
}

#[tauri::command]
pub fn providers_info() -> Vec<ProviderInfo> {
    providers::PROVIDERS.to_vec()
}

#[tauri::command]
pub async fn list_models(engine: State<'_, Arc<Engine>>, provider: String, kind: String, own: Option<ProviderConfig>) -> R<Vec<ModelInfo>> {
    if provider == chatgpt::PROVIDER {
        return engine.llm.chatgpt.models().await.map_err(|e| format!("{e:#}"));
    }
    let ep = endpoint(&engine, &provider, own)?;
    providers::list_models(engine.http(), &ep, &kind).await.map_err(|e| format!("{e:#}"))
}

/// Tests credentials that may not be saved yet.
#[tauri::command]
pub async fn test_provider(engine: State<'_, Arc<Engine>>, provider: String, own: ProviderConfig) -> R<usize> {
    let ep = endpoint(&engine, &provider, Some(own))?;
    providers::test_provider(engine.http(), &ep).await.map_err(|e| format!("{e:#}"))
}

/// Where a provider is reached, with the key that is saved or with `own`.
fn endpoint(engine: &Engine, provider: &str, own: Option<ProviderConfig>) -> R<Endpoint> {
    let mut all = engine.settings.read().providers.clone();
    if let Some(own) = own {
        *all.get_mut(provider).ok_or("unknown provider")? = own;
    }
    Endpoint::resolve(&all, provider).map_err(err)
}

#[tauri::command]
pub async fn input_devices() -> Vec<audio::InputDevice> {
    tauri::async_runtime::spawn_blocking(audio::list_input_devices).await.unwrap_or_default()
}

#[derive(Serialize)]
pub struct SystemStatus {
    pub version: &'static str,
    pub environment: Environment,
    pub hotkeys: HotkeyStatus,
    pub injection_ok: bool,
    pub injection_error: Option<String>,
}

#[tauri::command]
pub fn system_status(engine: State<'_, Arc<Engine>>, state: State<'_, AppState>) -> SystemStatus {
    let injection_ok = engine.output.can_inject();
    SystemStatus {
        version: env!("CARGO_PKG_VERSION"),
        environment: platform::environment(),
        hotkeys: state.hotkeys.status(),
        injection_ok,
        injection_error: if injection_ok { None } else { engine.output.injection_error() },
    }
}

#[tauri::command]
pub fn reapply_hotkeys(app: AppHandle, engine: State<'_, Arc<Engine>>, state: State<'_, AppState>) -> HotkeyStatus {
    apply_settings(&app, &engine, &state);
    state.hotkeys.status()
}

#[tauri::command]
pub fn history_list(engine: State<'_, Arc<Engine>>) -> Vec<Entry> {
    engine.history.list()
}

#[tauri::command]
pub fn history_delete(engine: State<'_, Arc<Engine>>, id: u64) {
    engine.history.delete(id);
}

/// Takes back that it was deleted.
#[tauri::command]
pub fn history_restore(engine: State<'_, Arc<Engine>>, id: u64) -> R<()> {
    engine.history.restore(id).then_some(()).ok_or_else(|| "This dictation can’t be brought back any more.".into())
}

/// Deletes them for good: several, or all of them.
#[tauri::command]
pub fn history_clear(engine: State<'_, Arc<Engine>>, ids: Option<Vec<u64>>) {
    engine.history.forget(ids.as_deref());
}

/// What was said, as a WAV file.
#[tauri::command]
pub async fn history_sound(engine: State<'_, Arc<Engine>>, id: u64) -> R<tauri::ipc::Response> {
    let history = engine.history.clone();
    let wav = tauri::async_runtime::spawn_blocking(move || history.sound(id)).await.map_err(err)?.map_err(|e| format!("{e:#}"))?;
    Ok(tauri::ipc::Response::new(wav))
}

/// Has the same sound written down by another model.
#[tauri::command]
pub async fn history_again(engine: State<'_, Arc<Engine>>, id: u64, model: ModelRef) -> R<Entry> {
    let engine = engine.inner().clone();
    engine.write_again(id, model).await.map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn history_version(engine: State<'_, Arc<Engine>>, id: u64, index: usize) -> R<Entry> {
    engine.choose_version(id, index).ok_or_else(|| "This dictation is no longer there.".into())
}

/// Whether something was misheard, and not only said in another way: "Pria" and "Priya", but not "ten" and "noon".
#[tauri::command]
pub fn was_misheard(was: String, now: String) -> bool {
    crate::corrections::corrected(&was, &now).is_some()
}

/// What an app is called, and its picture.
#[tauri::command]
pub async fn app_about(ids: Vec<String>) -> Vec<crate::apps::App> {
    tauri::async_runtime::spawn_blocking(move || ids.iter().map(|id| crate::apps::about(id)).collect()).await.unwrap_or_default()
}

/// Shows a file in its folder.
#[tauri::command]
pub async fn show_file(app: AppHandle, path: String) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().reveal_item_in_dir(path).map_err(err)
}

#[tauri::command]
pub fn stats(engine: State<'_, Arc<Engine>>) -> Stats {
    engine.history.stats()
}

#[tauri::command]
pub fn last_status(window: tauri::WebviewWindow, engine: State<'_, Arc<Engine>>) -> Option<Status> {
    log::debug!("last_status requested by '{}'", window.label());
    engine.last_status()
}

#[tauri::command]
pub fn trigger(engine: State<'_, Arc<Engine>>, action: String, arg: Option<String>) -> R<()> {
    log::info!("trigger from the UI: {action}");
    let t = match action.as_str() {
        "dictate" => Trigger::ToggleDictate,
        "command" => Trigger::ToggleCommand,
        "stop" => Trigger::Stop,
        "cancel" => Trigger::Cancel,
        "retry" => Trigger::Retry,
        "action" => Trigger::QuickAction(arg.ok_or("missing action id")?),
        _ => return Err(format!("unknown action '{action}'")),
    };
    engine.send(Input::Trigger(t));
    Ok(())
}

#[tauri::command]
pub fn copy_text(engine: State<'_, Arc<Engine>>, text: String) -> R<()> {
    engine.output.set_clipboard(&text).map_err(err)
}

#[tauri::command]
pub fn play_sound(engine: State<'_, Arc<Engine>>, name: String) {
    let vol = engine.settings.read().audio.sound_volume;
    let s = match name.as_str() {
        "command" => Sound::CommandStart,
        "stop" => Sound::Stop,
        "done" => Sound::Done,
        "error" => Sound::Error,
        _ => Sound::Start,
    };
    audio::play(s, vol);
}

/// Starts/stops a microphone level test (emits `od://mic-level`, and `od://mic-test-over` when it
/// ends by itself). Async, and serialised, so that opening a slow device (or one waiting for a
/// permission prompt) never freezes the window and a stop can't overtake the start before it.
#[tauri::command]
pub async fn mic_test(app: AppHandle, engine: State<'_, Arc<Engine>>, state: State<'_, AppState>, start: bool, device: Option<String>) -> R<()> {
    let _one = state.mic_test_lock.lock().await;
    let rec = state.mic_test.clone();
    let turns = state.mic_test_turn.clone();
    let turn = turns.fetch_add(1, Ordering::Relaxed) + 1;
    // Whatever comes next: the test before it is over.
    {
        let rec = rec.clone();
        tauri::async_runtime::spawn_blocking(move || rec.cancel()).await.map_err(err)?;
    }
    if !start {
        return Ok(());
    }
    if engine.recorder().is_recording() {
        return Err("The microphone is busy with a dictation".into());
    }
    #[cfg(target_os = "macos")]
    if crate::audio::test_audio().is_none() {
        match crate::macos::permissions::microphone_status() {
            "granted" => {}
            "undetermined" => {
                // Don't open the device while macOS asks: it would only deliver silence.
                crate::macos::permissions::request_microphone();
                return Err("Allow OpenDictate to use the microphone in the dialog.".into());
            }
            _ => return Err("Microphone access is off for OpenDictate. Allow it in System Settings → Privacy & Security → Microphone.".into()),
        }
    }
    let device = device.unwrap_or_else(|| engine.settings.read().audio.input_device.clone());
    {
        let rec = rec.clone();
        tauri::async_runtime::spawn_blocking(move || rec.start(&device)).await.map_err(err)?.map_err(|e| format!("{e:#}"))?;
    }
    tauri::async_runtime::spawn(async move {
        for _ in 0..30 * 60 {
            tokio::time::sleep(Duration::from_millis(33)).await;
            if turns.load(Ordering::Relaxed) != turn {
                return;
            }
            let _ = app.emit("od://mic-level", rec.current_level());
        }
        end_mic_test(&app, Some(turn)).await;
    });
    Ok(())
}

/// Ends the microphone test that is running, or only the one with this number.
async fn end_mic_test(app: &AppHandle, only: Option<u64>) {
    let state = app.state::<AppState>();
    let _one = state.mic_test_lock.lock().await;
    let rec = state.mic_test.clone();
    if !rec.is_recording() || only.is_some_and(|turn| state.mic_test_turn.load(Ordering::Relaxed) != turn) {
        return;
    }
    state.mic_test_turn.fetch_add(1, Ordering::Relaxed);
    let _ = tauri::async_runtime::spawn_blocking(move || rec.cancel()).await;
    let _ = app.emit("od://mic-test-over", ());
}

/// The window is closed: what was going on in it doesn't go on without it.
pub fn window_closed(app: &AppHandle) {
    let (Some(engine), Some(state)) = (app.try_state::<Arc<Engine>>(), app.try_state::<AppState>()) else { return };
    if engine.paused.load(Ordering::Relaxed) {
        // A shortcut was being recorded.
        set_paused(app, &engine, &state, false);
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move { end_mic_test(&app, None).await });
}

#[tauri::command]
pub async fn fix_permissions(app: AppHandle, input_group: bool) -> R<String> {
    let msg = tauri::async_runtime::spawn_blocking(move || platform::fix_permissions(input_group))
        .await
        .map_err(err)?
        .map_err(|e| format!("{e:#}"))?;
    // uinput access may be available right away.
    if let (Some(engine), Some(state)) = (app.try_state::<Arc<Engine>>(), app.try_state::<AppState>()) {
        tokio::time::sleep(Duration::from_millis(600)).await;
        let _ = engine.output.can_inject();
        apply_settings(&app, &engine, &state);
    }
    Ok(msg)
}

#[tauri::command]
pub fn show_window(app: AppHandle) {
    tray::show_main(&app, None);
}

/// Asks the user in a dialog of the system. `yes` names what is about to happen.
#[tauri::command]
pub async fn confirm(window: tauri::WebviewWindow, title: String, text: String, yes: String) -> bool {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let (answer, answered) = tokio::sync::oneshot::channel();
    window
        .dialog()
        .message(text)
        .title(title)
        .parent(&window)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(yes, "Cancel".into()))
        .show(move |sure| {
            let _ = answer.send(sure);
        });
    answered.await.unwrap_or(false)
}

/// Quits OpenDictate: without the tray icon there is no menu to do it from.
#[tauri::command]
pub fn quit(app: AppHandle) {
    crate::meetings::commands::quit(&app);
}

/// Opens a page in the browser.
#[tauri::command]
pub async fn open_url(app: AppHandle, url: String) -> R<()> {
    if !url.starts_with("https://") {
        return Err("Only pages on the web can be opened.".into());
    }
    crate::outside::open_url(&app, &url).map_err(err)
}

// ---------------------------------------------------------------------------------------------
// ChatGPT
// ---------------------------------------------------------------------------------------------

#[tauri::command]
pub fn chatgpt_status(engine: State<'_, Arc<Engine>>) -> chatgpt::Status {
    engine.llm.chatgpt.status()
}

/// Opens the browser to sign in and waits until that is done. `account`: the ID of one that was
/// used before, "new" for a new one, or nothing for the last one.
#[tauri::command]
pub async fn chatgpt_sign_in(app: AppHandle, engine: State<'_, Arc<Engine>>, account: Option<String>) -> R<chatgpt::Status> {
    let which = match account.as_deref() {
        None => chatgpt::Which::Last,
        Some("new") => chatgpt::Which::New,
        Some(id) => chatgpt::Which::Other(id.into()),
    };
    let opener = app.clone();
    // The error would quote the address, and that says who is signing in.
    let open = move |url: &str| crate::outside::open_url(&opener, url).map_err(|_| anyhow::anyhow!("The browser could not be opened."));
    match engine.llm.chatgpt.sign_in(which, open).await {
        Ok(status) => {
            // The browser has the focus; what comes next is in the window.
            tray::show_main(&app, None);
            Ok(status)
        }
        Err(e) => Err(format!("{e:#}")),
    }
}

#[tauri::command]
pub fn chatgpt_cancel(engine: State<'_, Arc<Engine>>) {
    engine.llm.chatgpt.cancel_sign_in();
}

/// Returns whether OpenAI confirmed it; here it is forgotten in any case.
#[tauri::command]
pub async fn chatgpt_sign_out(engine: State<'_, Arc<Engine>>) -> R<bool> {
    Ok(engine.llm.chatgpt.sign_out().await)
}

#[tauri::command]
pub fn chatgpt_welcomed(engine: State<'_, Arc<Engine>>) {
    engine.llm.chatgpt.welcomed();
}

#[tauri::command]
pub fn pause_hotkeys(app: AppHandle, engine: State<'_, Arc<Engine>>, state: State<'_, AppState>, paused: bool) {
    set_paused(&app, &engine, &state, paused);
}

fn set_paused(app: &AppHandle, engine: &Arc<Engine>, state: &AppState, paused: bool) {
    engine.paused.store(paused, Ordering::Relaxed);
    crate::hotkeys::PAUSED.store(paused, Ordering::Relaxed);
    // System hotkeys would swallow the very keys the user is about to record.
    #[cfg(not(target_os = "linux"))]
    {
        if paused {
            crate::hotkeys::native_backend::unregister_all(app);
        } else {
            apply_settings(app, engine, state);
        }
    }
    #[cfg(target_os = "linux")]
    let _ = (app, state);
}

/// macOS: shows the system prompt for `accessibility` or `microphone` access.
#[tauri::command]
pub fn request_permission(kind: String) -> R<()> {
    platform::request_permission(&kind).map_err(|e| format!("{e:#}"))
}

/// macOS: opens System Settings → Privacy & Security at `accessibility`, `microphone`, ...
#[tauri::command]
pub fn open_privacy_settings(pane: String) -> R<()> {
    platform::open_privacy_settings(&pane).map_err(|e| format!("{e:#}"))
}

/// Whether OpenDictate opens when somebody logs in. The system knows that, not the settings.
#[tauri::command(async)]
pub fn at_login(app: AppHandle) -> bool {
    crate::login::is_on(&app)
}

#[tauri::command(async)]
pub fn set_at_login(app: AppHandle, on: bool) -> R<()> {
    crate::login::turn(&app, on).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn open_shortcut_settings() -> R<()> {
    platform::open_shortcut_settings().map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn update_now(updates: State<'_, Arc<Updates>>) -> Update {
    updates.now()
}

/// Looks for a newer version. What came of it is told with `od://update`, also what went wrong.
#[tauri::command]
pub async fn update_look(updates: State<'_, Arc<Updates>>) -> R<()> {
    let _ = updates.look(true, false).await;
    Ok(())
}

/// Starts again as the newest version. `page`: where the window goes on then.
#[tauri::command]
pub async fn update_go(updates: State<'_, Arc<Updates>>, page: Option<String>) -> R<()> {
    updates.go(page).await.map_err(|e| format!("{e:#}"))
}

/// Somebody has looked at what is new in this version.
#[tauri::command(async)]
pub fn update_seen(updates: State<'_, Arc<Updates>>) {
    updates.seen();
}
