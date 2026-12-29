//! OpenDictate - voice dictation and voice commands for the desktop.

mod active_app;
mod apps;
#[cfg(any(target_os = "linux", test))]
mod appimage;
mod audio;
mod chatgpt;
mod corrections;
mod commands;
mod ear;
mod engine;
mod files;
mod history;
mod hotkeys;
mod live;
mod llm;
mod local;
mod login;
#[cfg(target_os = "macos")]
mod macos;
mod media;
mod meetings;
mod notify;
mod output;
mod outside;
mod overlay;
mod platform;
mod playing;
mod providers;
#[cfg(target_os = "windows")]
mod registry;
mod settings;
#[cfg(test)]
mod testing;
mod tray;
mod updates;
mod words;

use std::sync::Arc;

use parking_lot::RwLock;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

use crate::{
    audio::Recorder,
    chatgpt::ChatGpt,
    commands::AppState,
    engine::{Engine, Input, Trigger},
    history::History,
    hotkeys::{manager::HotkeyManager, HotkeyEvent},
    llm::Llm,
    meetings::Meetings,
    settings::Settings,
    updates::Updates,
};

const USAGE: &str = "OpenDictate - dictation, voice commands and meeting notes for your desktop

Usage: opendictate [COMMAND]

Commands (sent to the running instance; it is started if needed):
  toggle | dictate     Start or stop dictation
  command              Start or stop a voice command
  stop                 Stop recording and process it
  cancel               Cancel recording / processing
  retry                Retry the last recording whose transcription failed
  action <id>          Apply a quick action to the selected text (e.g. `action fix`)
  meeting [what]       Record a meeting, or end it: start, stop, pause, resume, mute, unmute;
                       room records only the microphone
  show [page]          Open the main window (home, meetings, commands, words, settings, shortcuts,
                       accounts, about; how it is done: models, microphone, meeting-settings,
                       command-settings)
  update               Install the newest version now, and restart
  quit                 Quit OpenDictate

On macOS the same commands are available as URLs, e.g. `open opendictate://toggle`.

Options:
  --hidden             Start in the background without opening the window
  -h, --help           Show this help
  -V, --version        Show the version
";

/// Handles CLI arguments. Returns true if an action was triggered.
fn handle_args(app: &AppHandle, args: &[String]) -> bool {
    let Some(engine) = app.try_state::<Arc<Engine>>() else { return false };
    let mut it = args.iter().filter(|a| !a.starts_with("--"));
    let send = |t: Trigger| engine.send(Input::Trigger(t));
    match it.next().map(|s| s.as_str()) {
        Some("toggle") | Some("dictate") => send(Trigger::ToggleDictate),
        Some("command") => send(Trigger::ToggleCommand),
        Some("stop") => send(Trigger::Stop),
        Some("cancel") => send(Trigger::Cancel),
        Some("retry") => send(Trigger::Retry),
        Some("action") => match it.next() {
            Some(id) => send(Trigger::QuickAction(id.clone())),
            None => return false,
        },
        Some("meeting") => return meetings::commands::from_args(app, it.map(String::as_str)),
        Some("show") | Some("settings") => tray::show_main(app, it.next().map(|s| s.as_str())),
        Some("update") => updates::go(app),
        Some("quit") => meetings::commands::quit(app),
        #[cfg(target_os = "linux")]
        Some(appimage::MAKE_ROOM) => meetings::commands::make_room(app),
        _ => return false,
    }
    true
}

/// Saves what could not be saved before, because the disk was full for example.
fn settle(app: &AppHandle) {
    if let Some(m) = app.try_state::<Arc<Meetings>>() {
        m.store.settle();
    }
    if let Some(e) = app.try_state::<Arc<Engine>>() {
        e.llm.chatgpt.settle();
    }
}

/// On Windows, OpenDictate has no terminal of its own (see `main.rs`). This is for whoever starts it
/// from one and wants to read something there. Only then: closing that terminal ends OpenDictate.
#[cfg(target_os = "windows")]
fn speak_in_the_terminal() {
    use windows_sys::Win32::{
        Storage::FileSystem::{GetFileType, FILE_TYPE_DISK, FILE_TYPE_PIPE},
        System::Console::{AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE},
    };
    // What goes into a file or to another program would end up in the terminal, too.
    let kept = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| (which, unsafe { GetStdHandle(which) }));
    // Without a terminal nobody is waiting for an answer.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    for (which, to) in kept {
        if matches!(unsafe { GetFileType(to) }, FILE_TYPE_DISK | FILE_TYPE_PIPE) {
            unsafe { SetStdHandle(which, to) };
        }
    }
}

pub fn run() {
    if meetings::import::serve() {
        return;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(target_os = "windows")]
    if args.iter().any(|a| ["-h", "--help", "-V", "--version"].contains(&a.as_str())) || std::env::var_os("RUST_LOG").is_some() {
        speak_in_the_terminal();
    }
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return;
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("opendictate {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    #[cfg(all(debug_assertions, target_os = "macos"))]
    if let Some(dir) = std::env::var_os("OD_STRIPS") {
        return macos::overlay::photos::draw_every_state(dir.as_ref());
    }
    #[cfg(target_os = "linux")]
    {
        if let [ask, least, ..] = &args[..] {
            if ask == "--fits" {
                std::process::exit(if appimage::fits(least) { 0 } else { 1 });
            }
        }
        appimage::begin(&args);
    }

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("opendictate_lib=info,warn"))
        .format_timestamp_millis()
        .init();

    // What a second launch asks for (`opendictate toggle`, or just opening the app again) is done
    // on a thread of its own, in order. Not inside the plugin's handler: on Windows that is a
    // window procedure answering the other process, and a window can't be created from there -
    // which would leave no way back to the window once the tray icon is hidden.
    let (launch_tx, launch_rx) = std::sync::mpsc::channel::<(AppHandle, Vec<String>)>();
    let launches = move || {
        for (app, args) in launch_rx {
            #[cfg(target_os = "linux")]
            tray::clicked(args.iter().find_map(|a| a.strip_prefix(appimage::CLICKED)).map(String::from));
            // Started at login while it runs already: nobody asked for its window.
            if !handle_args(&app, &args) && !args.iter().any(|a| a == "--hidden") {
                tray::show_main(&app, None);
            }
        }
    };

    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(move |app, argv, _cwd| {
            let _ = launch_tx.send((app.clone(), argv.into_iter().skip(1).collect()));
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build());

    #[cfg(not(target_os = "linux"))]
    {
        builder = builder.plugin(tauri_plugin_global_shortcut::Builder::new().build());
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.plugin(tauri_plugin_autostart::Builder::new().arg("--hidden").build());
    }
    // macOS: never grab the focus at launch. A menu bar app started in the background must not
    // activate itself; macOS would otherwise honour that request the first time the overlay
    // appears and the dictated text would land in OpenDictate instead of the user's app.
    // (Opening the window still activates it explicitly.)
    #[cfg(target_os = "macos")]
    {
        builder = builder.activate_ignoring_other_apps(false);
    }

    builder = builder.setup(move |app| {
        let handle = app.handle().clone();
        platform::ensure_desktop_entry();
        #[cfg(target_os = "macos")]
        {
            // A menu bar app: the Dock icon only appears while the window is open.
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            app.set_menu(tray::app_menu(&handle)?)?;
            macos::on_main(macos::keys::watch_layout);
        }
        let config_dir = app.path().app_config_dir()?;
        let data_dir = app.path().app_data_dir()?;
        playing::unmute_after_a_crash(&data_dir);
        let settings_path = config_dir.join("settings.json");
        let settings = Settings::load(&settings_path);
        log::info!("settings: {}", settings_path.display());

        let settings = Arc::new(RwLock::new(settings));
        let history = Arc::new(History::load(data_dir.join("history.json")));
        let http = providers::client();
        let chatgpt = Arc::new(ChatGpt::load(config_dir.join("chatgpt.json"), http.clone()));
        let window = handle.clone();
        chatgpt.on_change(move |status| {
            let _ = window.emit("od://chatgpt", status);
        });
        let llm = Llm { http: http.clone(), chatgpt };
        let (engine, rx) = Engine::new(handle.clone(), settings.clone(), history, llm.clone());
        app.manage(engine.clone());
        let (updates, back) = Updates::new(&handle, data_dir.join("updates.json"), http.clone(), settings.read().onboarded);
        app.manage(updates.clone());
        let news = handle.clone();
        let meetings = Meetings::new(data_dir.join("meetings"), settings.clone(), llm, move |n| meetings::commands::on_news(&news, &n));
        app.manage(meetings.clone());
        tauri::async_runtime::spawn(engine.clone().run(rx));

        // Hotkey backends talk to the engine through this channel.
        let (hk_tx, mut hk_rx) = tokio::sync::mpsc::unbounded_channel::<HotkeyEvent>();
        {
            let tx = engine.sender();
            tauri::async_runtime::spawn(async move {
                while let Some(ev) = hk_rx.recv().await {
                    let _ = tx.send(Input::Hotkey(ev));
                }
            });
        }

        let current = settings.read().clone();
        overlay::create(&handle, current.general.overlay_position)?;
        tray::refresh(&handle);

        app.manage(AppState {
            settings_path,
            hotkeys: HotkeyManager::new(),
            hotkey_tx: hk_tx,
            mic_test: Arc::new(Recorder::new()),
            mic_test_turn: Arc::default(),
            mic_test_lock: tokio::sync::Mutex::new(()),
        });
        {
            let state = app.state::<AppState>();
            commands::apply_settings(&handle, &engine, &state);
        }
        // Everything else works without them.
        if let Err(e) = local::commands::create(&handle, &current) {
            log::error!("models can't run on this computer: {e:#}");
        }

        updates.by_itself();
        meetings.recover();
        {
            let handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut round = 0u32;
                loop {
                    // What was kept long enough goes every few hours.
                    if round % 720 == 0 {
                        commands::sweep_sounds(&handle, &handle.state::<Arc<Engine>>());
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                    settle(&handle);
                    round = round.wrapping_add(1);
                }
            });
        }
        #[cfg(not(target_os = "windows"))]
        meetings::ask::watch(&handle, back.as_ref().is_some_and(|b| b.call));

        // Never hide the first-run setup, nor what was opened while an older one ran: whoever did that knows that a
        // second time shows the window. After an update everything is as it was before, and what OpenDictate was
        // once started for has been done.
        #[cfg(target_os = "linux")]
        let again = appimage::took_over();
        #[cfg(not(target_os = "linux"))]
        let again = false;
        let hidden = current.onboarded && !again && back.as_ref().map_or_else(|| login::opened(&args) || current.general.start_hidden, |b| b.hidden);
        {
            let handle = handle.clone();
            std::thread::spawn(move || login::renew(&handle));
        }
        let acted = back.is_none() && handle_args(&handle, &args);
        if !hidden && !acted {
            tray::show_main(&handle, back.and_then(|b| b.page).as_deref());
        }
        // Whoever was quick had to wait: until now, nothing they asked for could have been done.
        std::thread::spawn(launches);
        Ok(())
    });

    let app = builder
        // The tray menu and the macOS app menu. Registered here rather than on the tray icon,
        // which is optional: the app menu has to work without it.
        .on_menu_event(|app, event| tray::on_menu(app, event.id.as_ref()))
        .on_window_event(|window, event| {
            if window.label() == tray::MAIN_WINDOW {
                #[cfg(windows)]
                if let (WindowEvent::ThemeChanged(_), Some(w)) = (event, tauri::Manager::get_webview_window(window, tray::MAIN_WINDOW)) {
                    tray::lay_ground(&w, tray::at_night(window.app_handle()));
                }
                if let WindowEvent::CloseRequested { api, .. } = event {
                    // Hide instead of destroying: WebKitGTK keeps a destroyed view's web process
                    // alive, so re-creating the window each time would leak memory. (On macOS it
                    // is released a little later, see `tray::main_window_closed`.)
                    api.prevent_close();
                    let _ = window.hide();
                    tray::main_window_closed(window.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::reset_settings,
            commands::default_settings,
            commands::default_prompts,
            commands::providers_info,
            commands::list_models,
            commands::test_provider,
            commands::input_devices,
            commands::system_status,
            commands::reapply_hotkeys,
            commands::history_list,
            commands::history_delete,
            commands::history_clear,
            commands::history_restore,
            commands::history_sound,
            commands::history_again,
            commands::history_version,
            commands::app_about,
            commands::was_misheard,
            commands::show_file,
            commands::stats,
            commands::last_status,
            overlay::cut_strip,
            commands::trigger,
            commands::copy_text,
            commands::play_sound,
            commands::mic_test,
            commands::fix_permissions,
            commands::show_window,
            commands::confirm,
            commands::quit,
            commands::open_url,
            tray::window_left,
            commands::pause_hotkeys,
            commands::open_shortcut_settings,
            commands::update_now,
            commands::update_look,
            commands::update_go,
            commands::update_seen,
            commands::request_permission,
            commands::open_privacy_settings,
            commands::at_login,
            commands::set_at_login,
            commands::chatgpt_status,
            commands::chatgpt_sign_in,
            commands::chatgpt_cancel,
            commands::chatgpt_sign_out,
            commands::chatgpt_welcomed,
            local::commands::local_models,
            local::commands::local_fetch,
            local::commands::local_stop,
            local::commands::local_forget,
            local::commands::local_delete,
            meetings::commands::meetings_list,
            meetings::commands::meetings_search,
            meetings::commands::meeting_names,
            meetings::commands::meeting_templates,
            meetings::commands::meeting_now,
            meetings::commands::meeting_start,
            meetings::commands::meeting_tell_apart,
            meetings::commands::meeting_listen_again,
            meetings::commands::meeting_stop,
            meetings::commands::meeting_pause,
            meetings::commands::meeting_mute,
            meetings::commands::meeting_discard,
            meetings::commands::meeting_get,
            meetings::commands::meeting_delete,
            meetings::commands::meetings_deleted,
            meetings::commands::meeting_restore,
            meetings::commands::meeting_forget,
            meetings::commands::meeting_line,
            meetings::commands::meeting_translate,
            meetings::commands::meetings_choose,
            meetings::commands::meetings_take,
            meetings::commands::meeting_kinds,
            meetings::commands::meetings_save_as,
            meetings::commands::meeting_rename,
            meetings::commands::meeting_notes,
            meetings::commands::meeting_action,
            meetings::commands::meeting_record,
            meetings::commands::meeting_name_speaker,
            meetings::commands::meeting_me,
            meetings::commands::meeting_reassign,
            meetings::commands::meeting_places,
            meetings::commands::meeting_replace,
            meetings::commands::meeting_summarize,
            meetings::commands::meeting_retry,
            meetings::commands::meeting_ask,
            meetings::commands::meetings_ask,
            meetings::commands::meeting_forget_answer,
            meetings::commands::meeting_copy,
            meetings::commands::meeting_delete_sound,
            meetings::commands::meeting_sound_path,
            meetings::commands::meeting_sound,
            meetings::commands::meeting_hearing,
            meetings::commands::pick_folder,
        ])
        .build(tauri::generate_context!())
        .expect("error while building OpenDictate");

    app.run(|app, event| match event {
        RunEvent::ExitRequested { api, code, .. } => {
            if code.is_none() {
                api.prevent_exit();
            }
        }
        RunEvent::Exit => {
            if let Some(e) = app.try_state::<Arc<Engine>>() {
                e.close();
            }
            if let Some(m) = app.try_state::<Arc<Meetings>>() {
                m.close();
            }
            settle(app);
            #[cfg(target_os = "macos")]
            if let Some(updates) = app.try_state::<Arc<Updates>>() {
                updates.at_the_end();
            }
            // After an update, it is started again.
            #[cfg(target_os = "linux")]
            outside::leave();
        }
        // Clicking the Dock icon or opening the app again from Finder / Spotlight.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => tray::show_main(app, None),
        // opendictate://toggle, opendictate://action/fix, opendictate://show/settings, ...
        #[cfg(target_os = "macos")]
        RunEvent::Opened { urls } => {
            for url in urls.iter().filter(|u| u.scheme() == "opendictate") {
                let mut args: Vec<String> = url.host_str().map(|h| vec![h.to_string()]).unwrap_or_default();
                args.extend(url.path_segments().into_iter().flatten().filter(|s| !s.is_empty()).map(str::to_string));
                log::info!("url: {url}");
                if !handle_args(app, &args) {
                    tray::show_main(app, None);
                }
            }
        }
        _ => {
            let _ = app;
        }
    });
}
