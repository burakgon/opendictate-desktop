//! Environment detection and (on Linux) a one-click permission fix.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Environment {
    pub os: &'static str,
    pub session_type: String,
    pub desktop: String,
    /// Linux: can read /dev/input (needed for the evdev hotkey backend).
    pub input_access: bool,
    /// Linux: can write /dev/uinput (needed to paste into other apps).
    pub uinput_access: bool,
    /// Linux: the user is in the `input` group but this session predates it (re-login needed).
    pub relogin_required: bool,
    pub layer_shell: bool,
    /// The floating overlay can be used on this desktop.
    pub overlay_available: bool,
    /// macOS: allowed to paste into other apps, read the selection and watch single-key shortcuts.
    pub accessibility: bool,
    /// macOS microphone access: `granted`, `denied`, `restricted` or `undetermined`.
    pub microphone: &'static str,
}

pub fn environment() -> Environment {
    #[cfg(target_os = "linux")]
    {
        use std::fs::OpenOptions;
        let session_type = std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| {
            if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                "wayland".into()
            } else {
                "x11".into()
            }
        });
        let input_access = crate::hotkeys::evdev_backend::can_read_input_devices();
        let uinput_access = OpenOptions::new().write(true).open("/dev/uinput").is_ok();
        Environment {
            os: "linux",
            session_type,
            desktop: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
            input_access,
            uinput_access,
            relogin_required: !input_access && user_listed_in_group("input"),
            layer_shell: crate::overlay::uses_layer_shell(),
            overlay_available: crate::overlay::available(),
            accessibility: true,
            microphone: "granted",
        }
    }
    #[cfg(target_os = "macos")]
    {
        use crate::macos::permissions;
        Environment {
            os: "macos",
            session_type: String::new(),
            desktop: String::new(),
            input_access: true,
            uinput_access: true,
            relogin_required: false,
            layer_shell: false,
            overlay_available: true,
            accessibility: permissions::accessibility_trusted(),
            microphone: permissions::microphone_status(),
        }
    }
    #[cfg(target_os = "windows")]
    {
        Environment {
            os: "windows",
            session_type: String::new(),
            desktop: String::new(),
            input_access: true,
            uinput_access: true,
            relogin_required: false,
            layer_shell: false,
            overlay_available: true,
            accessibility: true,
            microphone: "granted",
        }
    }
}

/// Asks for a macOS privacy permission (`accessibility` or `microphone`): shows the system prompt
/// the first time, and opens the matching System Settings pane once the user has answered.
#[cfg(target_os = "macos")]
pub fn request_permission(kind: &str) -> anyhow::Result<()> {
    use crate::macos::permissions;
    match kind {
        "accessibility" => {
            if !permissions::accessibility_trusted() {
                // Adds OpenDictate to the list in System Settings and shows macOS' own alert,
                // which has a button that opens the right pane.
                permissions::request_accessibility();
            }
            Ok(())
        }
        "microphone" => match permissions::microphone_status() {
            "undetermined" => {
                permissions::request_microphone();
                Ok(())
            }
            "granted" => Ok(()),
            _ => permissions::open_privacy_pane("microphone"),
        },
        other => anyhow::bail!("unknown permission '{other}'"),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn request_permission(_kind: &str) -> anyhow::Result<()> {
    Ok(())
}

/// Opens System Settings → Privacy & Security at `pane` (macOS).
pub fn open_privacy_settings(pane: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    {
        crate::macos::permissions::open_privacy_pane(pane)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = pane;
        Ok(())
    }
}

/// Whether the windows are on Wayland. With `GDK_BACKEND=x11` they aren't, even if the desktop is.
#[cfg(target_os = "linux")]
pub fn on_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some() && !std::env::var("GDK_BACKEND").is_ok_and(|b| b.starts_with("x11"))
}

/// Whether the processor draws the screen: in many virtual machines, and where there is no driver for
/// the graphics card.
#[cfg(target_os = "linux")]
pub fn without_graphics_card() -> bool {
    static ANSWER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ANSWER.get_or_init(|| {
        let driver = graphics_driver();
        let without = match &driver {
            Some(name) => ["swrast", "llvmpipe", "softpipe"].iter().any(|s| name.contains(s)),
            // Only Mesa tells its driver. The others are for graphics cards.
            None => {
                let render = |f: std::fs::DirEntry| f.file_name().to_string_lossy().starts_with("renderD");
                !std::fs::read_dir("/dev/dri").is_ok_and(|d| d.flatten().any(render)) && !std::path::Path::new("/dev/nvidiactl").exists()
            }
        };
        log::info!("graphics: {}{}", driver.as_deref().unwrap_or("unknown driver"), if without { ", drawn by the processor" } else { "" });
        without
    })
}

/// What draws, asked for on a connection of its own to the screen.
#[cfg(target_os = "linux")]
fn graphics_driver() -> Option<String> {
    use libloading::{Library, Symbol};
    use std::ffi::{c_char, c_int, c_uint, c_void, CStr};

    type Display = *mut c_void;
    const WAYLAND: c_uint = 0x31D8;
    const X11: c_uint = 0x31D5;
    const EXTENSIONS: c_int = 0x3055;
    let platform = if on_wayland() { WAYLAND } else { X11 };
    // SAFETY: the functions are declared as in EGL/egl.h and EGL/eglext.h. The display is closed after
    // the texts have been copied, and nobody else has it.
    unsafe {
        // It stays: the driver may still have something running.
        let egl = std::mem::ManuallyDrop::new(Library::new("libEGL.so.1").ok()?);
        let open: Symbol<unsafe extern "C" fn(c_uint, *mut c_void, *const isize) -> Display> = egl.get(b"eglGetPlatformDisplay\0").ok()?;
        let initialize: Symbol<unsafe extern "C" fn(Display, *mut c_int, *mut c_int) -> c_uint> = egl.get(b"eglInitialize\0").ok()?;
        let query: Symbol<unsafe extern "C" fn(Display, c_int) -> *const c_char> = egl.get(b"eglQueryString\0").ok()?;
        let find: Symbol<unsafe extern "C" fn(*const c_char) -> *mut c_void> = egl.get(b"eglGetProcAddress\0").ok()?;
        let close: Symbol<unsafe extern "C" fn(Display) -> c_uint> = egl.get(b"eglTerminate\0").ok()?;
        let text = |t: *const c_char| (!t.is_null()).then(|| CStr::from_ptr(t).to_string_lossy().into_owned());

        let display = open(platform, std::ptr::null_mut(), std::ptr::null());
        if display.is_null() || initialize(display, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
            return None;
        }
        let tells = text(query(display, EXTENSIONS)).is_some_and(|all| all.split(' ').any(|e| e == "EGL_MESA_query_driver"));
        let name = if tells { find(c"eglGetDisplayDriverName".as_ptr()) } else { std::ptr::null_mut() };
        let name = (!name.is_null()).then(|| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(Display) -> *const c_char>(name)).and_then(|name| text(name(display)));
        close(display);
        name
    }
}

#[cfg(target_os = "linux")]
fn user_listed_in_group(group: &str) -> bool {
    let user = std::env::var("USER").unwrap_or_default();
    if user.is_empty() {
        return false;
    }
    std::fs::read_to_string("/etc/group")
        .map(|g| {
            g.lines().any(|line| {
                let mut parts = line.split(':');
                parts.next() == Some(group) && parts.nth(2).map(|m| m.split(',').any(|u| u == user)).unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
const FIX_SCRIPT: &str = r#"set -e
cat > /etc/udev/rules.d/70-opendictate.rules <<'RULES'
# OpenDictate: give the user at the active seat access to input devices (global hotkeys)
# and to uinput (pasting through a virtual keyboard). Must sort before 73-seat-late.rules.
KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"
KERNEL=="event*", SUBSYSTEM=="input", TAG+="uaccess"
RULES
echo uinput > /etc/modules-load.d/opendictate-uinput.conf
modprobe uinput || true
udevadm control --reload-rules || true
udevadm trigger --subsystem-match=input --subsystem-match=misc --action=change || true
udevadm settle || true
"#;

/// Installs a udev rule that gives the logged-in user (via logind's `uaccess`) access to
/// keyboards (global hotkeys) and /dev/uinput (pasting). Takes effect immediately, no re-login.
/// Runs through pkexec so the desktop shows its normal password prompt.
#[cfg(target_os = "linux")]
pub fn fix_permissions(_include_input_group: bool) -> anyhow::Result<String> {
    let status = crate::outside::command("pkexec").args(["sh", "-c", FIX_SCRIPT]).status()?;
    if !status.success() {
        anyhow::bail!("the permission helper was cancelled or failed ({status})");
    }
    Ok("Permissions granted. Shortcuts and pasting are ready.".into())
}

#[cfg(not(target_os = "linux"))]
pub fn fix_permissions(_include_input_group: bool) -> anyhow::Result<String> {
    Ok("Nothing to fix on this platform.".into())
}

/// Desktop portals identify host apps by their `.desktop` file. Make sure one named after our
/// app id exists (packages ship `opendictate.desktop`; AppImages and dev builds ship none).
#[cfg(target_os = "linux")]
pub fn ensure_desktop_entry() {
    use std::{fs, path::PathBuf};

    const APP_ID: &str = crate::hotkeys::portal_backend::APP_ID;
    let file_name = format!("{APP_ID}.desktop");
    let home = match std::env::var_os("HOME") {
        Some(h) => PathBuf::from(h),
        None => return,
    };
    let data_home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    let data_dirs: Vec<PathBuf> = std::env::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".into())
        .split(':')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();

    let exe = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "opendictate".into());

    let target = data_home.join("applications").join(&file_name);
    // A system-wide entry with our id wins. Remove a stale one we generated earlier (e.g. from
    // an AppImage or a dev build) so it doesn't shadow the packaged entry.
    if data_dirs.iter().any(|d| d.join("applications").join(&file_name).exists()) {
        if fs::read_to_string(&target).map(|t| t.contains("X-OpenDictate-Generated=true")).unwrap_or(false) {
            let _ = fs::remove_file(&target);
        }
        return;
    }
    let packaged = data_dirs
        .iter()
        .any(|d| d.join("applications/opendictate.desktop").exists() || d.join("applications/OpenDictate.desktop").exists());

    if let Ok(existing) = fs::read_to_string(&target) {
        let ours = existing.contains("X-OpenDictate-Generated=true");
        let same_exe = existing.contains(&format!("Exec=\"{exe}\""));
        if !ours || same_exe {
            return;
        }
    }

    let icon_dir = data_home.join("icons/hicolor/128x128/apps");
    let icon_path = icon_dir.join(format!("{APP_ID}.png"));
    if !icon_path.exists() {
        let _ = fs::create_dir_all(&icon_dir);
        let _ = fs::write(&icon_path, include_bytes!("../icons/128x128.png"));
    }
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=OpenDictate\nGenericName=Voice Dictation\nComment=Voice dictation and voice commands for your desktop\nExec=\"{exe}\" %U\nIcon={APP_ID}\nTerminal=false\nCategories=Utility;Accessibility;\nKeywords=dictation;speech;voice;transcription;whisper;\nStartupWMClass=opendictate\nNoDisplay={}\nX-OpenDictate-Generated=true\n",
        if packaged { "true" } else { "false" }
    );
    if let Some(dir) = target.parent() {
        let _ = fs::create_dir_all(dir);
    }
    match fs::write(&target, entry) {
        Ok(()) => log::info!("registered desktop entry {}", target.display()),
        Err(e) => log::warn!("could not write {}: {e}", target.display()),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn ensure_desktop_entry() {}

/// Opens the desktop's own keyboard-shortcut settings (where portal shortcuts are assigned).
pub fn open_shortcut_settings() -> anyhow::Result<()> {
    #[cfg(target_os = "linux")]
    {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase();
        let candidates: &[(&str, &[&str])] = if desktop.contains("KDE") {
            &[("systemsettings", &["kcm_keys"]), ("kcmshell6", &["kcm_keys"])]
        } else if desktop.contains("GNOME") {
            &[("gnome-control-center", &["keyboard"])]
        } else {
            &[("systemsettings", &["kcm_keys"]), ("gnome-control-center", &["keyboard"])]
        };
        for (cmd, args) in candidates {
            if crate::outside::command(cmd).args(*args).spawn().is_ok() {
                return Ok(());
            }
        }
        anyhow::bail!("couldn't find your desktop's shortcut settings")
    }
    #[cfg(target_os = "macos")]
    {
        crate::macos::system::open_url("x-apple.systempreferences:com.apple.Keyboard-Settings.extension")
    }
    #[cfg(target_os = "windows")]
    {
        Ok(())
    }
}

/// The first name of the person this computer account belongs to, when the system knows it.
pub fn first_name() -> String {
    let full = full_name().unwrap_or_default();
    let first = full.split([' ', ',']).next().unwrap_or_default();
    // "root", "user", "admin": accounts, not people.
    let person = first.chars().next().is_some_and(char::is_uppercase) && !["Administrator", "Admin", "User", "Guest"].contains(&first);
    if person { first.to_string() } else { String::new() }
}

#[cfg(target_os = "macos")]
fn full_name() -> Option<String> {
    Some(objc2_foundation::NSFullUserName().to_string())
}

#[cfg(target_os = "linux")]
fn full_name() -> Option<String> {
    let user = std::env::var("USER").ok()?;
    let accounts = std::fs::read_to_string("/etc/passwd").ok()?;
    let fields: Vec<&str> = accounts.lines().map(|l| l.split(':').collect::<Vec<_>>()).find(|f| f.first() == Some(&user.as_str()))?;
    Some(fields.get(4)?.split(',').next()?.to_string())
}

#[cfg(target_os = "windows")]
fn full_name() -> Option<String> {
    const NAME_DISPLAY: i32 = 3;
    #[link(name = "secur32")]
    extern "system" {
        fn GetUserNameExW(format: i32, name: *mut u16, size: *mut u32) -> u8;
    }
    let mut name = [0u16; 256];
    let mut size = name.len() as u32;
    // SAFETY: the buffer holds `size` characters; the call writes at most that many.
    let ok = unsafe { GetUserNameExW(NAME_DISPLAY, name.as_mut_ptr(), &mut size) } != 0;
    ok.then(|| String::from_utf16_lossy(&name[..size as usize]))
}

/// Keeps the computer from going to sleep by itself until it is dropped.
#[must_use]
pub struct Awake {
    #[cfg(target_os = "linux")]
    _session: Option<zbus::blocking::Connection>,
}

/// Call and drop it on the same thread.
pub fn keep_awake(reason: &'static str) -> Awake {
    #[cfg(target_os = "macos")]
    {
        crate::macos::system::keep_awake(Some(reason));
        Awake {}
    }
    #[cfg(target_os = "windows")]
    {
        let _ = reason;
        sleep_state(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        Awake {}
    }
    #[cfg(target_os = "linux")]
    {
        // The desktop drops the request when the connection closes.
        let ask = || -> zbus::Result<zbus::blocking::Connection> {
            let session = zbus::blocking::Connection::session()?;
            session.call_method(
                Some("org.freedesktop.ScreenSaver"),
                "/org/freedesktop/ScreenSaver",
                Some("org.freedesktop.ScreenSaver"),
                "Inhibit",
                &("OpenDictate", reason),
            )?;
            Ok(session)
        };
        Awake { _session: ask().map_err(|e| log::info!("the desktop can't be kept awake: {e}")).ok() }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        crate::macos::system::keep_awake(None);
        #[cfg(target_os = "windows")]
        sleep_state(ES_CONTINUOUS);
    }
}

#[cfg(target_os = "windows")]
const ES_CONTINUOUS: u32 = 0x8000_0000;
#[cfg(target_os = "windows")]
const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;

#[cfg(target_os = "windows")]
fn sleep_state(flags: u32) {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }
    // SAFETY: takes flags only; applies to the calling thread.
    unsafe { SetThreadExecutionState(flags) };
}
