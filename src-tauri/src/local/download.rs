//! Fetching a model: hundreds of megabytes, so it goes on where it stopped, and nothing is used
//! before it is all there and is what it should be.

use std::{
    fs,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use anyhow::{bail, Result};
use ring::digest::{Context, SHA256};

use crate::providers::Unreachable;

const HINT: &str = "Check your internet connection.";
/// So many times in a row nothing arrived.
const ATTEMPTS: u32 = 6;
/// Bytes that stay free on the disk. Others need some as well, above all a recording that is going
/// on. When they have used half of it in the meantime, a download ends.
const SPARE: u64 = 1_000_000_000;
/// After so many bytes it looks again how much room there is.
const LOOK: u64 = if cfg!(test) { 50_000 } else { 50_000_000 };

/// Where a file is kept until it is complete.
pub fn unfinished(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    path.with_file_name(name)
}

/// What a file has to be.
#[derive(Clone, Copy)]
pub struct Wanted<'a> {
    pub url: &'a str,
    pub size: u64,
    pub sha256: &'a str,
    /// How many bytes there is room for where it goes, if that is known.
    pub room: &'a (dyn Fn() -> Option<u64> + Sync),
}

impl Wanted<'_> {
    /// Whether what is `missing` fits onto the disk, and leaves enough for others.
    fn fits(&self, missing: u64, enough: u64) -> Result<()> {
        match (self.room)() {
            Some(room) if room < missing + enough => {
                let more = (missing + SPARE - room).div_ceil(100_000_000) as f32 / 10.0;
                Err(GivenUp(format!("There isn't enough room on the disk. It takes {more:.1} GB more.")).into())
            }
            _ => Ok(()),
        }
    }
}

/// Why a download can't be finished. Before something is done about it, it would end the same way
/// again, and may take just as long.
#[derive(Debug)]
pub struct GivenUp(pub String);

impl std::fmt::Display for GivenUp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GivenUp {}

fn damaged() -> anyhow::Error {
    GivenUp("What was downloaded is damaged. Try again.".into()).into()
}

/// Downloads to `path`. `progress` hears how much is there; once `stop` is set, it ends, and what
/// has arrived so far is kept for the next time. Returns whether it is complete.
pub async fn fetch(http: &reqwest::Client, want: Wanted<'_>, path: &Path, stop: &AtomicBool, progress: impl Fn(u64)) -> Result<bool> {
    let part = unfinished(path);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let (mut hash, mut there) = {
        let part = part.clone();
        tokio::task::spawn_blocking(move || begun(&part)).await?
    };
    if there > want.size {
        fs::remove_file(&part)?;
        (hash, there) = (Context::new(&SHA256), 0);
    }
    if there < want.size {
        want.fits(want.size - there, SPARE)?;
    }
    let mut file = fs::OpenOptions::new().create(true).truncate(false).write(true).open(&part)?;
    file.seek(SeekFrom::End(0))?;
    let mut attempt = 0;
    while there < want.size {
        progress(there);
        let before = there;
        let lost = match more(http, want, &mut file, &mut hash, &mut there, stop, &progress).await {
            Ok(()) if there >= want.size => break,
            Ok(()) => Unreachable::broke_off("huggingface.co").into(),
            Err(e) => e,
        };
        if stop.load(Ordering::Relaxed) {
            return Ok(false);
        }
        attempt = if there > before { 1 } else { attempt + 1 };
        if attempt >= ATTEMPTS || !crate::providers::passing(&lost) {
            return Err(lost);
        }
        log::warn!("{}: {lost:#}; going on in a moment", want.url);
        tokio::time::sleep(pause(attempt)).await;
    }
    progress(want.size);
    file.sync_all()?;
    drop(file);
    let found: String = hash.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    if there != want.size || found != want.sha256 {
        fs::remove_file(&part)?;
        return Err(damaged());
    }
    crate::files::replace(&part, path)?;
    Ok(true)
}

fn pause(attempt: u32) -> Duration {
    Duration::from_millis(if cfg!(test) { 5 } else { 700 }) * attempt * attempt
}

/// What is there already.
fn begun(part: &Path) -> (Context, u64) {
    let (mut hash, mut there) = (Context::new(&SHA256), 0);
    let Ok(mut file) = fs::File::open(part) else { return (hash, there) };
    let mut buffer = vec![0; 1 << 20];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => return (hash, there),
            Ok(n) => {
                hash.update(&buffer[..n]);
                there += n as u64;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            // Better from the beginning than something wrong.
            Err(_) => return (Context::new(&SHA256), u64::MAX),
        }
    }
}

/// Adds what the server sends to what is there.
async fn more(
    http: &reqwest::Client,
    want: Wanted<'_>,
    file: &mut fs::File,
    hash: &mut Context,
    there: &mut u64,
    stop: &AtomicBool,
    progress: &impl Fn(u64),
) -> Result<()> {
    let who = "huggingface.co";
    let lost = |e: &reqwest::Error| anyhow::Error::from(Unreachable::new(who, HINT, e));
    let mut request = http.get(want.url);
    if *there > 0 {
        request = request.header("Range", format!("bytes={there}-"));
    }
    // Silence for that long means that nothing more will come.
    let quiet = Duration::from_secs(30);
    let mut answer = match tokio::time::timeout(quiet, request.send()).await {
        Ok(a) => a.map_err(|e| lost(&e))?,
        Err(_) => return Err(Unreachable::broke_off(who).into()),
    };
    let status = answer.status();
    if !status.is_success() {
        return Err(crate::providers::refused(who, status.as_u16(), &answer.text().await.unwrap_or_default()).into());
    }
    let goes_on = *there > 0 && status.as_u16() == 206;
    let page = answer.headers().get("content-type").is_some_and(|t| t.to_str().is_ok_and(|t| t.starts_with("text/html")));
    if page || answer.content_length().is_some_and(|n| n != want.size - if goes_on { *there } else { 0 }) {
        bail!("Something else than the model arrived. Does your network ask you to sign in, or does it block huggingface.co?");
    }
    if *there > 0 && !goes_on {
        // It doesn't go on where we stopped.
        file.set_len(0)?;
        file.rewind()?;
        (*hash, *there) = (Context::new(&SHA256), 0);
    }
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let bytes = match tokio::time::timeout(quiet, answer.chunk()).await {
            Ok(Ok(Some(bytes))) => bytes,
            Ok(Ok(None)) => return Ok(()),
            Ok(Err(e)) => return Err(lost(&e)),
            Err(_) => return Err(Unreachable::broke_off(who).into()),
        };
        let before = *there;
        *there += bytes.len() as u64;
        if *there > want.size {
            let _ = file.set_len(0);
            return Err(damaged());
        }
        if let Err(e) = file.write_all(&bytes) {
            return Err(match e.kind() {
                io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
                    // Nothing on this computer can go on like that.
                    let _ = file.set_len(0);
                    GivenUp("There isn't enough room on the disk.".into()).into()
                }
                _ => e.into(),
            });
        }
        hash.update(&bytes);
        progress(*there);
        if *there / LOOK > before / LOOK {
            want.fits(want.size - *there, SPARE / 2)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicU64, AtomicUsize},
        Arc,
    };

    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    use super::*;

    fn folder() -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        std::env::temp_dir().join(format!("od-download-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)))
    }

    fn data() -> Vec<u8> {
        (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect()
    }

    /// Sends no more than `at_once` bytes, then hangs up. Counts how often it was asked.
    async fn server(data: Vec<u8>, at_once: usize, ranges: bool) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/model.gguf", listener.local_addr().unwrap());
        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                count.fetch_add(1, Ordering::Relaxed);
                let mut head = Vec::new();
                let mut byte = [0];
                while !head.ends_with(b"\r\n\r\n") && stream.read_exact(&mut byte).await.is_ok() {
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head).to_lowercase();
                let from = head.lines().find_map(|l| l.strip_prefix("range: bytes=")?.trim_end_matches('-').parse::<usize>().ok()).filter(|_| ranges);
                let rest = &data[from.unwrap_or(0)..];
                let status = if from.is_some() { "206 Partial Content" } else { "200 OK" };
                let _ = stream.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n", rest.len()).as_bytes()).await;
                let _ = stream.write_all(&rest[..rest.len().min(at_once)]).await;
                let _ = stream.shutdown().await;
            }
        });
        (url, asked)
    }

    #[tokio::test]
    async fn goes_on_where_it_stopped() {
        let (data, dir) = (data(), folder());
        let (url, asked) = server(data.clone(), 70_000, true).await;
        let sha256 = crate::files::digest(&data);
        let want = Wanted { url: &url, size: data.len() as u64, sha256: &sha256, room: &|| None };
        let path = dir.join("model.gguf");
        let most = AtomicU64::new(0);
        assert!(fetch(&crate::providers::client(), want, &path, &AtomicBool::new(false), |n| _ = most.fetch_max(n, Ordering::Relaxed)).await.unwrap());
        assert_eq!(fs::read(&path).unwrap(), data);
        assert_eq!((asked.load(Ordering::Relaxed), most.load(Ordering::Relaxed)), (3, want.size));
        assert!(!unfinished(&path).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn can_be_stopped_and_begun_again() {
        let (data, dir) = (data(), folder());
        let (url, _) = server(data.clone(), usize::MAX, true).await;
        let sha256 = crate::files::digest(&data);
        let want = Wanted { url: &url, size: data.len() as u64, sha256: &sha256, room: &|| None };
        let (path, stop) = (dir.join("model.gguf"), AtomicBool::new(false));
        // Stops as soon as something has arrived.
        let done = fetch(&crate::providers::client(), want, &path, &stop, |n| stop.store(n > 0, Ordering::Relaxed)).await.unwrap();
        let there = fs::metadata(unfinished(&path)).unwrap().len();
        assert!(!done && !path.exists() && there > 0);
        assert!(fetch(&crate::providers::client(), want, &path, &AtomicBool::new(false), |_| {}).await.unwrap());
        assert_eq!(fs::read(&path).unwrap(), data);
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn begins_anew_where_the_server_can_t_go_on() {
        let (data, dir) = (data(), folder());
        let (url, _) = server(data.clone(), usize::MAX, false).await;
        let sha256 = crate::files::digest(&data);
        let want = Wanted { url: &url, size: data.len() as u64, sha256: &sha256, room: &|| None };
        let path = dir.join("model.gguf");
        fs::create_dir_all(&dir).unwrap();
        fs::write(unfinished(&path), b"something else").unwrap();
        assert!(fetch(&crate::providers::client(), want, &path, &AtomicBool::new(false), |_| {}).await.unwrap());
        assert_eq!(fs::read(&path).unwrap(), data);
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn takes_nothing_that_isn_t_what_it_should_be() {
        let (data, dir) = (data(), folder());
        let (url, _) = server(data.clone(), usize::MAX, true).await;
        let other = crate::files::digest(b"something else");
        let want = Wanted { url: &url, size: data.len() as u64, sha256: &other, room: &|| None };
        let path = dir.join("model.gguf");
        let error = fetch(&crate::providers::client(), want, &path, &AtomicBool::new(false), |_| {}).await.unwrap_err();
        assert!(error.to_string().contains("damaged") && error.is::<GivenUp>(), "{error}");
        assert!(!path.exists() && !unfinished(&path).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn leaves_room_for_others() {
        let (data, dir) = (data(), folder());
        let (url, asked) = server(data.clone(), usize::MAX, true).await;
        let sha256 = crate::files::digest(&data);
        let size = data.len() as u64;
        let path = dir.join("model.gguf");
        let begin = |room: &'static (dyn Fn() -> Option<u64> + Sync)| {
            let (want, path) = (Wanted { url: &url, size, sha256: &sha256, room }, &path);
            async move { fetch(&crate::providers::client(), want, path, &AtomicBool::new(false), |_| {}).await }
        };
        let error = begin(&|| Some(SPARE)).await.unwrap_err();
        assert!(error.is::<GivenUp>() && error.to_string().ends_with("It takes 0.1 GB more."), "{error}");
        assert_eq!((asked.load(Ordering::Relaxed), unfinished(&path).exists()), (0, false));
        // Something else has filled the disk since it began.
        static LEFT: AtomicU64 = AtomicU64::new(SPARE * 2);
        let error = begin(&|| Some(LEFT.fetch_min(SPARE / 3, Ordering::Relaxed))).await.unwrap_err();
        assert!(error.is::<GivenUp>() && error.to_string().ends_with("It takes 0.7 GB more."), "{error}");
        let there = fs::metadata(unfinished(&path)).unwrap().len();
        assert!((LOOK..size).contains(&there), "{there}");
        // It goes on from there.
        assert!(begin(&|| Some(SPARE * 2)).await.unwrap());
        assert_eq!(fs::read(&path).unwrap(), data);
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn says_why_it_can_t() {
        let dir = folder();
        let base = crate::testing::serve(|_, _| (404, "text/plain", "Entry not found".into())).await;
        let want = Wanted { url: &base, size: 10, sha256: "", room: &|| None };
        let error = fetch(&crate::providers::client(), want, &dir.join("m.gguf"), &AtomicBool::new(false), |_| {}).await.unwrap_err();
        assert!(error.to_string().contains("huggingface.co"), "{error}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn knows_a_web_page_from_a_model() {
        let dir = folder();
        let path = dir.join("m.gguf");
        fs::create_dir_all(&dir).unwrap();
        fs::write(unfinished(&path), b"the beginning").unwrap();
        for (kind, text) in [("text/html; charset=utf-8", "Sign in to the hotel's network"), ("text/plain", "blocked")] {
            let base = crate::testing::serve(move |_, _| (200, kind, text.into())).await;
            let want = Wanted { url: &base, size: 5000, sha256: "", room: &|| None };
            let error = fetch(&crate::providers::client(), want, &path, &AtomicBool::new(false), |_| {}).await.unwrap_err();
            assert!(error.to_string().contains("ask you to sign in"), "{error}");
        }
        // What has arrived before is still good.
        assert_eq!(fs::read(unfinished(&path)).unwrap(), b"the beginning");
        fs::remove_dir_all(dir).unwrap();
    }
}
