//! On Linux, OpenDictate is one file with everything in it: an AppImage. It moves in where the user's other programs
//! are, takes the place of an older one, and works with the GTK and WebKit of the computer where those are as new as
//! the ones it brings along (see packaging/linux).

use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
pub use linux::*;

/// Whether it lies where things lie that were just downloaded, and that are thrown away one day. `folders`: what the
/// desktop calls them, in the user's language (`~/.config/user-dirs.dirs`).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn in_passing(file: &Path, home: &Path, folders: &str) -> bool {
    let Some(dir) = file.parent() else { return false };
    let named = |key: &str, usual: &str| {
        let written = folders.lines().find_map(|l| Some(l.trim().strip_prefix(key)?.strip_prefix('=')?.trim_matches('"')));
        match written {
            Some(path) => path.strip_prefix("$HOME").map_or_else(|| PathBuf::from(path), |rest| home.join(rest.trim_start_matches('/'))),
            None => home.join(usual),
        }
    };
    // A folder that isn't there is said to be the home folder, which has everything in it.
    let theirs = [named("XDG_DOWNLOAD_DIR", "Downloads"), named("XDG_DESKTOP_DIR", "Desktop")];
    dir == home
        || theirs.iter().any(|f| f != home && dir.starts_with(f))
        || ["/tmp", "/var/tmp", "/media", "/run/media", "/mnt"].iter().any(|f| dir.starts_with(f))
}

/// "NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  620.85  Release Build …" → 620
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn nvidia_driver(told: &str) -> Option<u32> {
    let mut words = told.lines().next()?.split_whitespace();
    words.find_map(|w| w.split_once('.').filter(|(_, rest)| rest.starts_with(|c: char| c.is_ascii_digit()))?.0.parse().ok())
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        env, fs, io,
        os::{
            fd::BorrowedFd,
            unix::{fs::PermissionsExt, process::CommandExt},
        },
        sync::atomic::{AtomicBool, Ordering},
        time::{Duration, Instant},
    };

    use rustix::fs::{access, Access};
    use zbus::{
        blocking::{connection, fdo::DBusProxy},
        names::BusName,
    };

    use super::*;
    use crate::{outside, updates::is_newer};

    const VERSION: &str = env!("CARGO_PKG_VERSION");

    /// Begins what is handed over with the rest of the arguments.
    pub const CLICKED: &str = "--clicked=";

    /// The file that runs, when it is one.
    pub fn file() -> Option<PathBuf> {
        // What is started from another AppImage, such as a terminal, inherits what that one was told.
        let place = fs::canonicalize(env::var_os("APPDIR")?).ok()?;
        if !env::current_exe().ok()?.starts_with(place) {
            return None;
        }
        env::var_os("APPIMAGE").map(PathBuf::from)
    }

    /// The first question of all, asked by packaging/linux/AppRun: are GTK and WebKit of this computer as new as the
    /// ones that come along, and can they play a meeting? They are all there, or OpenDictate would not have come so far.
    pub fn fits(least: &str) -> bool {
        let mut parts = least.split('.').map(|p| p.parse::<u32>().unwrap_or(u32::MAX));
        let least = (parts.next().unwrap_or(u32::MAX), parts.next().unwrap_or(0));
        let (major, minor, _) = webkit();
        (major, minor) >= least && plays_sound()
    }

    pub fn webkit() -> (u32, u32, u32) {
        use webkit2gtk::ffi::{webkit_get_major_version, webkit_get_micro_version, webkit_get_minor_version};
        // SAFETY: they return a number each, whatever else has been done.
        unsafe { (webkit_get_major_version(), webkit_get_minor_version(), webkit_get_micro_version()) }
    }

    /// WebKit leaves that to GStreamer, whose parts many a distribution installs one by one.
    fn plays_sound() -> bool {
        let Ok(maps) = fs::read_to_string("/proc/self/maps") else { return false };
        let library = maps.lines().filter_map(|l| l.split_whitespace().nth(5)).find(|p| p.contains("/libgstreamer-1.0.so"));
        let Some(dir) = library.and_then(|p| Path::new(p).parent()) else { return false };
        let has = |any: &[&str]| any.iter().any(|name| dir.join(format!("gstreamer-1.0/libgst{name}.so")).exists());
        has(&["playback"]) && has(&["audioparsers"]) && has(&["flac", "libav"]) && has(&["pulseaudio", "pipewire", "alsa"])
    }

    /// Before anything is opened: what there is to settle with the graphics card, and with other copies of OpenDictate.
    pub fn begin(args: &[String]) {
        draw_well();
        if let Some(file) = file() {
            keep_to_itself();
            move_in(&file, args);
        }
        meet(args);
    }

    /// WebKit and NVIDIA's driver don't get on by themselves: that of Debian and Ubuntu leaves all drawing to the
    /// processor then, a few pictures a second, and before 2.54.6 the desktop throws out the others, because they and
    /// the driver wait for each other's pictures in two ways at once. On X11 the others can't hand over a picture at
    /// all, and nothing would be seen. There, and with the drivers of old, it goes through the memory.
    fn draw_well() {
        let Some(driver) = fs::read_to_string("/proc/driver/nvidia/version").ok().and_then(|t| nvidia_driver(&t)) else { return };
        if driver < 555 || !crate::platform::on_wayland() {
            return outside::set_for_us("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1");
        }
        outside::set_for_us("WEBKIT_FORCE_DMABUF_RENDERER", "1");
        if webkit() < (2, 54, 6) {
            outside::set_for_us("__NV_DISABLE_EXPLICIT_SYNC", "1");
        }
    }

    /// The file stays mounted until nobody has a certain pipe open any more. Programs that are started from here, and
    /// may stay longer, don't get it.
    fn keep_to_itself() {
        let Ok(open) = fs::read_dir("/proc/self/fd") else { return };
        let open: Vec<i32> = open.flatten().filter_map(|f| f.file_name().to_str()?.parse().ok()).filter(|fd| *fd > 2).collect();
        for fd in open {
            // SAFETY: at worst it is the one the folder was read with, which is closed by now. That is only an error.
            let _ = rustix::io::fcntl_setfd(unsafe { BorrowedFd::borrow_raw(fd) }, rustix::io::FdFlags::CLOEXEC);
        }
    }

    /// Opened where it was downloaded to, it would be in the way there and be thrown away one day. It goes to where the
    /// user's other programs are, and goes on from there.
    fn move_in(file: &Path, args: &[String]) {
        let Some(home) = env::var_os("HOME").map(PathBuf::from) else { return };
        let config = env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
        let place = home.join(".local/bin/opendictate");
        if file == place || !in_passing(file, &home, &fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default()) {
            return;
        }
        let there = place.symlink_metadata().is_ok();
        let known = there.then(|| version_at(&place)).flatten();
        let stays = known.as_deref().is_some_and(|v| !is_newer(VERSION, v));
        // Somebody else's program of that name.
        if there && known.is_none() && !is_appimage(&place) {
            return;
        }
        if !stays {
            if let Err(e) = copy(file, &place) {
                eprintln!("OpenDictate can't be put into {}: {e}", place.display());
                return;
            }
        }
        // Only comes back when that didn't work. The folder it is in now goes with the file it was started from.
        let e = outside::command(&place).args(args).current_dir(home).exec();
        eprintln!("{} can't be started: {e}", place.display());
    }

    fn copy(file: &Path, place: &Path) -> io::Result<()> {
        put(place, |new| io::copy(&mut fs::File::open(file)?, new).map(|_| ()))
    }

    /// A newer version takes the place of the file that runs.
    pub fn replace(bytes: &[u8]) -> io::Result<()> {
        put(&place()?, |new| io::Write::write_all(new, bytes))
    }

    /// Where the file is that runs. Whoever has moved or deleted it since doesn't want another one there.
    pub fn place() -> io::Result<PathBuf> {
        fs::canonicalize(file().ok_or(io::ErrorKind::NotFound)?)
    }

    /// Whether the user may put another file in its place.
    pub fn may_replace(file: &Path) -> bool {
        // One that is gone is nobody's.
        let Ok(file) = fs::canonicalize(file) else { return true };
        file.parent().is_some_and(|dir| access(dir, Access::WRITE_OK | Access::EXEC_OK).is_ok())
    }

    /// Whatever happens meanwhile, one of the two is there, and whole.
    pub(super) fn put(place: &Path, write: impl FnOnce(&mut fs::File) -> io::Result<()>) -> io::Result<()> {
        let dir = place.parent().ok_or(io::ErrorKind::NotFound)?;
        fs::create_dir_all(dir)?;
        let new = dir.join(".opendictate.new");
        let written = fs::File::create(&new).and_then(|mut file| {
            write(&mut file)?;
            file.set_permissions(fs::Permissions::from_mode(0o755))?;
            file.sync_all()
        });
        written.and_then(|_| fs::rename(&new, place)).inspect_err(|_| {
            let _ = fs::remove_file(&new);
        })
    }

    fn version_at(program: &Path) -> Option<String> {
        let said = outside::command(program).arg("--version").output().ok()?;
        String::from_utf8_lossy(&said.stdout).trim().strip_prefix("opendictate ").map(String::from)
    }

    fn is_appimage(file: &Path) -> bool {
        use std::io::Read;
        let mut head = [0; 11];
        fs::File::open(file).and_then(|mut f| f.read_exact(&mut head)).is_ok() && head.starts_with(b"\x7fELF") && head.ends_with(b"AI\x02")
    }

    /// Where the one that runs can be reached (tauri-plugin-single-instance).
    const NAME: &str = "io.github.burakgon.OpenDictate.SingleInstance";
    const PATH: &str = "/io/github/burakgon/OpenDictate/SingleInstance";
    const INTERFACE: &str = "org.SingleInstance.DBus";

    /// An older one that runs is asked to end with this, unless it is needed just now. Then it shows its window.
    pub const MAKE_ROOM: &str = "make-room";

    static TOOK_OVER: AtomicBool = AtomicBool::new(false);

    /// Somebody has opened this one while an older one ran, which has made room.
    pub fn took_over() -> bool {
        TOOK_OVER.load(Ordering::Relaxed)
    }

    /// There is one OpenDictate at a time. The one that runs is told what this one was started for, which is quicker
    /// than getting ready for it. If somebody opens the window of a newer one, the older one makes room. It doesn't for
    /// anything else, such as a shortcut: somebody may be in the middle of a sentence, or of a meeting.
    fn meet(args: &[String]) {
        let Ok(bus) = connection::Builder::session().and_then(|b| b.method_timeout(Duration::from_secs(4)).build()) else { return };
        let Ok(desk) = DBusProxy::new(&bus) else { return };
        let Ok(name) = BusName::try_from(NAME) else { return };
        let Ok(other) = desk.get_connection_unix_process_id(name.clone()) else { return };
        let tell = |args: Vec<&str>| bus.call_method(Some(NAME), PATH, Some(INTERFACE), "ExecuteCallback", &(args, "/")).is_ok();
        let known = version_of(other);
        let older = file().is_some() && known.as_ref().is_none_or(|v| is_newer(VERSION, v));
        let opens = args.first().is_none_or(|a| ["show", "settings"].contains(&a.as_str()));
        if !older || !opens {
            // What the desktop has given to this one lets the window of the other come to the front.
            let token = env::var("XDG_ACTIVATION_TOKEN").or_else(|_| env::var("DESKTOP_STARTUP_ID")).map(|t| format!("{CLICKED}{t}")).ok();
            if tell(std::iter::once("opendictate").chain(args.iter().map(String::as_str)).chain(token.as_deref()).collect()) {
                std::process::exit(0);
            }
            return;
        }
        // Before 0.6 they only knew how to end.
        tell(vec!["opendictate", if known.is_some() { MAKE_ROOM } else { "quit" }]);
        let since = Instant::now();
        while desk.name_has_owner(name.clone()).unwrap_or(false) {
            if since.elapsed() > Duration::from_secs(10) {
                if known.is_some() {
                    std::process::exit(0);
                }
                return;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        TOOK_OVER.store(true, Ordering::Relaxed);
    }

    /// Which version runs. The packages there were before didn't say.
    fn version_of(process: u32) -> Option<String> {
        let program = fs::read_link(format!("/proc/{process}/exe")).ok()?;
        let version = fs::read_to_string(program.parent()?.parent()?.join("share/opendictate/version")).ok()?;
        Some(version.trim().to_string())
    }

    /// Where a library or a program is that comes along for computers that don't have it.
    pub fn brought(name: impl AsRef<Path>) -> Option<PathBuf> {
        let dir = PathBuf::from(file().and(env::var_os("APPDIR"))?);
        Some(dir.join("usr/lib/OpenDictate").join(name))
    }

    /// Whether GTK and WebKit are the ones that came along.
    pub fn on_its_own() -> bool {
        file().is_some() && env::var_os("LD_LIBRARY_PATH").is_some_and(|l| env::var_os("APPDIR").is_some_and(|d| l.to_string_lossy().starts_with(&*d.to_string_lossy())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_in_from_where_downloads_lie_and_stays_where_it_was_put() {
        let home = Path::new("/home/ada");
        let passes = |file: &str, folders: &str| in_passing(Path::new(file), home, folders);
        assert!(passes("/home/ada/Downloads/OpenDictate-x86_64.AppImage", ""));
        assert!(passes("/home/ada/Desktop/OpenDictate-x86_64.AppImage", ""));
        assert!(passes("/home/ada/OpenDictate-x86_64.AppImage", ""));
        assert!(passes("/tmp/OpenDictate-x86_64.AppImage", ""));
        assert!(passes("/run/media/ada/STICK/OpenDictate-x86_64.AppImage", ""));
        for chosen in ["/home/ada/Applications", "/home/ada/.local/bin", "/home/ada/AppImages", "/opt"] {
            assert!(!passes(&format!("{chosen}/OpenDictate-x86_64.AppImage"), ""), "{chosen}");
        }
        let turkish = "# This file is written by xdg-user-dirs-update\nXDG_DESKTOP_DIR=\"$HOME/Masaüstü\"\nXDG_DOWNLOAD_DIR=\"$HOME/İndirilenler\"\n";
        assert!(passes("/home/ada/İndirilenler/yeni/OpenDictate-x86_64.AppImage", turkish));
        assert!(!passes("/home/ada/Downloads/OpenDictate-x86_64.AppImage", turkish));
        // Without such a folder, it is the home folder, and that has everything in it.
        assert!(!passes("/home/ada/Applications/OpenDictate-x86_64.AppImage", "XDG_DOWNLOAD_DIR=\"$HOME/\"\nXDG_DESKTOP_DIR=\"$HOME\"\n"));
        assert!(passes("/data/downloads/OpenDictate-x86_64.AppImage", "XDG_DOWNLOAD_DIR=\"/data/downloads\"\n"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_replaces_what_is_the_users() {
        let home = std::env::temp_dir().join(format!("od-mine-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let file = home.join("OpenDictate.AppImage");
        std::fs::write(&file, "one").unwrap();
        assert!(may_replace(&file));
        std::fs::remove_dir_all(&home).unwrap();
        assert!(may_replace(&file));
        // Whoever is allowed everything may do this as well.
        assert!(rustix::fs::access("/usr/bin", rustix::fs::Access::WRITE_OK).is_ok() || !may_replace(Path::new("/usr/bin/env")));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_new_version_takes_its_place_whole_or_not_at_all() {
        use std::{
            fs,
            io::{ErrorKind, Write},
            os::unix::fs::PermissionsExt,
        };
        let dir = std::env::temp_dir().join(format!("od-place-{}", std::process::id()));
        let place = dir.join("bin/opendictate");
        put(&place, |f| f.write_all(b"old")).unwrap();
        assert_eq!(fs::metadata(&place).unwrap().permissions().mode() & 0o777, 0o755);
        assert!(put(&place, |f| f.write_all(b"half").and(Err(ErrorKind::StorageFull.into()))).is_err());
        assert_eq!(fs::read(&place).unwrap(), b"old");
        put(&place, |f| f.write_all(b"new")).unwrap();
        assert_eq!(fs::read(&place).unwrap(), b"new");
        assert_eq!(fs::read_dir(dir.join("bin")).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_the_version_of_nvidias_driver() {
        assert_eq!(nvidia_driver("NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  620.85  Release Build  (archlinux-builder@)\nGCC version:  gcc version 16.1.1\n"), Some(620));
        assert_eq!(nvidia_driver("NVRM version: NVIDIA UNIX x86_64 Kernel Module  535.183.01  Sun May 12 19:39:15 UTC 2024\n"), Some(535));
        assert_eq!(nvidia_driver(""), None);
    }
}
