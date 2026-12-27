//! Programs that aren't part of OpenDictate, and pages in the browser.
//!
//! An AppImage has every program that is started from it use the libraries it brings along. They
//! are older than those of a current system, whose own programs don't run with them: no page opens,
//! nobody is asked for the password, and after an update the new version doesn't start.

#[cfg(any(target_os = "linux", test))]
use std::ffi::OsString;
use std::{ffi::OsStr, process::Command};

use anyhow::Result;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

/// To start a program of the system's.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    // Not every distribution has the few small ones that are asked for, and then those that come along will do.
    #[cfg(target_os = "linux")]
    let program = brought_along(program.as_ref()).unwrap_or_else(|| program.as_ref().to_owned());
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(target_os = "linux")]
    for (name, value) in changes() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command
}

/// Where a program is that the computer doesn't have, and the AppImage has.
#[cfg(target_os = "linux")]
fn brought_along(name: &OsStr) -> Option<OsString> {
    use std::path::Path;
    if Path::new(name).components().count() != 1 {
        return None;
    }
    let ours = crate::appimage::brought(Path::new(name)).filter(|p| p.is_file())?;
    let theirs = std::env::split_paths(&std::env::var_os("PATH")?).any(|dir| dir.join(name).is_file());
    (!theirs).then(|| ours.into_os_string())
}

/// Opens a page in the browser.
pub fn open_url(app: &AppHandle, url: &str) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        use std::{os::unix::process::CommandExt, process::Stdio};
        let mut open = command("xdg-open");
        open.arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // It may end up being the browser itself, which stays when OpenDictate is stopped.
        if let Ok(mut child) = open.process_group(0).spawn() {
            std::thread::spawn(move || child.wait());
            return Ok(());
        }
    }
    Ok(app.opener().open_url(url, None::<&str>)?)
}

/// From here on, what is started has nothing to do with this AppImage any more: that is the next
/// version of OpenDictate, and nothing else.
#[cfg(target_os = "linux")]
pub fn leave() {
    for (name, value) in changes() {
        match value {
            Some(value) => std::env::set_var(name, value),
            None => std::env::remove_var(name),
        }
    }
}

#[cfg(target_os = "linux")]
static OURS: parking_lot::Mutex<Vec<&str>> = parking_lot::Mutex::new(Vec::new());

/// Sets a variable that is only meant for OpenDictate and its own windows, unless the user has set it.
#[cfg(target_os = "linux")]
pub fn set_for_us(name: &'static str, value: &str) {
    if std::env::var_os(name).is_none() {
        std::env::set_var(name, value);
        OURS.lock().push(name);
    }
}

/// Variables that have to have another value for programs of the system's, or none.
#[cfg(target_os = "linux")]
fn changes() -> Vec<(OsString, Option<String>)> {
    let place = std::env::var("APPDIR").unwrap_or_default();
    let mut changes = if place.is_empty() { Vec::new() } else { without(&place, std::env::vars_os()) };
    changes.extend(OURS.lock().iter().map(|name| (name.into(), None)));
    changes
}

/// `place`: where the AppImage is mounted. Most of these variables are lists, and what was in them
/// before comes after it.
#[cfg(any(target_os = "linux", test))]
fn without(place: &str, vars: impl Iterator<Item = (OsString, OsString)>) -> Vec<(OsString, Option<String>)> {
    vars.filter_map(|(name, value)| {
        if ["APPDIR", "APPIMAGE", "ARGV0", "OWD", "GST_REGISTRY_1_0", "GST_REGISTRY_FORK"].iter().any(|own| name == *own) {
            return Some((name, None));
        }
        let parts = value.to_str()?.split(':');
        if !parts.clone().any(|p| p.starts_with(place)) {
            return None;
        }
        // An empty part would be the current folder.
        let rest: Vec<&str> = parts.filter(|p| !p.is_empty() && !p.starts_with(place)).collect();
        Some((name, Some(rest.join(":")).filter(|r| !r.is_empty())))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_programs_get_what_they_had_before_the_appimage() {
        // As it is on a desktop, but shorter.
        let vars = [
            ("APPDIR", "/tmp/.mount_OpenDi1"),
            ("APPIMAGE", "/home/ada/OpenDictate.AppImage"),
            ("ARGV0", "OpenDictate.AppImage"),
            ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/user/1000/bus"),
            ("GDK_PIXBUF_MODULE_FILE", "/tmp/.mount_OpenDi1//usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache"),
            ("GST_REGISTRY_FORK", "no"),
            ("HOME", "/home/ada"),
            ("LD_LIBRARY_PATH", "/tmp/.mount_OpenDi1/usr/lib/:/tmp/.mount_OpenDi1/usr/lib64/:"),
            ("PATH", "/tmp/.mount_OpenDi1/usr/bin/:/tmp/.mount_OpenDi1/bin/:/home/ada/bin:/usr/bin"),
            ("PYTHONHOME", "/tmp/.mount_OpenDi1/usr/"),
            ("XDG_DATA_DIRS", "/tmp/.mount_OpenDi1/usr/share/:/usr/share:/usr/share/gnome:/usr/local/share/"),
        ];
        let changes = without("/tmp/.mount_OpenDi1", vars.iter().map(|(n, v)| (n.into(), v.into())));
        let expected = [
            ("APPDIR", None),
            ("APPIMAGE", None),
            ("ARGV0", None),
            ("GDK_PIXBUF_MODULE_FILE", None),
            ("GST_REGISTRY_FORK", None),
            ("LD_LIBRARY_PATH", None),
            ("PATH", Some("/home/ada/bin:/usr/bin")),
            ("PYTHONHOME", None),
            ("XDG_DATA_DIRS", Some("/usr/share:/usr/share/gnome:/usr/local/share/")),
        ];
        assert_eq!(changes, expected.map(|(n, v)| (OsString::from(n), v.map(String::from))));
    }

    #[test]
    fn libraries_of_the_users_own_stay() {
        let vars = [("LD_LIBRARY_PATH", "/tmp/.mount_OpenDi1/usr/lib/:/opt/cuda/lib")];
        let changes = without("/tmp/.mount_OpenDi1", vars.iter().map(|(n, v)| (n.into(), v.into())));
        assert_eq!(changes, [("LD_LIBRARY_PATH".into(), Some("/opt/cuda/lib".to_string()))]);
    }
}
