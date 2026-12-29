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

/// Asks for a macOS privacy permission (`accessibility`, `microphone` or `system_audio`): shows the system
/// prompt the first time, and opens the matching System Settings pane once the user has answered.
#[cfg(target_os = "macos")]
pub fn request_permission(kind: &str) -> anyhow::Result<()> {
    use crate::macos::{permissions, system_audio};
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
        "system_audio" => match system_audio::permission() {
            "undetermined" => {
                system_audio::request_permission(|_| ());
                Ok(())
            }
            "denied" => permissions::open_privacy_pane("system_audio"),
            _ => Ok(()),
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

/// The entry in the menu of applications. Without one, the desktop doesn't know whose the window is, and the portals
/// don't know who asks. An AppImage has none until it makes it.
#[cfg(target_os = "linux")]
pub fn ensure_desktop_entry() {
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    const ID: &str = crate::hotkeys::portal_backend::APP_ID;
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return };
    let share = std::env::var_os("XDG_DATA_HOME").map_or_else(|| home.join(".local/share"), PathBuf::from);
    let entries = share.join("applications");
    let mounted = std::env::var("APPDIR").ok().filter(|d| !d.is_empty());
    let of_the_system: Vec<PathBuf> = std::env::var("XDG_DATA_DIRS")
        .unwrap_or_else(|_| "/usr/local/share:/usr/share".into())
        .split(':')
        .filter(|d| !d.is_empty() && !mounted.as_ref().is_some_and(|m| d.starts_with(m)))
        .map(|d| Path::new(d).join("applications"))
        .collect();
    let there = |name: &str| of_the_system.iter().any(|d| d.join(name).exists());
    let read = |file: &Path| fs::read_to_string(file).unwrap_or_default();
    // Says whether something is there now that wasn't before.
    let write = |file: &Path, bytes: &[u8]| {
        if fs::read(file).is_ok_and(|now| now == bytes) {
            return false;
        }
        let _ = file.parent().map(fs::create_dir_all);
        fs::write(file, bytes).inspect_err(|e| log::warn!("{}: {e}", file.display())).is_ok()
    };

    let ours = entries.join(format!("{ID}.desktop"));
    let appimage = crate::appimage::file();
    if appimage.is_none() && there(&format!("{ID}.desktop")) {
        if read(&ours).contains(MADE_BY_US) {
            let _ = fs::remove_file(&ours);
        }
        return;
    }
    // Until 0.5 there were packages. While one is still installed, the menu would have two of them.
    const OF_PACKAGES: [&str; 2] = ["OpenDictate.desktop", "opendictate.desktop"];
    for name in OF_PACKAGES {
        let shade = entries.join(name);
        if appimage.is_some() && there(name) && !shade.exists() {
            write(&shade, format!("[Desktop Entry]\nType=Application\nName=OpenDictate\nHidden=true\n{MADE_BY_US}\n").as_bytes());
        } else if !there(name) && read(&shade).contains(MADE_BY_US) {
            let _ = fs::remove_file(&shade);
        }
    }
    if ours.exists() && !read(&ours).contains(MADE_BY_US) {
        return;
    }

    let Some(program) = appimage.clone().or_else(|| std::env::current_exe().ok()) else { return };
    let program = program.display().to_string();
    // Somebody else may have made one already: a program that looks after AppImages, or a package.
    let others = fs::read_dir(&entries).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| *p != ours && p.extension().is_some_and(|e| e == "desktop"));
    let known = if appimage.is_some() { others.map(|p| read(&p)).any(|t| t.contains(&program) && is_in_the_menu(&t)) } else { OF_PACKAGES.iter().any(|name| there(name)) };
    write(&ours, entry(&program, ID, known).as_bytes());
    let icons: [(&str, &[u8]); 7] = [
        ("16x16", include_bytes!("../icons/16x16.png")),
        ("24x24", include_bytes!("../icons/24x24.png")),
        ("32x32", include_bytes!("../icons/32x32.png")),
        ("48x48", include_bytes!("../icons/48x48.png")),
        ("64x64", include_bytes!("../icons/64x64.png")),
        ("128x128", include_bytes!("../icons/128x128.png")),
        ("256x256", include_bytes!("../icons/128x128@2x.png")),
    ];
    let mut new = false;
    for (size, picture) in icons {
        new |= write(&share.join(format!("icons/hicolor/{size}/apps/{ID}.png")), picture);
    }
    // KDE keeps icons in memory, and would show the one of the version before until the next login. It is told before
    // the window comes: a window that is there already keeps its icon.
    if new {
        std::thread::spawn(|| {
            let told = zbus::blocking::Connection::session().and_then(|c| c.emit_signal(None::<&str>, "/KIconLoader", "org.kde.KIconLoader", "iconChanged", &(0i32,)));
            if let Err(e) = told {
                log::debug!("KDE wasn't told about the icon: {e}");
            }
        });
    }
}

#[cfg(any(target_os = "linux", test))]
const MADE_BY_US: &str = "X-OpenDictate-Generated=true";

/// Some are only there to open files with.
#[cfg(any(target_os = "linux", test))]
fn is_in_the_menu(entry: &str) -> bool {
    !entry.lines().any(|l| l.split_once('=').is_some_and(|(what, how)| ["NoDisplay", "Hidden"].contains(&what.trim()) && how.trim() == "true"))
}

#[cfg(any(target_os = "linux", test))]
fn entry(program: &str, id: &str, hidden: bool) -> String {
    let mut exec = String::from("\"");
    for c in program.chars() {
        match c {
            // Each backslash is there twice, as in every text of such a file.
            '"' | '`' | '$' => exec.extend(["\\\\", c.encode_utf8(&mut [0; 4])]),
            '\\' => exec.push_str("\\\\\\\\"),
            '%' => exec.push_str("%%"),
            c => exec.push(c),
        }
    }
    exec.push('"');
    let hidden = if hidden { "NoDisplay=true\n" } else { "" };
    let mut text = format!(
        "[Desktop Entry]\nType=Application\nName=OpenDictate\nGenericName=Dictation\nComment=Dictate into any app, and get the record of your meetings\n\
         Exec={exec} %U\nIcon={id}\nTerminal=false\nCategories=Utility;Accessibility;\nKeywords=dictation;speech;voice;transcription;meeting;notes;whisper;\n\
         StartupWMClass=opendictate\nActions=dictate;meeting;settings;\n{hidden}{MADE_BY_US}\n"
    );
    for (action, name, asks) in [("dictate", "Start Dictating", "toggle"), ("meeting", "Record Meeting", "meeting"), ("settings", "Settings", "show settings")] {
        text += &format!("\n[Desktop Action {action}]\nName={name}\nExec={exec} {asks}\n");
    }
    text
}

#[cfg(not(target_os = "linux"))]
pub fn ensure_desktop_entry() {}

/// Windows keeps icons in memory, and would go on showing the one of the version before: on the desktop, in the start
/// menu and on the taskbar. (OpenDictate says it itself because it does nothing when the installer does.)
#[cfg(target_os = "windows")]
pub fn tell_of_new_icon() {
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_FLUSH};
    // It waits until everybody has heard it, which nobody else has to.
    // SAFETY: this event comes without anything it would point to.
    std::thread::spawn(|| unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_FLUSH, std::ptr::null(), std::ptr::null()) });
}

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
        anyhow::bail!("couldn’t find your desktop’s shortcut settings")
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

/// How this computer writes the time of day: `12` with AM and PM, `24` up to 23:59, or the country whose clock it is
/// (`en-US`), where that is all it says.
pub fn clock() -> String {
    #[cfg(target_os = "linux")]
    {
        // GNOME's clock doesn't go by the country, but has a switch.
        if std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("GNOME")) {
            let said = crate::outside::command("gsettings").args(["get", "org.gnome.desktop.interface", "clock-format"]).output();
            match said.map(|s| String::from_utf8_lossy(&s.stdout).trim().to_string()).as_deref() {
                Ok("'12h'") => return "12".into(),
                Ok("'24h'") => return "24".into(),
                _ => {}
            }
        }
        let name = ["LC_ALL", "LC_TIME", "LANG"].iter().find_map(|v| std::env::var(v).ok().filter(|name| !name.is_empty()));
        name.and_then(|n| country(&n)).unwrap_or_else(|| "24".into())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let hours = if to_twelve(&time_format()) { "12" } else { "24" };
        hours.into()
    }
}

/// The hour alone, the way people write it here, or as the user has it in the settings.
#[cfg(target_os = "macos")]
fn time_format() -> String {
    use objc2_foundation::{ns_string, NSDateFormatter, NSLocale};
    NSDateFormatter::dateFormatFromTemplate_options_locale(ns_string!("j"), 0, Some(&NSLocale::currentLocale())).map(|f| f.to_string()).unwrap_or_default()
}

/// The way the clock beside the taskbar writes it.
#[cfg(target_os = "windows")]
fn time_format() -> String {
    use windows_sys::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SSHORTTIME};
    let mut format = [0u16; 80];
    // SAFETY: the buffer is as long as it says. Without a name it is about the user's own settings.
    let length = unsafe { GetLocaleInfoEx(std::ptr::null(), LOCALE_SSHORTTIME, format.as_mut_ptr(), format.len() as i32) };
    String::from_utf16_lossy(&format[..length.max(0) as usize])
}

/// Whether people print on US Letter here, and not on A4.
pub fn letter_paper() -> bool {
    #[cfg(target_os = "macos")]
    {
        // What replaces it came with macOS 14.
        #[allow(deprecated)]
        let country = objc2_foundation::NSLocale::currentLocale().countryCode().map(|c| c.to_string());
        matches!(country.as_deref(), Some("US" | "CA"))
    }
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Globalization::{GetLocaleInfoEx, LOCALE_IPAPERSIZE};
        let mut size = [0u16; 8];
        // SAFETY: the buffer is as long as it says. Without a name it is about the user's own settings.
        let length = unsafe { GetLocaleInfoEx(std::ptr::null(), LOCALE_IPAPERSIZE, size.as_mut_ptr(), size.len() as i32) };
        // The number of a paper size: 9 would be A4.
        length == 2 && size[0] == u16::from(b'1')
    }
    #[cfg(target_os = "linux")]
    {
        let name = ["LC_ALL", "LC_PAPER", "LANG"].iter().find_map(|v| std::env::var(v).ok().filter(|name| !name.is_empty()));
        name.and_then(|n| country(&n)).is_some_and(|c| c.ends_with("-US") || c.ends_with("-CA"))
    }
}

/// Whether the hours in `h:mm tt` go up to twelve. What is in quotation marks is only text: `HH 'h' mm`.
#[cfg(any(not(target_os = "linux"), test))]
fn to_twelve(format: &str) -> bool {
    format.split('\'').step_by(2).any(|part| part.contains(['h', 'K']))
}

/// `en_US.UTF-8` the way the web has it: `en-US`.
#[cfg(any(target_os = "linux", test))]
fn country(name: &str) -> Option<String> {
    let name = name.split(['.', '@']).next()?.replace('_', "-");
    let fine = name.split('-').all(|part| (2..=3).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric()));
    fine.then_some(name)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_an_entry_for_the_menu_of_applications() {
        let text = entry("/home/ada/.local/bin/opendictate", "io.example.App", false);
        assert!(text.starts_with("[Desktop Entry]\nType=Application\nName=OpenDictate\n"));
        assert!(text.contains("\nExec=\"/home/ada/.local/bin/opendictate\" %U\nIcon=io.example.App\n"));
        assert!(text.contains("\n[Desktop Action meeting]\nName=Record Meeting\nExec=\"/home/ada/.local/bin/opendictate\" meeting\n"));
        assert!(!text.contains("NoDisplay"));
        assert!(entry("/opt/od", "io.example.App", true).contains("\nNoDisplay=true\n"));
        // As the specification has it.
        assert!(entry(r#"/home/ada/$5 100% "a"\b"#, "x", false).contains(r#"Exec="/home/ada/\\$5 100%% \\"a\\"\\\\b" %U"#));
    }

    #[test]
    fn knows_how_the_clock_is_written() {
        for twelve in ["h:mm tt", "hh:mm tt", "tt h:mm", "h a", "h\u{202f}a", "aK時"] {
            assert!(to_twelve(twelve), "{twelve}");
        }
        for up_to_23 in ["HH:mm", "H:mm", "HH 'h' mm", "HH 'h'", "HH 'Uhr'", ""] {
            assert!(!to_twelve(up_to_23), "{up_to_23}");
        }
        assert_eq!(country("en_US.UTF-8").as_deref(), Some("en-US"));
        assert_eq!(country("de_DE@euro").as_deref(), Some("de-DE"));
        assert_eq!(country("tr").as_deref(), Some("tr"));
        for nowhere in ["C", "C.UTF-8", "POSIX", "", "en_\"; alert(1)", "en_US_x"] {
            assert_eq!(country(nowhere), None, "{nowhere}");
        }
        // Whatever this computer has, it can say.
        let clock = clock();
        assert!(clock == "12" || clock == "24" || cfg!(target_os = "linux") && country(&clock).is_some(), "{clock}");
    }

    #[test]
    fn only_counts_what_the_menu_shows() {
        assert!(is_in_the_menu(&entry("/opt/od", "x", false)) && !is_in_the_menu(&entry("/opt/od", "x", true)));
        assert!(!is_in_the_menu("[Desktop Entry]\nName=OpenDictate\nHidden = true\n") && is_in_the_menu("NoDisplay=false\n"));
    }
}
