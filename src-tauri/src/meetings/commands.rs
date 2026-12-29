//! Meetings and the rest of the app: what the window can ask for, and what is said when nobody is
//! looking at it.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

use super::{
    across, export, import,
    store::{Hit, Kind, Trouble},
    summary::{Summary, Template},
    trouble, Brief, Gone, How, Meetings, News, Now, View, Why,
};
use crate::{
    engine::{Act, Engine, Notice},
    tray,
};

type Shared<'a> = State<'a, Arc<Meetings>>;
type R<T> = Result<T, Trouble>;

fn say(e: impl Into<anyhow::Error>) -> Trouble {
    trouble(&e.into())
}

fn problem(text: &str, fix: Option<&str>) -> Trouble {
    Trouble { text: text.into(), fix: fix.map(Into::into), ..Default::default() }
}

// ---------------------------------------------------------------------------------------------
// Telling the user
// ---------------------------------------------------------------------------------------------

/// The window is open and in front: it shows everything itself.
fn watched(app: &AppHandle) -> bool {
    app.get_webview_window(tray::MAIN_WINDOW).is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
}

pub fn on_news(app: &AppHandle, news: &News) {
    let (Some(meetings), Some(engine)) = (app.try_state::<Arc<Meetings>>(), app.try_state::<Arc<Engine>>()) else { return };
    if !matches!(news, News::Changed(_)) {
        let now = meetings.now();
        let _ = app.emit("od://recording", &now);
        tray::set_meeting(app, now.as_ref());
    }
    let id = match news {
        News::Tick | News::Switched => return,
        News::Changed(id) | News::Started(id) | News::Stopped(id, _) | News::Heard(id) | News::Written(id) | News::Stuck(id) => id,
    };
    let _ = app.emit("od://meeting", id);
    let quiet = watched(app);
    let meeting = meetings.store.get(id).ok();
    let (minutes, nobody) = {
        let m = &engine.settings.read().meetings;
        (m.quiet_minutes, m.llm.is_nobody())
    };
    let notice = match news {
        News::Started(id) => Notice {
            text: "Recording".into(),
            detail: Some("Let everyone know.".into()),
            recording: true,
            act: Some(Act::Show(format!("meeting/{id}"))),
            ..Default::default()
        },
        News::Stopped(_, Why::Asked) => Notice { text: "Meeting recorded".into(), detail: Some(if nobody { "It is written down in a moment." } else { "The summary follows in a moment." }.into()), ..Default::default() },
        News::Heard(id) => Notice { text: "The meeting is written down".into(), act: Some(Act::Show(format!("meeting/{id}"))), ..Default::default() },
        News::Stopped(_, Why::Quiet) => {
            Notice { text: "Meeting recorded".into(), detail: Some(format!("Nobody has spoken for {minutes} minutes.")), ..Default::default() }
        }
        News::Stopped(_, Why::TooLong) => Notice { text: "Meeting recorded".into(), detail: Some("It ran for eight hours.".into()), ..Default::default() },
        News::Stopped(_, Why::Broken) => Notice { text: "The recording had to end".into(), detail: Some("Is the disk full?".into()), error: true, ..Default::default() },
        News::Written(id) => Notice {
            text: "The summary is ready".into(),
            detail: meeting.map(|m| m.title).filter(|t| !t.is_empty()),
            act: Some(Act::Show(format!("meeting/{id}"))),
            ..Default::default()
        },
        News::Stuck(_) => {
            let Some(t) = meeting.and_then(|m| m.trouble) else { return };
            Notice { text: "The meeting needs you".into(), detail: Some(t.text), error: true, act: Some(Act::Show(format!("meeting/{id}"))), ..Default::default() }
        }
        _ => return,
    };
    if !quiet {
        engine.notify(notice);
    }
}

// ---------------------------------------------------------------------------------------------
// Starting and stopping, from wherever
// ---------------------------------------------------------------------------------------------

/// macOS asks the user once for each of these, and wants to be waited for. Returns why only the
/// microphone can be recorded, if that is so.
#[cfg(target_os = "macos")]
async fn ask_permission(kind: Kind) -> R<Option<Trouble>> {
    use crate::macos::{permissions, system_audio};
    use std::time::Duration;

    const MIC: &str = "OpenDictate may not use the microphone. Allow it in System Settings → Privacy & Security → Microphone.";
    const SYSTEM: &str = "Only your microphone is recorded, not the others in the call. Allow it in System Settings → Privacy & Security → Screen & System Audio Recording.";
    let deaf = |text: &str, fix: Option<&str>| Ok(Some(Trouble { text: text.into(), fix: fix.map(Into::into), ..Default::default() }));
    if crate::audio::test_audio().is_none() {
        if permissions::microphone_status() == "undetermined" {
            permissions::request_microphone();
            for _ in 0..600 {
                tokio::time::sleep(Duration::from_millis(200)).await;
                if permissions::microphone_status() != "undetermined" {
                    break;
                }
            }
        }
        if permissions::microphone_status() != "granted" {
            return Err(problem(MIC, Some("microphone")));
        }
    }
    if kind == Kind::Computer && !super::capture::replaying(super::capture::Track::System) {
        match system_audio::permission() {
            "unsupported" => return deaf("Only your microphone is recorded, not the others in the call. That needs macOS 14.4 or later.", None),
            "undetermined" => {
                let (answered, answer) = tokio::sync::oneshot::channel();
                let answered = parking_lot::Mutex::new(Some(answered));
                system_audio::request_permission(move |granted| {
                    if let Some(a) = answered.lock().take() {
                        let _ = a.send(granted);
                    }
                });
                if !answer.await.unwrap_or(false) {
                    return deaf(SYSTEM, Some("system_audio"));
                }
            }
            "denied" => return deaf(SYSTEM, Some("system_audio")),
            _ => {}
        }
    }
    Ok(None)
}

/// Records whatever can be heard: whether it is a call or a meeting around a table shows by itself.
pub async fn start(app: &AppHandle, kind: Kind) -> R<String> {
    #[cfg(target_os = "macos")]
    let deaf = ask_permission(kind).await?;
    #[cfg(target_os = "linux")]
    let deaf = (kind == Kind::Computer && !super::capture::can_monitor() && !super::capture::replaying(super::capture::Track::System))
        .then(|| Trouble { text: "Only your microphone is recorded, not the others in the call. That needs parec, from the package pulseaudio-utils or libpulse.".into(), ..Default::default() });
    #[cfg(target_os = "windows")]
    let deaf = None;
    let meetings = app.state::<Arc<Meetings>>().inner().clone();
    meetings.start(if deaf.is_some() { Kind::Room } else { kind }, deaf).await.map_err(say)
}

/// For the shortcut, the menu and the command line: there is no window to show an error in.
pub fn toggle(app: &AppHandle, kind: Kind) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let meetings = app.state::<Arc<Meetings>>().inner().clone();
        if meetings.recording() {
            meetings.stop().await;
            return;
        }
        if let Err(t) = start(&app, kind).await {
            log::error!("the meeting is not being recorded: {}", t.text);
            app.state::<Arc<Engine>>().notify(Notice { text: "The meeting isn’t being recorded".into(), detail: Some(t.text), error: true, ..Default::default() });
        }
    });
}

/// `opendictate meeting …`
pub fn from_args<'a>(app: &AppHandle, mut args: impl Iterator<Item = &'a str>) -> bool {
    let meetings = app.state::<Arc<Meetings>>().inner().clone();
    let action = args.next().unwrap_or("toggle");
    // Only the microphone, for whoever wants it like that.
    let kind = |word: Option<&str>| if word == Some("room") { Kind::Room } else { Kind::Computer };
    match action {
        "toggle" => toggle(app, kind(args.next())),
        "computer" | "call" | "room" if !meetings.recording() => toggle(app, kind(Some(action))),
        "start" if !meetings.recording() => toggle(app, kind(args.next())),
        "stop" if meetings.recording() => toggle(app, Kind::default()),
        "pause" => meetings.pause(true),
        "resume" => meetings.pause(false),
        "mute" => meetings.mute(true),
        "unmute" => meetings.mute(false),
        "start" | "stop" | "computer" | "call" | "room" => {}
        _ => return false,
    }
    true
}

fn end(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tray::have_it_saved(&app).await;
        app.exit(0);
    });
}

/// Somebody has opened a newer version, which waits for this one to end. Unless it is needed: then they go on with it.
#[cfg(target_os = "linux")]
pub fn make_room(app: &AppHandle) {
    let (engine, meetings) = (app.state::<Arc<Engine>>(), app.state::<Arc<Meetings>>());
    if engine.busy() || engine.owes_words() || meetings.recording() || meetings.answering() {
        return tray::show_main(app, None);
    }
    end(app.clone());
}

/// Quits, unless a meeting is being recorded and the user would rather go on with it.
pub fn quit(app: &AppHandle) {
    let recording = app.try_state::<Arc<Meetings>>().is_some_and(|m| m.recording());
    if !recording {
        return end(app.clone());
    }
    let handle = app.clone();
    app.dialog()
        .message("What has been recorded so far is kept, and its summary is written when OpenDictate runs again.")
        .title("A meeting is being recorded")
        .buttons(MessageDialogButtons::OkCancelCustom("Quit".into(), "Go On Recording".into()))
        .show(move |quit| {
            if quit {
                end(handle);
            }
        });
}

// ---------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------

#[tauri::command]
pub fn meetings_list(meetings: Shared) -> Vec<Brief> {
    meetings.list()
}

#[tauri::command]
pub async fn meetings_search(meetings: Shared<'_>, query: String) -> R<Vec<Hit>> {
    let m = meetings.inner().clone();
    tauri::async_runtime::spawn_blocking(move || m.store.search(&query)).await.map_err(say)
}

#[tauri::command]
pub fn meeting_names(meetings: Shared) -> Vec<String> {
    meetings.store.names()
}

#[tauri::command]
pub fn meeting_templates(meetings: Shared) -> Vec<Template> {
    meetings.templates()
}

#[tauri::command]
pub fn meeting_now(meetings: Shared) -> Option<Now> {
    meetings.now()
}

#[tauri::command]
pub async fn meeting_start(app: AppHandle) -> R<String> {
    start(&app, Kind::default()).await
}

/// Others sit with the user in this call.
#[tauri::command]
pub fn meeting_tell_apart(meetings: Shared, id: String) -> R<()> {
    meetings.tell_apart(&id).map_err(say)
}

#[tauri::command]
pub fn meeting_listen_again(meetings: Shared, id: String) -> R<()> {
    meetings.listen_again(&id).map_err(say)
}

#[tauri::command]
pub async fn meeting_stop(meetings: Shared<'_>) -> R<Option<String>> {
    Ok(meetings.stop().await)
}

#[tauri::command]
pub fn meeting_pause(meetings: Shared, paused: bool) {
    meetings.pause(paused);
}

#[tauri::command]
pub fn meeting_mute(meetings: Shared, muted: bool) {
    meetings.mute(muted);
}

#[tauri::command]
pub async fn meeting_discard(meetings: Shared<'_>) -> R<()> {
    meetings.discard().await;
    Ok(())
}

#[tauri::command]
pub fn meeting_get(meetings: Shared, id: String) -> R<View> {
    meetings.view(&id).map_err(say)
}

#[tauri::command]
pub async fn meeting_delete(meetings: Shared<'_>, id: String) -> R<()> {
    meetings.delete(&id).await.map_err(say)
}

/// Those that were deleted and can still be brought back.
#[tauri::command]
pub fn meetings_deleted(meetings: Shared) -> Vec<Gone> {
    meetings.deleted()
}

#[tauri::command]
pub fn meeting_restore(meetings: Shared, id: String) -> R<()> {
    meetings.restore(&id).map_err(say)
}

/// Deletes one of them for good, or all.
#[tauri::command]
pub async fn meeting_forget(meetings: Shared<'_>, id: Option<String>) -> R<()> {
    let m = meetings.inner().clone();
    tauri::async_runtime::spawn_blocking(move || m.forget(id.as_deref())).await.map_err(say)?.map_err(say)
}

/// What a line of the transcript says.
#[tauri::command]
pub fn meeting_line(meetings: Shared, id: String, line: usize, text: String) -> R<()> {
    meetings.set_line(&id, line, &text).map_err(say)
}

/// Every line in another language.
#[tauri::command]
pub async fn meeting_translate(meetings: Shared<'_>, id: String, language: String) -> R<Vec<String>> {
    meetings.translate(&id, &language).await.map_err(say)
}

#[tauri::command]
pub fn meeting_rename(meetings: Shared, id: String, title: String) -> R<()> {
    meetings.rename(&id, &title).map_err(say)
}

#[tauri::command]
pub fn meeting_notes(meetings: Shared, id: String, notes: String) -> R<()> {
    meetings.set_notes(&id, notes).map_err(say)
}

#[tauri::command]
pub fn meeting_action(meetings: Shared, id: String, index: usize, done: bool) -> R<()> {
    meetings.set_done(&id, index, done).map_err(say)
}

#[tauri::command]
pub fn meeting_record(meetings: Shared, id: String, summary: Summary) -> R<()> {
    meetings.set_summary(&id, summary).map_err(say)
}

#[tauri::command]
pub fn meeting_name_speaker(meetings: Shared, id: String, speaker: u32, name: String) -> R<()> {
    meetings.name_speaker(&id, speaker, &name).map_err(say)
}

#[tauri::command]
pub fn meeting_me(meetings: Shared, id: String, speaker: u32) -> R<()> {
    meetings.this_is_me(&id, speaker).map_err(say)
}

/// Lines `from..to` were said by `speaker`, or by someone new.
#[tauri::command]
pub fn meeting_reassign(meetings: Shared, id: String, from: usize, to: usize, speaker: Option<u32>) -> R<()> {
    meetings.reassign(&id, from..to, speaker).map_err(say)
}

#[tauri::command]
pub fn meeting_places(meetings: Shared, id: String, word: String) -> R<usize> {
    meetings.places(&id, &word).map_err(say)
}

#[tauri::command]
pub fn meeting_replace(meetings: Shared, id: String, from: String, to: String) -> R<usize> {
    meetings.replace(&id, &from, &to).map_err(say)
}

#[tauri::command]
pub fn meeting_summarize(meetings: Shared, id: String, template: Option<String>, wishes: Option<String>) -> R<()> {
    meetings.summarize(&id, template, wishes).map_err(say)
}

#[tauri::command]
pub fn meeting_retry(meetings: Shared, id: String) -> R<()> {
    meetings.retry(&id).map_err(say)
}

#[tauri::command]
pub async fn meeting_ask(meetings: Shared<'_>, id: String, question: String) -> R<String> {
    meetings.ask(&id, &question).await.map_err(say)
}

/// A question about all of them. `before`: earlier questions and answers.
#[tauri::command]
pub async fn meetings_ask(meetings: Shared<'_>, question: String, before: Vec<(String, String)>) -> R<across::Answer> {
    meetings.ask_across(&question, &before).await.map_err(say)
}

#[tauri::command]
pub fn meeting_forget_answer(meetings: Shared, id: String, index: usize) -> R<()> {
    meetings.forget_answer(&id, index).map_err(say)
}

/// `record`, `transcript`, or both and the notes as `everything`.
#[tauri::command]
pub fn meeting_copy(engine: State<'_, Arc<Engine>>, meetings: Shared, id: String, what: String) -> R<()> {
    let done = match what.as_str() {
        "transcript" => meetings.spoken(&id).and_then(|t| engine.output.set_clipboard(&t)),
        what => meetings.documents(&id, what == "everything").and_then(|(markdown, html)| engine.output.set_clipboard_rich(&markdown, &html)),
    };
    done.map_err(say)
}

/// The kinds of sound files this computer can write.
#[tauri::command]
pub fn meeting_kinds() -> Vec<&'static str> {
    export::sounds().into_iter().map(export::End::ext).collect()
}

/// Asks where to save one or more meetings, and does. Returns the path of the first file and how many there are, or
/// nothing if the user thought better of it.
#[tauri::command]
pub async fn meetings_save_as(app: AppHandle, meetings: Shared<'_>, ids: Vec<String>, how: How) -> R<Option<(String, usize)>> {
    let (chosen, choice) = tokio::sync::oneshot::channel();
    let one = match &ids[..] {
        [] => return Ok(None),
        [id] => {
            let end = how.end.ext();
            let name = meetings.file_name(id, how.end).map_err(say)?;
            app.dialog().file().set_file_name(name).add_filter(end.to_uppercase(), &[end]).save_file(move |p| drop(chosen.send(p)));
            Some(id.clone())
        }
        _ => {
            app.dialog().file().pick_folder(move |p| drop(chosen.send(p)));
            None
        }
    };
    let Some(path) = choice.await.ok().flatten() else { return Ok(None) };
    let path = path.into_path().map_err(say)?;
    let m = meetings.inner().clone();
    let done = tauri::async_runtime::spawn_blocking(move || match one {
        Some(id) => m.save_as(&id, &how, &path).map(|()| vec![path]),
        None => m.save_all(&ids, &how, &path),
    });
    let paths = done.await.map_err(say)?.map_err(say)?;
    Ok(paths.first().map(|p| (p.display().to_string(), paths.len())))
}

#[tauri::command]
pub fn meeting_delete_sound(meetings: Shared, id: String) -> R<()> {
    meetings.delete_sound(&id).map_err(say)
}

/// Where the sound is, for players that can read a file.
#[tauri::command]
pub fn meeting_sound_path(meetings: Shared, id: String) -> R<Option<String>> {
    meetings.store.get(&id).map_err(say)?;
    Ok(meetings.store.sound(&id).map(|p| p.display().to_string()))
}

/// The sound itself, for the others.
#[tauri::command]
pub async fn meeting_sound(meetings: Shared<'_>, id: String) -> R<tauri::ipc::Response> {
    meetings.store.get(&id).map_err(say)?;
    let path = meetings.store.sound(&id).ok_or_else(|| problem("The sound of this meeting was deleted.", None))?;
    let bytes = tauri::async_runtime::spawn_blocking(move || std::fs::read(path)).await.map_err(say)?.map_err(say)?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Asks for recordings on this computer.
#[tauri::command]
pub async fn meetings_choose(app: AppHandle) -> R<Vec<String>> {
    let (chosen, choice) = tokio::sync::oneshot::channel();
    app.dialog().file().add_filter("Recordings", import::EXTENSIONS).pick_files(move |p| drop(chosen.send(p)));
    let paths = choice.await.ok().flatten().unwrap_or_default();
    paths.into_iter().map(|p| Ok(p.into_path().map_err(say)?.display().to_string())).collect()
}

/// Writes down recordings that were made with something else. Returns the ids of the new meetings.
#[tauri::command]
pub async fn meetings_take(meetings: Shared<'_>, paths: Vec<PathBuf>) -> R<Vec<String>> {
    let m = meetings.inner().clone();
    let fits = |p: &PathBuf| p.is_file() && p.extension().is_some_and(|e| import::EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)));
    let paths: Vec<PathBuf> = paths.into_iter().filter(fits).collect();
    if paths.is_empty() {
        return Err(problem("OpenDictate can’t read this. Save it as M4A, MP3 or WAV first.", None));
    }
    tauri::async_runtime::spawn_blocking(move || m.take(paths)).await.map_err(say)?.map_err(say)
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle, start: String) -> R<Option<String>> {
    let (chosen, choice) = tokio::sync::oneshot::channel();
    let mut dialog = app.dialog().file();
    if Path::new(&start).is_dir() {
        dialog = dialog.set_directory(start);
    }
    dialog.pick_folder(move |p| drop(chosen.send(p)));
    let Some(path) = choice.await.ok().flatten() else { return Ok(None) };
    Ok(Some(path.into_path().map_err(say)?.display().to_string()))
}

/// What recording a call needs on this computer, for the settings.
#[derive(Serialize)]
pub struct Hearing {
    /// `granted`, `denied`, `undetermined` or `unsupported`.
    system: &'static str,
}

#[tauri::command]
pub fn meeting_hearing() -> Hearing {
    #[cfg(target_os = "macos")]
    let system = crate::macos::system_audio::permission();
    #[cfg(target_os = "linux")]
    let system = if super::capture::can_monitor() { "granted" } else { "unsupported" };
    #[cfg(target_os = "windows")]
    let system = "granted";
    Hearing { system }
}
