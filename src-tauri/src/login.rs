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
    #[cfg(target_os = "linux")]
    {
        // Desktops leave the entry where it is, and write into it that it doesn't count.
        let entry = std::env::var_os("HOME").map(|home| std::path::Path::new(&home).join(format!(".config/autostart/{}.desktop", app.package_info().name)));
        if entry.and_then(|e| std::fs::read_to_string(e).ok()).is_some_and(|e| is_switched_off(&e)) {
            return false;
        }
    }
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[cfg(any(target_os = "linux", test))]
fn is_switched_off(entry: &str) -> bool {
    let says = |line: &str| line.split_once('=').is_some_and(|(what, how)| matches!((what.trim(), how.trim()), ("Hidden", "true") | ("X-GNOME-Autostart-enabled", "false")));
    entry.lines().any(says)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_off_where_the_desktop_has_switched_it_off() {
        let entry = "[Desktop Entry]\nType=Application\nName=OpenDictate\nExec=/home/ada/.local/bin/opendictate --hidden\n";
        assert!(!is_switched_off(entry) && !is_switched_off(&format!("{entry}Hidden=false\nX-GNOME-Autostart-enabled=true\n")));
        assert!(is_switched_off(&format!("{entry}Hidden=true\n")) && is_switched_off(&format!("{entry}X-GNOME-Autostart-enabled = false\n")));
    }
}
