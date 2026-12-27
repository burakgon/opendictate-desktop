//! Opening by itself when somebody logs in.

use tauri::AppHandle;

/// Whether it does.
#[cfg(target_os = "macos")]
pub fn is_on(_app: &AppHandle) -> bool {
    crate::macos::login::is_on()
}

#[cfg(target_os = "macos")]
pub fn turn(_app: &AppHandle, on: bool) -> anyhow::Result<()> {
    crate::macos::login::turn(on)
}

#[cfg(not(target_os = "macos"))]
pub fn is_on(app: &AppHandle) -> bool {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[cfg(not(target_os = "macos"))]
pub fn turn(app: &AppHandle, on: bool) -> anyhow::Result<()> {
    use tauri_plugin_autostart::ManagerExt;
    let login = app.autolaunch();
    Ok(if on { login.enable() } else { login.disable() }?)
}

/// What an earlier version, or this one from another folder, has told the system is said again.
pub fn renew(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let done = crate::macos::login::take_over();
    #[cfg(not(target_os = "macos"))]
    let done = if is_on(app) { turn(app, true) } else { Ok(()) };
    if let Err(e) = done {
        log::warn!("opening at login: {e:#}");
    }
    let _ = app;
}

/// Whether it was opened because somebody logged in, so without its window. It can only be asked
/// while it starts.
pub fn opened(args: &[String]) -> bool {
    #[cfg(target_os = "macos")]
    if crate::macos::login::opened() {
        return true;
    }
    args.iter().any(|a| a == "--hidden")
}
