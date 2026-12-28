//! Which application has keyboard focus? Used to pick the right paste/copy shortcut:
//! terminals paste with Ctrl+Shift+V, and Ctrl+C would interrupt the running program.
//!
//! * KDE Plasma (Wayland & X11): a one-shot KWin script reports the active window over D-Bus.
//! * Hyprland: `hyprctl activewindow -j`. Sway: `swaymsg -t get_tree`.
//! * X11: `xprop` on `_NET_ACTIVE_WINDOW`.
//! * GNOME on Wayland exposes no API for this; we fall back to "unknown".
//! * macOS: the frontmost application (only recorded in the history: every Mac app, terminals
//!   included, pastes with ⌘V).

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        collections::HashSet,
        path::PathBuf,
        sync::OnceLock,
        time::{Duration, SystemTime},
    };

    use parking_lot::Mutex;
    use tokio::sync::Notify;

    const BUS_NAME: &str = "io.github.burakgon.OpenDictate.Focus";
    const OBJ_PATH: &str = "/Focus";
    const IFACE: &str = "io.github.burakgon.OpenDictate.Focus";

    struct Reporter {
        last: Mutex<Option<(String, String)>>,
        notify: Notify,
    }

    struct FocusIface {
        reporter: &'static Reporter,
    }

    #[zbus::interface(name = "io.github.burakgon.OpenDictate.Focus")]
    impl FocusIface {
        fn report(&self, token: String, app: String) {
            *self.reporter.last.lock() = Some((token, app));
            self.reporter.notify.notify_waiters();
        }
    }

    fn reporter() -> &'static Reporter {
        static R: OnceLock<Reporter> = OnceLock::new();
        R.get_or_init(|| Reporter { last: Mutex::new(None), notify: Notify::new() })
    }

    async fn connection() -> Option<zbus::Connection> {
        static CONN: tokio::sync::OnceCell<Option<zbus::Connection>> = tokio::sync::OnceCell::const_new();
        CONN.get_or_init(|| async {
            let r = zbus::connection::Builder::session()
                .ok()?
                .name(BUS_NAME)
                .ok()?
                .serve_at(OBJ_PATH, FocusIface { reporter: reporter() })
                .ok()?
                .build()
                .await;
            match r {
                Ok(c) => Some(c),
                Err(e) => {
                    log::warn!("focus detection: D-Bus unavailable: {e}");
                    None
                }
            }
        })
        .await
        .clone()
    }

    fn is_kde() -> bool {
        std::env::var("XDG_CURRENT_DESKTOP").map(|d| d.to_uppercase().contains("KDE")).unwrap_or(false)
    }

    async fn kwin_active() -> Option<String> {
        let conn = connection().await?;
        let token = crate::history::now_ms().to_string();
        let script = format!(
            "const w = workspace.activeWindow;\n\
             callDBus(\"{BUS_NAME}\", \"{OBJ_PATH}\", \"{IFACE}\", \"Report\", \"{token}\", \
             w ? String(w.desktopFileName || w.resourceClass || \"\") : \"\");\n"
        );
        let path = std::env::temp_dir().join(format!("opendictate-focus-{}.js", std::process::id()));
        std::fs::write(&path, script).ok()?;
        let name = format!("opendictate-focus-{token}");

        let notified = reporter().notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();

        let scripting = zbus::Proxy::new(&conn, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting").await.ok()?;
        let id: i32 = scripting.call("loadScript", &(path.to_string_lossy().to_string(), name.as_str())).await.ok()?;
        let script_path = format!("/Scripting/Script{id}");
        if let Ok(script) = zbus::Proxy::new(&conn, "org.kde.KWin", script_path.as_str(), "org.kde.kwin.Script").await {
            let _: Result<(), _> = script.call("run", &()).await;
        }
        let got = tokio::time::timeout(Duration::from_millis(400), async {
            loop {
                if let Some((t, app)) = reporter().last.lock().as_ref() {
                    if *t == token {
                        return app.clone();
                    }
                }
                notified.as_mut().await;
                notified.set(reporter().notify.notified());
                notified.as_mut().enable();
            }
        })
        .await
        .ok();
        let _: Result<bool, _> = scripting.call("unloadScript", &(name.as_str(),)).await;
        let _ = std::fs::remove_file(&path);
        got
    }

    fn run(cmd: &str, args: &[&str]) -> Option<String> {
        let out = crate::outside::command(cmd).args(args).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
    }

    fn hyprland_active() -> Option<String> {
        let json: serde_json::Value = serde_json::from_str(&run("hyprctl", &["activewindow", "-j"])?).ok()?;
        json.get("class").and_then(|c| c.as_str()).map(str::to_string)
    }

    fn sway_active() -> Option<String> {
        fn find(node: &serde_json::Value) -> Option<String> {
            if node.get("focused").and_then(|f| f.as_bool()) == Some(true) {
                return node
                    .get("app_id")
                    .and_then(|a| a.as_str())
                    .or_else(|| node.pointer("/window_properties/class").and_then(|c| c.as_str()))
                    .map(str::to_string);
            }
            for key in ["nodes", "floating_nodes"] {
                if let Some(children) = node.get(key).and_then(|n| n.as_array()) {
                    for c in children {
                        if let Some(found) = find(c) {
                            return Some(found);
                        }
                    }
                }
            }
            None
        }
        let tree: serde_json::Value = serde_json::from_str(&run("swaymsg", &["-t", "get_tree", "-r"])?).ok()?;
        find(&tree)
    }

    fn x11_active() -> Option<String> {
        let root = run("xprop", &["-root", "_NET_ACTIVE_WINDOW"])?;
        let id = root.split_whitespace().last()?.trim().to_string();
        let class = run("xprop", &["-id", &id, "WM_CLASS"])?;
        // WM_CLASS(STRING) = "konsole", "konsole"
        class.split('"').nth(3).or_else(|| class.split('"').nth(1)).map(str::to_string)
    }

    pub async fn active_app() -> Option<String> {
        let app = if is_kde() {
            kwin_active().await
        } else if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            tokio::task::spawn_blocking(hyprland_active).await.ok().flatten()
        } else if std::env::var_os("SWAYSOCK").is_some() {
            tokio::task::spawn_blocking(sway_active).await.ok().flatten()
        } else if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some() {
            tokio::task::spawn_blocking(x11_active).await.ok().flatten()
        } else {
            None
        };
        app.filter(|a| !a.is_empty())
    }

    struct DesktopInfo {
        hidden: bool,
        terminal_emulator: bool,
        wm_class: Option<String>,
    }

    pub fn desktop_dirs() -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        let mut push = |p: PathBuf| {
            if !dirs.contains(&p) {
                dirs.push(p);
            }
        };
        let home = std::env::var_os("HOME").map(PathBuf::from);
        if let Some(data_home) = std::env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()).map(PathBuf::from) {
            push(data_home.join("applications"));
        } else if let Some(h) = &home {
            push(h.join(".local/share/applications"));
        }
        let data_dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty());
        let data_dirs = data_dirs.as_deref().unwrap_or("/usr/local/share:/usr/share");
        for d in data_dirs.split(':').filter(|s| !s.is_empty()) {
            push(PathBuf::from(d).join("applications"));
        }
        if let Some(h) = &home {
            push(h.join(".local/share/flatpak/exports/share/applications"));
        }
        push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
        push(PathBuf::from("/var/lib/snapd/desktop/applications"));
        dirs
    }

    fn parse_desktop_entry(contents: &str) -> DesktopInfo {
        let mut info = DesktopInfo { hidden: false, terminal_emulator: false, wm_class: None };
        let mut in_entry = false;
        for raw in contents.trim_start_matches('\u{feff}').lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                in_entry = line == "[Desktop Entry]";
                continue;
            }
            if !in_entry {
                continue;
            }
            let Some((key, val)) = line.split_once('=') else { continue };
            let key = key.trim();
            let val = val.trim();
            match key {
                "Hidden" => info.hidden = val.eq_ignore_ascii_case("true"),
                "Categories" => {
                    info.terminal_emulator = val.split(';').any(|c| c.trim() == "TerminalEmulator");
                }
                "StartupWMClass" if !val.is_empty() => {
                    info.wm_class = Some(val.to_lowercase());
                }
                _ => {}
            }
        }
        info
    }

    pub(super) fn scan_desktop_dirs(dirs: &[PathBuf]) -> HashSet<String> {
        let mut terminals = HashSet::new();
        let mut seen = HashSet::new();
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
                let id = stem.to_lowercase();
                // Earlier XDG directories override later ones for the same desktop id.
                if seen.contains(&id) {
                    continue;
                }
                let Ok(contents) = std::fs::read_to_string(&path) else { continue };
                seen.insert(id.clone());
                let info = parse_desktop_entry(&contents);
                if info.hidden || !info.terminal_emulator {
                    continue;
                }
                terminals.insert(id);
                if let Some(wm_class) = info.wm_class {
                    terminals.insert(wm_class);
                }
            }
        }
        terminals
    }

    struct DesktopCache {
        stamp: Vec<(PathBuf, Option<SystemTime>)>,
        terminals: HashSet<String>,
    }

    pub fn is_desktop_terminal(app: &str) -> bool {
        static CACHE: OnceLock<Mutex<Option<DesktopCache>>> = OnceLock::new();
        let dirs = desktop_dirs();
        let stamp: Vec<(PathBuf, Option<SystemTime>)> = dirs
            .iter()
            .map(|d| (d.clone(), std::fs::metadata(d).and_then(|m| m.modified()).ok()))
            .collect();
        let mut guard = CACHE.get_or_init(|| Mutex::new(None)).lock();
        let fresh = guard.as_ref().is_some_and(|c| c.stamp == stamp);
        if !fresh {
            let terminals = scan_desktop_dirs(&dirs);
            log::debug!("discovered {} terminal desktop ids", terminals.len());
            *guard = Some(DesktopCache { stamp, terminals });
        }
        guard.as_ref().is_some_and(|c| c.terminals.contains(app))
    }
}

#[cfg(target_os = "linux")]
pub use linux::desktop_dirs;

#[cfg(target_os = "windows")]
mod windows {
    use std::{collections::HashMap, path::PathBuf, ptr};

    use parking_lot::Mutex;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND, LPARAM},
        System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
        UI::WindowsAndMessaging::{EnumChildWindows, GetForegroundWindow, GetWindowThreadProcessId},
    };

    /// Where the programs are that had the focus, by the names `focused` gave them.
    static PATHS: Mutex<Option<HashMap<String, PathBuf>>> = Mutex::new(None);

    /// Where the program of a process is.
    pub fn program(process: u32) -> Option<PathBuf> {
        // Longer than any path a program can be started from.
        let (mut path, mut long) = (vec![0u16; 32768], 32768u32);
        // SAFETY: `long` tells how much room there is, and then how much was needed. The process is closed again.
        let known = unsafe {
            let open = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
            if open.is_null() {
                return None;
            }
            let known = QueryFullProcessImageNameW(open, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut long);
            CloseHandle(open);
            known != 0
        };
        known.then(|| PathBuf::from(String::from_utf16_lossy(&path[..long as usize])))
    }

    fn process_of(window: HWND) -> u32 {
        let mut process = 0;
        // SAFETY: a window that is gone has no process, and the number stays 0.
        unsafe { GetWindowThreadProcessId(window, &mut process) };
        process
    }

    /// Finds the first window inside another one that belongs to another process.
    unsafe extern "system" fn other(window: HWND, found: LPARAM) -> i32 {
        // SAFETY: `focused` hands over these two numbers, and waits until all windows were seen.
        let (host, inside) = unsafe { &mut *(found as *mut (u32, u32)) };
        let process = process_of(window);
        if process != 0 && process != *host {
            *inside = process;
            return 0;
        }
        1
    }

    /// The program with the focus, by the name of its file: "outlook" for OUTLOOK.EXE.
    pub fn focused() -> Option<String> {
        // SAFETY: a plain question.
        let window = unsafe { GetForegroundWindow() };
        if window.is_null() {
            return None;
        }
        let name = |path: &PathBuf| Some(path.file_stem()?.to_string_lossy().to_lowercase());
        let mut processes = (process_of(window), 0u32);
        let mut path = program(processes.0)?;
        // Apps from the store are shown in a window of Windows' own.
        if name(&path)? == "applicationframehost" {
            // SAFETY: the numbers live until all windows were seen, which is when this returns.
            unsafe { EnumChildWindows(window, Some(other), ptr::from_mut(&mut processes) as LPARAM) };
            path = program(processes.1)?;
        }
        let name = name(&path)?;
        PATHS.lock().get_or_insert_default().insert(name.clone(), path);
        Some(name)
    }

    /// Where a program is that had the focus since OpenDictate was started.
    pub fn path_of(name: &str) -> Option<PathBuf> {
        PATHS.lock().as_ref()?.get(name).cloned()
    }
}
#[cfg(target_os = "windows")]
pub use windows::{path_of, program};

/// The focused application: its id/class (lower-cased) on Linux, its name on macOS, that of its program on Windows.
pub async fn active_app() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        linux::active_app().await.map(|a| a.to_lowercase())
    }
    #[cfg(target_os = "macos")]
    {
        crate::macos::system::frontmost_app()
    }
    #[cfg(target_os = "windows")]
    {
        windows::focused()
    }
}

const TERMINALS: &[&str] = &[
    "konsole", "yakuake", "gnome-terminal", "gnome-terminal-server", "kgx", "console", "ptyxis", "xterm", "uxterm",
    "urxvt", "rxvt", "alacritty", "kitty", "foot", "footclient", "wezterm", "wezterm-gui", "ghostty", "tilix",
    "terminator", "xfce4-terminal", "lxterminal", "mate-terminal", "qterminal", "st", "st-256color", "guake", "tilda",
    "warp", "dev.warp.warp", "tabby", "hyper", "cool-retro-term", "blackbox", "contour", "rio", "termite", "sakura",
    "terminology", "deepin-terminal", "cosmic-term", "waveterm", "wave", "kermit", "zutty", "terminal", "rex-rune",
];

/// True for terminal emulators, given an app id like `org.kde.konsole`, `com.mitchellh.ghostty`
/// or `dev.shuv.rex-rune`.
///
/// Checks the built-in list first and, on Linux, falls back to installed `.desktop` entries
/// declaring the `TerminalEmulator` category (by desktop id or `StartupWMClass`).
pub fn is_terminal(app: &str) -> bool {
    let lower = app.trim().to_lowercase();
    let app = lower.rsplit('/').next().unwrap_or(&lower).trim_end_matches(".desktop");
    if app.is_empty() {
        return false;
    }
    let last = app.rsplit('.').next().unwrap_or(app);
    let known = TERMINALS.contains(&app) || TERMINALS.contains(&last) || last.ends_with("terminal") || last.ends_with("-term");
    #[cfg(target_os = "linux")]
    {
        known || linux::is_desktop_terminal(app)
    }
    #[cfg(not(target_os = "linux"))]
    {
        known
    }
}

#[cfg(test)]
mod tests {
    use super::is_terminal;

    #[test]
    fn detects_terminals() {
        for t in [
            "org.kde.konsole",
            "com.mitchellh.ghostty",
            "kitty",
            "Alacritty",
            "org.gnome.Ptyxis",
            "org.wezfurlong.wezterm",
            "io.elementary.terminal",
            "xfce4-terminal",
            "dev.shuv.rex-rune",
            "rex-rune",
        ] {
            assert!(is_terminal(t), "{t}");
        }
        for t in ["firefox", "org.kde.kate", "code", "brave-browser", "org.telegram.desktop", "vivaldi-stable", "obsidian"] {
            assert!(!is_terminal(t), "{t}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn discovers_terminals_from_desktop_entries() {
        let root = std::env::temp_dir().join(format!("opendictate-desktop-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let user = root.join("user");
        let sys = root.join("sys");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&sys).unwrap();

        std::fs::write(
            sys.join("com.example.AcmeShell.desktop"),
            "[Desktop Entry]\nType=Application\nCategories=System;TerminalEmulator;\nStartupWMClass=AcmeShell\n",
        )
        .unwrap();
        // TUI apps set Terminal=true (run inside a terminal) without the TerminalEmulator category.
        std::fs::write(
            sys.join("htop.desktop"),
            "[Desktop Entry]\nType=Application\nTerminal=true\nCategories=System;Monitor;\n",
        )
        .unwrap();
        // Categories inside a Desktop Action section must not mark the app as a terminal.
        std::fs::write(
            sys.join("editor.desktop"),
            "[Desktop Entry]\nType=Application\nCategories=Development;IDE;\n\n[Desktop Action Term]\nCategories=TerminalEmulator;\n",
        )
        .unwrap();
        // A user entry overrides a system entry with the same desktop id (e.g. Hidden=true).
        std::fs::write(
            sys.join("hidden-term.desktop"),
            "[Desktop Entry]\nType=Application\nCategories=TerminalEmulator;\n",
        )
        .unwrap();
        std::fs::write(
            user.join("hidden-term.desktop"),
            "[Desktop Entry]\nType=Application\nHidden=true\nCategories=TerminalEmulator;\n",
        )
        .unwrap();

        let found = super::linux::scan_desktop_dirs(&[user, sys]);
        let _ = std::fs::remove_dir_all(&root);

        assert!(found.contains("com.example.acmeshell"));
        assert!(found.contains("acmeshell"));
        assert!(!found.contains("htop"));
        assert!(!found.contains("editor"));
        assert!(!found.contains("hidden-term"));
    }
}
