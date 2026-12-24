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
    if let Err(e) = written.and_then(|()| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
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
        fs::write(&path, "not json").unwrap();
        assert_eq!(read_json::<Vec<i32>>(&path), None);
        let _ = fs::remove_dir_all(dir);
    }
}
