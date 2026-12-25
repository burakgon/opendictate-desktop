//! Small helpers for the JSON files OpenDictate keeps.

use std::{fs, io, path::Path};

use serde::Serialize;

/// Replaces `path` in one step, readable only by the user: these files hold keys, tokens and
/// what people said. A crash or a full disk leaves the previous version in place.
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let tmp = path.with_file_name(name);
    let written = (|| {
        use io::Write;
        let mut file = private(&tmp)?;
        file.write_all(bytes)?;
        file.sync_data()
    })();
    if let Err(e) = written.and_then(|()| replace(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Puts one file in the place of another.
pub fn replace(from: &Path, to: &Path) -> io::Result<()> {
    let mut patience = if cfg!(windows) { 8 } else { 0 };
    loop {
        match fs::rename(from, to) {
            // On Windows, virus scanners and indexers hold on to new files for a moment.
            Err(e) if patience > 0 && (e.kind() == io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(32 | 33))) => {
                patience -= 1;
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            done => return done,
        }
    }
}

/// Replaces a file of the user's, or creates it, in one step.
pub fn write_shared(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(".tmp");
    let tmp = path.with_file_name(name);
    fs::write(&tmp, bytes).and_then(|()| replace(&tmp, path)).inspect_err(|_| drop(fs::remove_file(&tmp)))
}

/// How many bytes there is room for where `path` is.
pub fn room(path: &Path) -> Option<u64> {
    #[cfg(target_os = "macos")]
    return crate::macos::system::room(path);
    #[cfg(target_os = "linux")]
    return rustix::fs::statvfs(path).ok().map(|d| d.f_bavail * d.f_frsize);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut room = 0;
        // SAFETY: the path ends with a zero, and the other two answers may be left out.
        let known = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(path.as_ptr(), &mut room, std::ptr::null_mut(), std::ptr::null_mut()) };
        (known != 0).then_some(room)
    }
}

/// A short name for some data: the same one for the same data, and never for anything else.
pub fn digest(data: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, data).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// Creates (or empties) a file only the user can read.
pub fn private(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

pub fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    write_private(path, &serde_json::to_vec(value)?)
}

pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let text = fs::read(path).ok()?;
    serde_json::from_slice(&text).map_err(|e| log::warn!("{}: {e}", path.display())).ok()
}

pub fn now_secs() -> u64 {
    crate::history::now_ms() / 1000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_files_atomically_and_privately() {
        let dir = std::env::temp_dir().join(format!("od-files-{}-{}", std::process::id(), crate::history::now_ms()));
        let path = dir.join("deep/data.json");
        write_json(&path, &vec![1, 2, 3]).unwrap();
        write_json(&path, &vec![4]).unwrap();
        assert_eq!(read_json::<Vec<i32>>(&path), Some(vec![4]));
        assert_eq!(fs::read_dir(dir.join("deep")).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert_eq!(&digest(b"abc")[..16], "ba7816bf8f01cfea");
        let note = dir.join("notes/a.md");
        write_shared(&note, b"one").unwrap();
        write_shared(&note, b"two").unwrap();
        assert_eq!((fs::read(&note).unwrap(), fs::read_dir(dir.join("notes")).unwrap().count()), (b"two".to_vec(), 1));
        fs::write(&path, "not json").unwrap();
        assert_eq!(read_json::<Vec<i32>>(&path), None);
        assert!(room(&dir).unwrap() > 1_000_000);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(room(&dir), None);
    }
}
