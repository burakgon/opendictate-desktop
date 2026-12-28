//! The icon in the tray (on a Mac: in the menu bar) with its menu, the main window, and the macOS app menu.

mod moon;
#[cfg(target_os = "linux")]
#[path = "tray/linux.rs"]
mod place;
#[cfg(not(target_os = "linux"))]
#[path = "tray/native.rs"]
mod place;

use std::time::Duration;

use parking_lot::Mutex;

use tauri::{AppHandle, Emitter, Manager};
#[cfg(target_os = "macos")]
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    Wry,
};
use tokio::sync::Notify;

use crate::{
    engine::{Input, Trigger},
    meetings::{self, store::Kind, Meetings, Now},
    settings::Settings,
    updates::{Step, Updates, Way},
};

pub const MAIN_WINDOW: &str = "main";

/// What is going on, as far as the icon and its menu tell it.
#[derive(Clone, Copy, PartialEq)]
struct Doing {
    listening: bool,
    /// Listening, or busy with what was heard.
    busy: bool,
    meeting: Option<Recorded>,
}

#[derive(Clone, Copy, PartialEq)]
struct Recorded {
    paused: bool,
    muted: bool,
    minutes: u32,
}

static DOING: Mutex<Doing> = Mutex::new(Doing { listening: false, busy: false, meeting: None });

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Look {
    Rests,
    /// A microphone is on.
    Listens,
    Paused,
}

/// Something in the menu.
#[derive(Clone, PartialEq, Debug)]
enum Entry {
    /// What it is called in here, and what it says.
    Item(String, String),
    More(String, Vec<Entry>),
    Line,
}

/// The icon and all that belongs to it.
#[derive(Clone, PartialEq, Debug)]
struct Shown {
    look: Look,
    says: String,
    /// Next to the icon, where there is room for that.
    beside: Option<String>,
    menu: Vec<Entry>,
}

/// What is to be seen, or nothing. The icon can be turned off, but nobody is recorded without a sign of it.
fn shown(app: &AppHandle) -> Option<Shown> {
    let engine = app.try_state::<std::sync::Arc<crate::engine::Engine>>()?;
    let settings = engine.settings.read().clone();
    let doing = *DOING.lock();
    if !settings.general.show_tray_icon && doing.meeting.is_none() {
        return None;
    }
    let (says, beside) = match doing.meeting {
        Some(m) if m.paused => ("The recording is paused".into(), Some("Paused".into())),
        Some(m) => (format!("Recording a meeting, {} min", m.minutes), Some(format!("{} min", m.minutes))),
        None if doing.listening => ("Listening".into(), None),
        None => (String::new(), None),
    };
    let look = match doing.meeting {
        Some(m) if m.paused && !doing.listening => Look::Paused,
        None if !doing.listening => Look::Rests,
        _ => Look::Listens,
    };
    let update = app.try_state::<std::sync::Arc<Updates>>().map(|u| u.now());
    // What is on its way comes by itself, and is only told when it is here.
    let update = update.filter(|u| matches!(u.step, Step::Found | Step::Ready)).and_then(|u| Some((u.way, u.version?)));
    Some(Shown { look, says, beside, menu: menu(&settings, doing, engine.can_retry(), update) })
}

fn menu(settings: &Settings, doing: Doing, retry: bool, update: Option<(Way, String)>) -> Vec<Entry> {
    let item = |id: &str, says: &str| Entry::Item(id.into(), says.into());
    let mut menu = Vec::new();
    match update {
        Some((Way::Itself, version)) => menu.extend([item("update:go", &format!("Restart to Update to {version}")), Entry::Line]),
        Some((_, version)) => menu.extend([item("nav:about", &format!("OpenDictate {version}…")), Entry::Line]),
        None => {}
    }
    if let Some(m) = doing.meeting {
        menu.extend([
            item("meeting:stop", "Stop Recording"),
            if m.paused { item("meeting:resume", "Continue Recording") } else { item("meeting:pause", "Pause Recording") },
            if m.muted { item("meeting:unmute", "Turn My Microphone On") } else { item("meeting:mute", "Turn My Microphone Off") },
            Entry::Line,
        ]);
    }
    if doing.busy {
        if doing.listening {
            menu.push(item("stop", "Finish Speaking"));
        }
        menu.push(item("cancel", "Cancel"));
    } else {
        menu.push(item("dictate", "Start Dictating"));
        if settings.command.enabled {
            menu.push(item("command", "Speak a Command"));
        }
        if retry {
            menu.push(item("retry", "Retry Last Dictation"));
        }
        let actions = &settings.command.quick_actions;
        if !actions.is_empty() {
            menu.push(Entry::More("Apply to Selection".into(), actions.iter().map(|a| item(&format!("action:{}", a.id), &a.name)).collect()));
        }
    }
    menu.push(Entry::Line);
    if doing.meeting.is_none() {
        menu.extend([item("meeting:record", "Record Meeting"), Entry::Line]);
    }
    menu.extend([item("open", "Open OpenDictate"), item("settings", "Settings…"), Entry::Line, item("quit", "Quit OpenDictate")]);
    menu
}

/// Brings the icon and its menu up to date. Called whenever something may have changed; most of the time nothing has.
pub fn refresh(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || place::show(&handle, shown(&handle)));
}

/// Takes the icon away before the process ends. Nothing else would, until the mouse is moved over the place where it was.
#[cfg(target_os = "windows")]
pub fn put_away(app: &AppHandle) {
    let (done, gone) = std::sync::mpsc::channel();
    let handle = app.clone();
    let hide = move || {
        place::show(&handle, None);
        let _ = done.send(());
    };
    if app.run_on_main_thread(hide).is_ok() {
        let _ = gone.recv_timeout(Duration::from_secs(2));
    }
}

/// OpenDictate begins to listen, or is done with it.
pub fn set_dictation(app: &AppHandle, listening: bool, busy: bool) {
    {
        let mut doing = DOING.lock();
        (doing.listening, doing.busy) = (listening, busy);
    }
    refresh(app);
}

/// Keeps up with the recording. Called many times a second; hardly ever does anything.
pub fn set_meeting(app: &AppHandle, now: Option<&Now>) {
    let new = now.map(|n| Recorded { paused: n.paused, muted: n.muted, minutes: (n.secs / 60.0) as u32 });
    if std::mem::replace(&mut DOING.lock().meeting, new) != new {
        refresh(app);
    }
}

/// The menu bar of the app while its window is open (macOS).
#[cfg(target_os = "macos")]
pub fn app_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let sep = || PredefinedMenuItem::separator(app);
    let app_menu = Submenu::with_items(
        app,
        "OpenDictate",
        true,
        &[
            &MenuItem::with_id(app, "nav:about", "About OpenDictate", true, None::<&str>)?,
            &MenuItem::with_id(app, "nav:update", "Check for Updates…", true, None::<&str>)?,
            &sep()?,
            &MenuItem::with_id(app, "settings", "Settings…", true, Some("CmdOrCtrl+,"))?,
            &sep()?,
            &PredefinedMenuItem::services(app, None)?,
            &sep()?,
            &PredefinedMenuItem::hide(app, Some("Hide OpenDictate"))?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &sep()?,
            &MenuItem::with_id(app, "quit", "Quit OpenDictate", true, Some("CmdOrCtrl+Q"))?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &sep()?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let meeting = Submenu::with_items(
        app,
        "Meeting",
        true,
        &[
            // Through the window, which then shows the meeting, or what is in the way of it.
            &MenuItem::with_id(app, "nav:record", "Record Meeting", true, Some("CmdOrCtrl+R"))?,
            &MenuItem::with_id(app, "nav:record-stop", "Stop Recording", true, Some("CmdOrCtrl+."))?,
            &sep()?,
            &MenuItem::with_id(app, "nav:import", "Import Recordings…", true, Some("CmdOrCtrl+O"))?,
        ],
    )?;
    let view = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &MenuItem::with_id(app, "nav:home", "Home", true, Some("CmdOrCtrl+1"))?,
            &MenuItem::with_id(app, "nav:meetings", "Meetings", true, Some("CmdOrCtrl+2"))?,
            &MenuItem::with_id(app, "nav:commands", "Commands", true, Some("CmdOrCtrl+3"))?,
            &MenuItem::with_id(app, "nav:words", "Words", true, Some("CmdOrCtrl+4"))?,
            &sep()?,
            &MenuItem::with_id(app, "nav:search", "Search…", true, Some("CmdOrCtrl+K"))?,
            &MenuItem::with_id(app, "nav:find", "Find on This Page…", true, Some("CmdOrCtrl+F"))?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &sep()?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;
    let help = Submenu::with_items(
        app,
        "Help",
        true,
        &[
            &MenuItem::with_id(app, "help", "OpenDictate Help", true, None::<&str>)?,
            &MenuItem::with_id(app, "issue", "Report an Issue…", true, None::<&str>)?,
        ],
    )?;
    Menu::with_items(app, &[&app_menu, &edit, &meeting, &view, &window, &help])
}

/// Handles menu items from the tray menu and the macOS app menu.
pub fn on_menu(app: &AppHandle, id: &str) {
    let send = |t: Trigger| {
        if let Some(engine) = app.try_state::<std::sync::Arc<crate::engine::Engine>>() {
            engine.send(Input::Trigger(t));
        }
    };
    log::info!("menu: {id}");
    match id {
        "dictate" => send(Trigger::ToggleDictate),
        "stop" => send(Trigger::Stop),
        "command" => send(Trigger::ToggleCommand),
        "cancel" => send(Trigger::Cancel),
        "retry" => send(Trigger::Retry),
        "open" => show_main(app, None),
        "settings" => show_main(app, Some("settings")),
        "quit" => meetings::commands::quit(app),
        id if id.starts_with("meeting:") => {
            let Some(m) = app.try_state::<std::sync::Arc<Meetings>>() else { return };
            match (&id["meeting:".len()..], m.recording()) {
                ("record", false) | ("stop", true) => meetings::commands::toggle(app, Kind::default()),
                ("pause", _) => m.pause(true),
                ("resume", _) => m.pause(false),
                ("mute", _) => m.mute(true),
                ("unmute", _) => m.mute(false),
                _ => {}
            }
        }
        "update:go" => crate::updates::go(app),
        "help" => open_url(app, "https://github.com/burakgon/opendictate-desktop#readme"),
        "issue" => open_url(app, "https://github.com/burakgon/opendictate-desktop/issues/new/choose"),
        id if id.starts_with("nav:") => show_main(app, Some(&id[4..])),
        id if id.starts_with("action:") => send(Trigger::QuickAction(id["action:".len()..].to_string())),
        _ => {}
    }
}

fn open_url(app: &AppHandle, url: &str) {
    if let Err(e) = crate::outside::open_url(app, url) {
        log::warn!("the browser can't be opened: {e:#}");
    }
}

/// The first start is dark, whatever the theme is.
pub fn at_night(app: &AppHandle) -> bool {
    app.try_state::<std::sync::Arc<crate::engine::Engine>>().is_some_and(|e| !e.settings.read().onboarded)
}

/// The theme the user chose for the window, or none to follow the system. On Linux the page does this
/// alone, because there the way back to the system's theme is lost.
#[cfg(any(target_os = "macos", windows))]
fn theme(settings: &Settings) -> Option<tauri::Theme> {
    match settings.general.theme.as_str() {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    }
}

pub fn sync_theme(app: &AppHandle, settings: &Settings) {
    #[cfg(any(target_os = "macos", windows))]
    if let Some(w) = app.get_webview_window(MAIN_WINDOW) {
        let _ = w.set_theme(theme(settings));
        lay_ground(&w, !settings.onboarded);
    }
    #[cfg(target_os = "linux")]
    let _ = (app, settings);
}

/// Gives the window the ground of its page, `--night` in src/styles/colours.css: it is seen until the page
/// is there, and beside it while the window grows. `night`: see `at_night`.
#[cfg(any(target_os = "macos", windows))]
pub fn lay_ground(window: &tauri::WebviewWindow, night: bool) {
    #[cfg(target_os = "macos")]
    let _ = window.with_webview(move |v| crate::macos::window::lay_ground(v.inner(), night));
    #[cfg(windows)]
    {
        let grey = if !night && matches!(window.theme(), Ok(tauri::Theme::Light)) { 222 } else { 12 };
        let _ = window.set_background_color(Some(tauri::window::Color(grey, grey, grey, 255)));
    }
}

/// What the desktop hands out to whoever the user has just clicked on. On Wayland, nobody comes to the front without it.
#[cfg(target_os = "linux")]
static TOKEN: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);

#[cfg(target_os = "linux")]
pub fn clicked(token: Option<String>) {
    *TOKEN.lock() = token.map(|t| (t, std::time::Instant::now()));
}

/// Has the window that is shown next come to the front, if the user asked for it. On the main thread.
#[cfg(target_os = "linux")]
fn come_forward() -> bool {
    use gtk::glib::{translate::ToGlibPtr, ObjectType};
    let Some((token, at)) = TOKEN.lock().take() else { return false };
    if at.elapsed() > Duration::from_secs(5) || !crate::platform::on_wayland() {
        return false;
    }
    let Some(display) = gtk::gdk::Display::default() else { return false };
    // SAFETY: on Wayland the display is one of this kind, and the text is copied.
    unsafe { gdk_wayland_sys::gdk_wayland_display_set_startup_notification_id(display.as_ptr().cast(), token.to_glib_none().0) };
    true
}

/// Shows the main window, creating it on first use: when OpenDictate starts hidden in the tray
/// (e.g. at login) no web view is loaded until the window is actually opened.
pub fn show_main(app: &AppHandle, route: Option<&str>) {
    // A window means a Dock icon and a menu bar; without one OpenDictate lives in the menu bar only.
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);

    #[cfg(target_os = "linux")]
    if !gtk::is_initialized_main_thread() {
        let (handle, route) = (app.clone(), route.map(str::to_string));
        let _ = app.run_on_main_thread(move || show_main(&handle, route.as_deref()));
        return;
    }
    #[cfg(target_os = "linux")]
    let may_come_forward = come_forward();
    #[cfg(not(target_os = "linux"))]
    let may_come_forward = false;
    if let Some(w) = app.get_webview_window(MAIN_WINDOW) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if let Some(r) = route {
            let _ = w.emit("od://navigate", r);
        }
        return;
    }
    let url = match route {
        Some(r) => format!("index.html#{r}"),
        None => "index.html".to_string(),
    };
    let builder = tauri::WebviewWindowBuilder::new(app, MAIN_WINDOW, tauri::WebviewUrl::App(url.into()))
        .title("OpenDictate")
        .inner_size(1180.0, 760.0)
        .min_inner_size(780.0, 540.0)
        // Many a screen is smaller than that, with large text chosen for example.
        .prevent_overflow_with_margin(tauri::LogicalSize::new(24.0, 24.0))
        .center()
        .resizable(true)
        .initialization_script(format!("window.odClock = \"{}\";", crate::platform::clock()))
        // On Windows it is shown as soon as it has its ground.
        .visible(!cfg!(windows) && !may_come_forward);
    #[cfg(any(target_os = "macos", windows))]
    let builder = builder.theme(app.try_state::<std::sync::Arc<crate::engine::Engine>>().and_then(|e| theme(&e.settings.read())));
    // How the page looks until it has read the settings, where the window doesn't tell it that.
    let night = at_night(app);
    let look = match app.try_state::<std::sync::Arc<crate::engine::Engine>>() {
        _ if night => "dark".to_string(),
        Some(e) if cfg!(target_os = "linux") => e.settings.read().general.theme.clone(),
        _ => String::new(),
    };
    let builder = match look.as_str() {
        "light" | "dark" => builder.initialization_script(format!("window.odTheme = \"{look}\";")),
        _ => builder,
    };
    // macOS: a regular window with the native traffic lights over the app's own sidebar, native
    // corners and shadow.
    #[cfg(target_os = "macos")]
    let builder = {
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            let app = app.clone();
            let route = route.map(str::to_string);
            return crate::macos::on_main(move || show_main(&app, route.as_deref()));
        };
        builder
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true)
            .traffic_light_position(tauri::LogicalPosition::new(19.0, 26.0))
            .with_webview_configuration(crate::macos::window::see_through(mtm))
    };
    // Elsewhere the page draws the buttons of the window, and on Linux its corners.
    #[cfg(not(target_os = "macos"))]
    let builder = builder.decorations(false).transparent(cfg!(target_os = "linux")).shadow(true);
    match builder.build() {
        Ok(w) => {
            #[cfg(any(target_os = "macos", windows))]
            lay_ground(&w, night);
            #[cfg(windows)]
            let _ = w.show();
            // Without a graphics card the page is painted at once. In layers, as it is done for one, a
            // picture of the window takes the processor up to a fifth of a second. (On Wayland, and with
            // WebKit from 2.54 on, nothing would be seen of it. That one is quick enough in layers.)
            #[cfg(target_os = "linux")]
            if !crate::platform::on_wayland() && crate::appimage::webkit() < (2, 53, 0) && crate::platform::without_graphics_card() {
                let _ = w.with_webview(|v| {
                    use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};
                    if let Some(settings) = v.inner().settings() {
                        settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
                    }
                });
            }
            // On X11 a window brings its own icon along: this way in every size, and not only in one.
            #[cfg(target_os = "linux")]
            let _ = w.with_webview(|v| {
                use gtk::prelude::*;
                const NAME: &str = crate::hotkeys::portal_backend::APP_ID;
                let window = v.inner().toplevel().and_then(|w| w.downcast::<gtk::Window>().ok());
                if let Some(window) = window.filter(|_| gtk::IconTheme::default().is_some_and(|t| t.has_icon(NAME))) {
                    window.set_icon_name(Some(NAME));
                }
            });
            if may_come_forward {
                let _ = w.show();
            }
            let _ = w.set_focus();
        }
        Err(e) => log::error!("could not open the main window: {e}"),
    }
}

/// The page has saved what was being typed in it.
static SAVED: Notify = Notify::const_new();

#[tauri::command]
pub fn window_left() {
    SAVED.notify_waiters();
}

/// Has the page save what is still being typed in it, before it goes. It gets a second for that.
pub async fn have_it_saved(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else { return };
    let saved = SAVED.notified();
    if window.emit("od://leaving", ()).is_ok() && tokio::time::timeout(Duration::from_secs(1), saved).await.is_err() {
        log::warn!("the window didn't say whether everything is saved");
    }
}

/// Called when the main window is closed (it is hidden, not destroyed, right away).
pub fn main_window_closed(app: &AppHandle) {
    crate::commands::window_closed(app);
    let closed = app.clone();
    tauri::async_runtime::spawn(async move { have_it_saved(&closed).await });
    #[cfg(target_os = "macos")]
    {
        // Back to a menu bar app: no Dock icon, and hand the focus to the app the user was in.
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
        let _ = app.hide();
        // Release the web view (and its ~100 MB content process) once pending settings are saved.
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(3)).await;
            if let Some(w) = app.get_webview_window(MAIN_WINDOW) {
                if !w.is_visible().unwrap_or(true) {
                    log::debug!("releasing the main window");
                    let _ = w.destroy();
                }
            }
        });
    }
}
