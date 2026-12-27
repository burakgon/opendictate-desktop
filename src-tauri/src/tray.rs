//! System tray (macOS: menu bar) icon and menu, the main window, and the macOS app menu.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use parking_lot::Mutex;

#[cfg(not(target_os = "macos"))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, Wry,
};
use tokio::sync::Notify;

use crate::{
    engine::{Input, Trigger},
    meetings::{self, store::Kind, Meetings, Now},
    settings::Settings,
};

const TRAY_ID: &str = "main";
pub const MAIN_WINDOW: &str = "main";

/// Whether the tray icon is shown (it is optional, see [`sync`]).
static SHOWN: AtomicBool = AtomicBool::new(false);
/// Whether OpenDictate is listening or working, so an icon that is built later starts out right.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// The meeting being recorded, as far as the menu and the icon show it.
static MEETING: Mutex<Option<Recorded>> = Mutex::new(None);

#[derive(Clone, Copy, PartialEq)]
struct Recorded {
    paused: bool,
    muted: bool,
    minutes: u32,
}

fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed) || MEETING.lock().is_some()
}

fn tooltip() -> String {
    match *MEETING.lock() {
        Some(m) if m.paused => "OpenDictate: the recording is paused".into(),
        Some(m) => format!("OpenDictate: recording a meeting, {} min", m.minutes),
        None if ACTIVE.load(Ordering::Relaxed) => "OpenDictate: listening".into(),
        None => "OpenDictate".into(),
    }
}

#[cfg(not(target_os = "macos"))]
fn icon(active: bool) -> Option<Image<'static>> {
    let bytes: &[u8] = if active { include_bytes!("../icons/tray-active.png") } else { include_bytes!("../icons/tray.png") };
    Image::from_bytes(bytes).ok()
}

/// macOS menu bar icons are monochrome templates that adapt to light and dark menu bars.
#[cfg(target_os = "macos")]
fn icon(active: bool) -> Option<Image<'static>> {
    let bytes: &[u8] =
        if active { include_bytes!("../icons/tray-template-active.png") } else { include_bytes!("../icons/tray-template.png") };
    Image::from_bytes(bytes).ok()
}

fn build_menu(app: &AppHandle, settings: &Settings) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::new(app)?;
    let item = |id: &str, label: &str| MenuItem::with_id(app, id, label, true, None::<&str>);
    let line = || PredefinedMenuItem::separator(app);
    let update = app.try_state::<std::sync::Arc<crate::engine::Engine>>().and_then(|engine| engine.update.lock().clone());
    if let Some(u) = update {
        let (id, label) = match u.can_install {
            true => ("update:install", format!("Update to {} and Restart", u.version)),
            false => ("update:page", format!("Download OpenDictate {}…", u.version)),
        };
        menu.append_items(&[&item(id, &label)?, &line()?])?;
    }
    let meeting = *MEETING.lock();
    if let Some(m) = meeting {
        menu.append_items(&[
            &item("meeting:stop", "Stop Recording")?,
            &if m.paused { item("meeting:resume", "Continue Recording")? } else { item("meeting:pause", "Pause Recording")? },
            &if m.muted { item("meeting:unmute", "Turn My Microphone On")? } else { item("meeting:mute", "Turn My Microphone Off")? },
            &line()?,
        ])?;
    }
    menu.append_items(&[
        &item("dictate", "Start / Stop Dictation")?,
        &MenuItem::with_id(app, "command", "Voice Command", settings.command.enabled, None::<&str>)?,
        &item("cancel", "Cancel")?,
        &item("retry", "Retry Last Dictation")?,
    ])?;
    let actions = Submenu::with_id(app, "actions", "Apply to Selection", !settings.command.quick_actions.is_empty())?;
    for a in &settings.command.quick_actions {
        actions.append(&item(&format!("action:{}", a.id), &a.name)?)?;
    }
    menu.append_items(&[&actions, &line()?])?;
    if meeting.is_none() {
        menu.append_items(&[&item("meeting:call", "Record a Call")?, &item("meeting:room", "Record the Room")?, &line()?])?;
    }
    menu.append(&item("open", "Open OpenDictate")?)?;
    #[cfg(target_os = "macos")]
    menu.append(&MenuItem::with_id(app, "settings", "Settings…", true, Some("CmdOrCtrl+,"))?)?;
    let quit = MenuItem::with_id(app, "quit", "Quit OpenDictate", true, if cfg!(target_os = "macos") { Some("CmdOrCtrl+Q") } else { None })?;
    menu.append_items(&[&line()?, &quit])?;
    Ok(menu)
}

/// The menu bar of the app while its window is open (macOS).
#[cfg(target_os = "macos")]
pub fn app_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    use tauri::menu::AboutMetadata;

    let info = app.package_info();
    let about = AboutMetadata {
        name: Some("OpenDictate".into()),
        version: Some(info.version.to_string()),
        copyright: app.config().bundle.copyright.clone(),
        website: Some("https://github.com/burakgon/opendictate-desktop".into()),
        website_label: Some("github.com/burakgon/opendictate-desktop".into()),
        ..Default::default()
    };
    let sep = || PredefinedMenuItem::separator(app);
    let app_menu = Submenu::with_items(
        app,
        "OpenDictate",
        true,
        &[
            &PredefinedMenuItem::about(app, Some("About OpenDictate"), Some(about))?,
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
            &MenuItem::with_id(app, "nav:record-call", "Record a Call", true, Some("CmdOrCtrl+R"))?,
            &MenuItem::with_id(app, "nav:record-room", "Record the Room", true, Some("CmdOrCtrl+Shift+R"))?,
            &MenuItem::with_id(app, "nav:record-stop", "Stop Recording", true, Some("CmdOrCtrl+."))?,
            &sep()?,
            &MenuItem::with_id(app, "nav:import", "Open a Recording…", true, Some("CmdOrCtrl+O"))?,
        ],
    )?;
    let view = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &MenuItem::with_id(app, "nav:meetings", "Meetings", true, Some("CmdOrCtrl+1"))?,
            &MenuItem::with_id(app, "nav:dictations", "Dictation", true, Some("CmdOrCtrl+2"))?,
            &sep()?,
            &MenuItem::with_id(app, "nav:search", "Search or Ask…", true, Some("CmdOrCtrl+K"))?,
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
        "command" => send(Trigger::ToggleCommand),
        "cancel" => send(Trigger::Cancel),
        "retry" => send(Trigger::Retry),
        "open" => show_main(app, None),
        "settings" => show_main(app, Some("settings")),
        "quit" => meetings::commands::quit(app),
        id if id.starts_with("meeting:") => {
            let Some(m) = app.try_state::<std::sync::Arc<Meetings>>() else { return };
            match (&id["meeting:".len()..], m.recording()) {
                ("call", false) => meetings::commands::toggle(app, Some(Kind::Computer)),
                ("room", false) => meetings::commands::toggle(app, Some(Kind::Room)),
                ("stop", true) => meetings::commands::toggle(app, None),
                ("pause", _) => m.pause(true),
                ("resume", _) => m.pause(false),
                ("mute", _) => m.mute(true),
                ("unmute", _) => m.mute(false),
                _ => {}
            }
        }
        "update:install" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = crate::updates::install(app.clone()).await {
                    log::error!("update failed: {e:#}");
                    crate::notify::send("OpenDictate".into(), format!("The update failed: {e:#}"));
                }
            });
        }
        "update:page" => {
            let url = app.try_state::<std::sync::Arc<crate::engine::Engine>>().and_then(|e| e.update.lock().as_ref().map(|u| u.url.clone()));
            open_url(app, url.as_deref().unwrap_or("https://github.com/burakgon/opendictate-desktop/releases/latest"));
        }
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

/// The theme the user chose for the window, or none to follow the system. On Linux the page does this
/// alone, because there the way back to the system's theme is lost. It is told so before its first picture.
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
        #[cfg(windows)]
        lay_ground(&w);
    }
    #[cfg(target_os = "linux")]
    let _ = (app, settings);
}

/// Gives the window the ground of its page, `--night` in src/styles/colours.css: it is seen until the page
/// is there, and beside it while the window grows. On macOS it changes by itself.
#[cfg(windows)]
pub fn lay_ground(window: &tauri::WebviewWindow) {
    let grey = if matches!(window.theme(), Ok(tauri::Theme::Light)) { 218 } else { 10 };
    let _ = window.set_background_color(Some(tauri::window::Color(grey, grey, grey, 255)));
}

/// Shows the main window, creating it on first use: when OpenDictate starts hidden in the tray
/// (e.g. at login) no web view is loaded until the window is actually opened.
pub fn show_main(app: &AppHandle, route: Option<&str>) {
    // A window means a Dock icon and a menu bar; without one OpenDictate lives in the menu bar only.
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);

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
        // On Windows it is shown as soon as it has its ground.
        .visible(!cfg!(windows));
    #[cfg(any(target_os = "macos", windows))]
    let builder = builder.theme(app.try_state::<std::sync::Arc<crate::engine::Engine>>().and_then(|e| theme(&e.settings.read())));
    #[cfg(target_os = "linux")]
    let builder = match app.try_state::<std::sync::Arc<crate::engine::Engine>>().map(|e| e.settings.read().general.theme.clone()).as_deref() {
        Some(chosen @ ("light" | "dark")) => builder.initialization_script(format!("window.odTheme = \"{chosen}\";")),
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
            #[cfg(target_os = "macos")]
            let _ = w.with_webview(|v| crate::macos::window::lay_ground(v.inner()));
            #[cfg(windows)]
            {
                lay_ground(&w);
                let _ = w.show();
            }
            // Without a graphics card the page is painted at once. In layers, as it is done for one, a
            // picture of the window takes the processor up to a fifth of a second. (On Wayland nothing
            // would be seen of it.)
            #[cfg(target_os = "linux")]
            if !crate::platform::on_wayland() && crate::platform::without_graphics_card() {
                let _ = w.with_webview(|v| {
                    use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};
                    if let Some(settings) = v.inner().settings() {
                        settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
                    }
                });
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

/// Shows or hides the tray icon as `general.show_tray_icon` asks. While a meeting is being
/// recorded it is there in any case: nobody should be recorded without a sign of it.
///
/// The icon is built the first time it is wanted, so a hidden one never flashes up at launch.
/// From then on it is only hidden, and its menu and state stay current for when it returns.
pub fn sync(app: &AppHandle, settings: &Settings) -> tauri::Result<()> {
    let show = settings.general.show_tray_icon || MEETING.lock().is_some();
    if SHOWN.load(Ordering::Relaxed) == show {
        return Ok(());
    }
    match app.tray_by_id(TRAY_ID) {
        Some(tray) => tray.set_visible(show)?,
        None if show => create(app, settings)?,
        None => {}
    }
    SHOWN.store(show, Ordering::Relaxed);
    log::info!("tray icon: {}", if show { "shown" } else { "hidden" });
    Ok(())
}

/// Keeps the icon and the menu in step with the recording. Called many times a second; hardly
/// ever does anything.
pub fn set_meeting(app: &AppHandle, now: Option<&Now>) {
    let new = now.map(|n| Recorded { paused: n.paused, muted: n.muted, minutes: (n.secs / 60.0) as u32 });
    let old = std::mem::replace(&mut *MEETING.lock(), new);
    if old == new {
        return;
    }
    let menu = old.map(|m| (m.paused, m.muted)) != new.map(|m| (m.paused, m.muted));
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(engine) = handle.try_state::<std::sync::Arc<crate::engine::Engine>>() else { return };
        let settings = engine.settings.read().clone();
        if let Err(e) = sync(&handle, &settings) {
            log::error!("the tray icon: {e}");
        }
        if menu {
            refresh_menu(&handle, &settings);
        }
        refresh_icon(&handle);
    });
}

/// Builds the tray icon. Its menu items are handled by [`on_menu`], like those of the app menu.
fn create(app: &AppHandle, settings: &Settings) -> tauri::Result<()> {
    let menu = build_menu(app, settings)?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID).tooltip(tooltip()).menu(&menu);
    // macOS convention: clicking a menu bar item opens its menu. Elsewhere a click opens the window.
    #[cfg(target_os = "macos")]
    {
        builder = builder.show_menu_on_left_click(true).icon_as_template(true);
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.show_menu_on_left_click(false).on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle(), None);
            }
        });
    }
    if let Some(i) = icon(active()) {
        builder = builder.icon(i);
    } else if let Some(i) = app.default_window_icon() {
        builder = builder.icon(i.clone());
    }
    builder.build(app)?;
    Ok(())
}

pub fn refresh_menu(app: &AppHandle, settings: &Settings) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(TRAY_ID), build_menu(app, settings)) {
        let _ = tray.set_menu(Some(menu));
    }
}

pub fn set_active(app: &AppHandle, active: bool) {
    ACTIVE.store(active, Ordering::Relaxed);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || refresh_icon(&handle));
}

fn refresh_icon(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return };
    let _ = tray.set_icon(icon(active()));
    // Setting the icon resets the template flag.
    #[cfg(target_os = "macos")]
    {
        let _ = tray.set_icon_as_template(true);
        // How long it has been going on, next to the icon.
        let title = MEETING.lock().map(|m| if m.paused { "Paused".to_string() } else { format!("{} min", m.minutes) });
        let _ = tray.set_title(title);
    }
    let _ = tray.set_tooltip(Some(tooltip()));
}
