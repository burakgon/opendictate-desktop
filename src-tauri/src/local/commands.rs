//! What the window can ask of the models on this computer, and what it hears about them.

use std::{path::PathBuf, sync::Arc};

use tauri::{AppHandle, Emitter, Manager};

use super::{catalogue::Model, engine::Engine, local, Local, News, Overview, Task, LOCAL, PROVIDER};
use crate::{
    commands::change_settings,
    settings::{ModelRef, Settings},
};

type R<T> = Result<T, String>;

/// Has to be called before anything else in here. `settings` say which models are needed.
pub fn create(app: &AppHandle, settings: &Settings) -> anyhow::Result<()> {
    let (dir, program) = (app.path().app_local_data_dir()?.join("models"), program()?);
    let (quick, patient) = (Engine::new(program.clone(), vec![], false), Engine::new(program, vec![], true));
    let news = app.clone();
    let tell = move |n| match n {
        News::Changed => changed(&news),
        News::Ready(model, tasks) => use_for(&news, model, &tasks),
    };
    let local = Local::new(dir, crate::providers::client(), quick, patient, tell);
    if LOCAL.set(local.clone()).is_ok() {
        local.resume(settings);
    }
    Ok(())
}

/// The program that runs models is installed next to this one.
fn program() -> std::io::Result<PathBuf> {
    let name = format!("opendictate-engine{}", std::env::consts::EXE_SUFFIX);
    Ok(std::env::current_exe()?.with_file_name(name))
}

fn changed(app: &AppHandle) {
    if let Ok(local) = local() {
        let _ = app.emit("od://local", local.overview());
    }
}

/// Changes over to a model that has just arrived.
fn use_for(app: &AppHandle, model: &Model, tasks: &[Task]) {
    if !tasks.is_empty() {
        let chosen = ModelRef::new(PROVIDER, model.id);
        log::info!("{} is used for {tasks:?} from now on", model.id);
        let saved = change_settings(app, |s| tasks.iter().for_each(|t| *t.of(s) = chosen.clone()));
        if let Err(e) = saved {
            log::error!("the settings could not be saved: {e:#}");
        }
        // The window may have changes of its own that aren't saved yet, and has to add this one.
        let _ = app.emit("od://chosen", (tasks, &chosen));
    }
    changed(app);
}

#[tauri::command]
pub async fn local_models() -> R<Overview> {
    let local = local().map_err(|e| e.to_string())?;
    let looking = local.clone();
    tauri::async_runtime::spawn(async move { looking.look().await });
    Ok(local.overview())
}

/// Downloads a model and has it used for `tasks` once it is here.
#[tauri::command]
pub async fn local_fetch(id: String, tasks: Vec<Task>) -> R<()> {
    local().and_then(|l: &Arc<Local>| l.fetch(&id, &tasks)).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn local_stop(id: String) -> R<()> {
    local().map(|l| l.stop(&id)).map_err(|e| format!("{e:#}"))
}

/// What does this now is what the user wants: a model on its way here isn't to take over.
#[tauri::command]
pub async fn local_forget(task: Task) -> R<()> {
    local().map(|l| l.forget(task)).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn local_delete(id: String) -> R<()> {
    local().map_err(|e| format!("{e:#}"))?.delete(&id).await.map_err(|e| format!("{e:#}"))
}

/// The user has saved the settings: whoever chose something else no longer waits for a model.
pub fn settings_saved(old: &mut Settings, new: &mut Settings) {
    for task in [Task::Dictation, Task::Meetings] {
        if task.of(old) != task.of(new) {
            if let Ok(local) = local() {
                local.forget(task);
            }
        }
    }
}
