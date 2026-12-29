//! Updates. OpenDictate looks for a newer version by itself, fetches it in the background, and puts it
//! in place while nobody is using it. Whoever has the window open then reads that it is ready.
//!
//! Every download is checked against the public key in `tauri.conf.json`. A copy that a package manager
//! brought is left to it, and only says that there is something newer.

use std::{path::PathBuf, sync::Arc, time::Duration};

use anyhow::{anyhow, bail, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update as Package, UpdaterExt};

use crate::{engine::Engine, files, history::now_ms, meetings::Meetings, providers::knowing_whom_to_trust};

const LATEST: &str = "https://github.com/burakgon/opendictate-desktop/releases/latest/download/latest.json";
const MINUTE: u64 = 60_000;
/// How often it looks for something newer.
const EVERY: u64 = 24 * 60 * MINUTE;
/// How long nobody has to have said anything before it starts again by itself.
const REST: u64 = 15 * MINUTE;
/// A start this soon after the end belongs to it.
const SOON: u64 = 3 * MINUTE;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// As far as anybody knows, there is nothing newer.
    Current,
    Looking,
    /// There is something newer, but it isn't here.
    Found,
    Fetching,
    /// It is here. It takes over with the next start.
    Ready,
    Installing,
}

/// What brings a newer version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// OpenDictate does.
    Itself,
    /// Whatever brought this one.
    Package,
    /// OpenDictate will, once it isn't run from the disk image it came in.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Moved,
}

/// All there is to know about newer versions, for the window.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Update {
    pub step: Step,
    pub way: Way,
    /// It can be put in place without anybody having to do something for it.
    pub quiet: bool,
    /// The newer version, and what is new in it.
    pub version: Option<String>,
    pub notes: Option<String>,
    /// How much of it is here, from 0 to 1.
    pub share: f32,
    /// Somebody wants it now, and doesn't just let it come.
    pub asked: bool,
    /// When there was an answer for the last time, in milliseconds since 1970.
    pub checked: Option<u64>,
    /// Why nothing came of it the last time.
    pub trouble: Option<String>,
    /// This version is new here, and nobody has looked at what is new in it.
    pub news: bool,
    /// The version that was here before the news. It is told for as long as this one runs.
    pub since: Option<String>,
}

/// The last version that took no note of having run.
const SILENT: &str = "0.5.3";

/// The version that brought the icon there is now.
#[cfg(any(target_os = "windows", test))]
const ICON_SINCE: &str = "0.6.0";

/// What is remembered from one start to the next.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// The version that ran last.
    ran: Option<String>,
    checked: Option<u64>,
    /// The version whose news nobody has looked at.
    news: Option<String>,
    /// The version that ran before there was any.
    since: Option<String>,
    back: Option<Back>,
}

/// It ended in order to start again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Back {
    at: u64,
    /// The window was closed, and stays so.
    pub hidden: bool,
    /// Where the window was.
    pub page: Option<String>,
    /// Somebody was asked whether to record the call that was going on.
    #[serde(default)]
    pub call: bool,
}

impl Kept {
    /// The version that ran last had another icon than this one.
    #[cfg(any(target_os = "windows", test))]
    fn has_another_icon(&self) -> bool {
        self.ran.as_ref().is_none_or(|ran| is_newer(ICON_SINCE, ran))
    }

    /// `known`: OpenDictate has been used on this computer before.
    fn begin(mut self, version: &str, known: bool, now: u64) -> (Self, Option<Back>) {
        let back = self.back.take().filter(|b| now.abs_diff(b.at) < SOON);
        let newer = match &self.ran {
            Some(ran) => is_newer(version, ran),
            None => known,
        };
        if newer {
            // What nobody has looked at is still new when another version follows.
            if self.news.is_none() {
                self.since = self.ran.take();
            }
            self.news = Some(version.into());
        }
        self.news = self.news.filter(|v| v == version);
        self.ran = Some(version.into());
        (self, back)
    }

    /// Whatever came after this version is new here.
    fn new_since(&self) -> Option<String> {
        self.news.as_ref().map(|_| self.since.clone().unwrap_or_else(|| SILENT.into()))
    }
}

pub struct Updates {
    app: AppHandle,
    http: reqwest::Client,
    path: PathBuf,
    kept: Mutex<Kept>,
    now: Mutex<Update>,
    /// What has been fetched, unless it is in place already.
    here: Mutex<Option<(Package, Vec<u8>)>>,
    /// One thing after the other.
    turn: tokio::sync::Mutex<()>,
    /// Where to go on when it has started again.
    page: Mutex<Option<String>>,
}

impl Updates {
    /// `known`: OpenDictate has been used on this computer before. Also tells whether it only ended to
    /// start again.
    pub fn new(app: &AppHandle, path: PathBuf, http: reqwest::Client, known: bool) -> (Arc<Self>, Option<Back>) {
        let version = env!("CARGO_PKG_VERSION");
        let kept = files::read_json::<Kept>(&path).unwrap_or_default();
        #[cfg(target_os = "windows")]
        if kept.has_another_icon() {
            crate::platform::tell_of_new_icon();
        }
        let (kept, back) = kept.begin(version, known, now_ms());
        let now = Update {
            step: Step::Current,
            way: way(),
            quiet: changes_quietly(),
            version: None,
            notes: None,
            share: 0.0,
            asked: false,
            checked: kept.checked,
            trouble: None,
            news: kept.news.is_some(),
            since: kept.new_since(),
        };
        let this = Self {
            app: app.clone(),
            http,
            path,
            kept: Mutex::new(kept),
            now: Mutex::new(now),
            here: Mutex::default(),
            turn: tokio::sync::Mutex::default(),
            page: Mutex::default(),
        };
        this.keep(|_| {});
        (Arc::new(this), back)
    }

    pub fn now(&self) -> Update {
        self.now.lock().clone()
    }

    fn change(&self, how: impl FnOnce(&mut Update)) {
        let (before, now) = {
            let mut now = self.now.lock();
            let before = now.clone();
            how(&mut now);
            (before, now.clone())
        };
        if before == now {
            return;
        }
        let _ = self.app.emit("od://update", &now);
        if (before.step, &before.version) != (now.step, &now.version) {
            crate::tray::refresh(&self.app);
        }
    }

    fn keep(&self, how: impl FnOnce(&mut Kept)) {
        let mut kept = self.kept.lock();
        how(&mut kept);
        if let Err(e) = files::write_json(&self.path, &*kept) {
            log::warn!("{}: {e}", self.path.display());
        }
    }

    /// Somebody has looked at what is new.
    pub fn seen(&self) {
        self.keep(|k| k.news = None);
        self.change(|u| u.news = false);
    }

    // -----------------------------------------------------------------------------------------
    // Looking and fetching
    // -----------------------------------------------------------------------------------------

    /// Looks for something newer, and fetches it when it may. `asked`: somebody waits for the answer.
    pub async fn look(&self, asked: bool, fetch: bool) -> Result<()> {
        let _turn = self.turn.lock().await;
        let before = self.now();
        // It came while this was waiting for its turn.
        if asked && fetch && before.step == Step::Ready {
            return Ok(());
        }
        if asked {
            self.change(|u| (u.step, u.trouble) = (Step::Looking, None));
        }
        let done = self.look_and_fetch(&before, asked, fetch).await;
        done.map_err(|e| {
            log::info!("update: {e:#}");
            let trouble = plainly(&e);
            self.change(|u| {
                // What is known and what is here stays.
                u.step = if before.step == Step::Ready { Step::Ready } else if u.version.is_some() { Step::Found } else { Step::Current };
                (u.trouble, u.asked) = (Some(trouble.clone()), false);
            });
            anyhow!(trouble)
        })
    }

    async fn look_and_fetch(&self, before: &Update, asked: bool, fetch: bool) -> Result<()> {
        // GitHub doesn't always answer at once. Whoever waits for it needn't know.
        let mut again = if asked { [1, 4].iter() } else { [].iter() };
        let found = loop {
            match self.newest().await {
                Err(e) => match again.next() {
                    Some(pause) => tokio::time::sleep(Duration::from_secs(*pause)).await,
                    None => return Err(e),
                },
                Ok(found) => break found,
            }
        };
        let checked = now_ms();
        self.keep(|k| k.checked = Some(checked));
        let Some(found) = found else {
            self.change(|u| {
                // One that was taken back isn't put in place any more.
                (u.step, u.version, u.notes, u.trouble, u.checked) = (Step::Current, None, None, None, Some(checked));
            });
            *self.here.lock() = None;
            return Ok(());
        };
        let here = before.step == Step::Ready && before.version.as_deref() == Some(&found.version);
        self.change(|u| {
            u.step = if here { Step::Ready } else { Step::Found };
            (u.trouble, u.checked) = (None, Some(checked));
            u.version = Some(found.version.clone());
            u.notes = found.notes.clone().filter(|n| !n.trim().is_empty());
        });
        match found.package {
            Some(package) if fetch && !here => self.fetch(package).await,
            _ => Ok(()),
        }
    }

    async fn newest(&self) -> Result<Option<Found>> {
        if way() == Way::Itself {
            // Only for what stands still: a slow line may take its time.
            let updater = self.app.updater_builder();
            let updater = updater.configure_client(|c| knowing_whom_to_trust(c.connect_timeout(Duration::from_secs(15)).read_timeout(Duration::from_secs(30))));
            #[cfg(target_os = "windows")]
            let updater = {
                let app = self.app.clone();
                let updater = updater.on_before_exit(move || last_moment(&app));
                // The installer has a window that looks as if something had to be done in it.
                if for_one() { updater.installer_arg("/S") } else { updater }
            };
            let package = updater.build()?.check().await?;
            return Ok(package.map(|p| Found { version: p.version.clone(), notes: p.body.clone(), package: Some(p) }));
        }
        #[derive(Deserialize)]
        struct Latest {
            version: String,
            notes: Option<String>,
        }
        let latest: Latest = self.http.get(LATEST).timeout(Duration::from_secs(20)).send().await?.error_for_status()?.json().await?;
        Ok(is_newer(&latest.version, env!("CARGO_PKG_VERSION")).then_some(Found { version: latest.version, notes: latest.notes, package: None }))
    }

    async fn fetch(&self, package: Package) -> Result<()> {
        #[cfg(target_os = "linux")]
        if crate::appimage::place().is_err() {
            self.change(|u| u.quiet = false);
            bail!("OpenDictate isn’t where it was any more. Open it again, and then update.");
        }
        log::info!("fetching OpenDictate {}", package.version);
        self.change(|u| (u.step, u.share) = (Step::Fetching, 0.0));
        let mut done = 0u64;
        let bytes = package
            .download(
                |piece, all| {
                    done += piece as u64;
                    let share = all.map_or(0.0, |all| (done as f32 / all.max(1) as f32).min(1.0));
                    // About a hundred times, not with every piece.
                    if share - self.now.lock().share >= 0.01 || share == 1.0 {
                        self.change(|u| u.share = share);
                    }
                },
                || {},
            )
            .await?;
        // On Linux it can be put in place right away: what runs keeps the file it was started from.
        #[cfg(target_os = "linux")]
        {
            let done = tauri::async_runtime::spawn_blocking(move || crate::appimage::replace(&bytes)).await?;
            if done.is_err() {
                // It would only be fetched again and again.
                self.change(|u| u.quiet = false);
            }
            done?;
            *self.here.lock() = None;
        }
        #[cfg(not(target_os = "linux"))]
        {
            *self.here.lock() = Some((package.clone(), bytes));
        }
        self.change(|u| (u.step, u.share) = (Step::Ready, 1.0));
        log::info!("OpenDictate {} is here", package.version);
        Ok(())
    }

    // -----------------------------------------------------------------------------------------
    // Taking over
    // -----------------------------------------------------------------------------------------

    /// Somebody wants the newest version now. `page`: where the window is.
    pub async fn go(self: &Arc<Self>, page: Option<String>) -> Result<()> {
        match way() {
            Way::Itself => {}
            Way::Package => bail!("OpenDictate can’t replace this copy. Update it the way it was installed."),
            Way::Moved => bail!("Move OpenDictate to your Applications folder and open it there. From then on it updates itself."),
        }
        log::info!("the newest version is asked for");
        *self.page.lock() = page;
        self.change(|u| (u.asked, u.trouble) = (true, None));
        if self.now().step != Step::Ready {
            self.look(true, true).await?;
        }
        if self.now().step != Step::Ready {
            self.change(|u| u.asked = false);
            bail!("OpenDictate is up to date.");
        }
        self.take_over().await
    }

    /// Puts the new version in place and starts it.
    async fn take_over(&self) -> Result<()> {
        let _turn = self.turn.lock().await;
        if self.now().step != Step::Ready {
            return Ok(());
        }
        let (engine, meetings) = self.everybody();
        if meetings.recording() {
            self.change(|u| u.asked = false);
            bail!("A meeting is being recorded. Update when it is over: OpenDictate has to start again for it.");
        }
        // Whoever asks for it knows that something they said couldn't be written down. If that happens now, they don't.
        let kept = engine.owes_words();
        let fine = || !meetings.recording() && (kept || !engine.owes_words()) && (self.now().asked || self.nobody_minds());
        self.change(|u| u.step = Step::Installing);
        self.silence().await;
        // Files of programs that run can't be replaced there.
        #[cfg(target_os = "windows")]
        crate::local::close().await;
        crate::tray::have_it_saved(&self.app).await;
        crate::settle(&self.app);
        // All of that takes a moment, in which somebody may begin to speak. They finish first.
        self.silence().await;
        if fine() {
            self.keep(|k| k.back = Some(self.back()));
            if let Err(e) = self.put_in_place().await {
                log::error!("update: {e:#}");
                self.keep(|k| k.back = None);
                let trouble = plainly(&e);
                self.change(|u| (u.step, u.asked, u.quiet, u.trouble) = (Step::Ready, false, false, Some(trouble.clone())));
                #[cfg(target_os = "windows")]
                crate::tray::refresh(&self.app);
                bail!(trouble);
            }
            // The same again: it is in place, and starts when they are done.
            self.silence().await;
        }
        if !fine() {
            // Another time, then.
            self.keep(|k| k.back = None);
            self.change(|u| (u.step, u.asked) = (Step::Ready, false));
            return Ok(());
        }
        self.keep(|k| k.back = Some(self.back()));
        self.app.restart();
    }

    /// Waits until nobody is dictating or expects an answer. That is over in a moment.
    async fn silence(&self) {
        let (engine, meetings) = self.everybody();
        while engine.busy() || meetings.answering() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// How it is now, for the next start.
    fn back(&self) -> Back {
        Back { at: now_ms(), hidden: !in_sight(&self.app), page: self.page.lock().clone(), call: crate::meetings::ask::asked() }
    }

    async fn put_in_place(&self) -> Result<()> {
        let Some((package, bytes)) = self.here.lock().clone() else { return Ok(()) };
        log::info!("putting OpenDictate {} in place", package.version);
        tauri::async_runtime::spawn_blocking(move || package.install(bytes)).await??;
        *self.here.lock() = None;
        Ok(())
    }

    /// OpenDictate ends anyway. The next start is the new version then.
    #[cfg(target_os = "macos")]
    pub fn at_the_end(&self) {
        let now = self.now();
        if now.step == Step::Ready && now.quiet && self.may() {
            if let Some((package, bytes)) = self.here.lock().take() {
                match package.install(bytes) {
                    Ok(()) => log::info!("OpenDictate {} is in place", package.version),
                    Err(e) => log::warn!("update: {e}"),
                }
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // By itself
    // -----------------------------------------------------------------------------------------

    /// Does all of it without being asked, for as long as OpenDictate runs.
    pub fn by_itself(self: &Arc<Self>) {
        let this = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(20)).await;
            let (mut looked, mut wait, mut misses) = (0, 0, 0);
            loop {
                // By the clock on the wall: the other one stands still while a computer sleeps.
                if this.may() && now_ms().abs_diff(looked) >= wait {
                    looked = now_ms();
                    // What somebody has to agree to waits until they ask for it.
                    let quiet = this.now().quiet;
                    misses = if this.look(false, quiet).await.is_ok() { 0 } else { misses + 1 };
                    wait = pause(misses);
                }
                let now = this.now();
                if now.step == Step::Ready && now.quiet && this.may() && this.nobody_minds() {
                    let _ = this.take_over().await;
                }
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        });
    }

    /// The switch in the settings. Never while OpenDictate itself is being worked on.
    fn may(&self) -> bool {
        !cfg!(debug_assertions) && self.app.state::<Arc<Engine>>().settings.read().general.check_updates
    }

    fn everybody(&self) -> (Arc<Engine>, Arc<Meetings>) {
        (self.app.state::<Arc<Engine>>().inner().clone(), self.app.state::<Arc<Meetings>>().inner().clone())
    }

    /// OpenDictate could start again now, and nobody would notice.
    fn nobody_minds(&self) -> bool {
        let (engine, meetings) = self.everybody();
        let onboarded = engine.settings.read().onboarded;
        let rested = engine.used().is_none_or(|at| now_ms().abs_diff(at) > REST);
        // A recording that couldn't be written down is only kept until OpenDictate ends.
        let idle = !engine.busy() && !engine.owes_words() && !meetings.recording() && !meetings.answering() && !meetings.at_work() && !crate::local::at_work();
        // Whoever was asked whether to record a call may still say yes.
        onboarded && rested && idle && !crate::meetings::ask::asked() && !in_sight(&self.app)
    }
}

/// Somebody wants the newest version, and isn't in the window: from the menu, or the command line.
pub fn go(app: &AppHandle) {
    let Some(updates) = app.try_state::<Arc<Updates>>().map(|u| u.inner().clone()) else { return };
    tauri::async_runtime::spawn(async move {
        if let Err(e) = updates.go(None).await {
            crate::notify::send("OpenDictate".into(), e.to_string());
        }
    });
}

/// On Windows OpenDictate ends as soon as the new version is unpacked. That takes a moment as well, in which somebody may
/// have begun to speak or to record: then it waits for them.
#[cfg(target_os = "windows")]
fn last_moment(app: &AppHandle) {
    let updates = app.state::<Arc<Updates>>().inner().clone();
    tauri::async_runtime::block_on(async {
        let (engine, meetings) = updates.everybody();
        let needed = || engine.busy() || meetings.answering() || meetings.recording();
        while needed() {
            while needed() {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            // The strip tells how it ended, and what runs models is there again.
            tokio::time::sleep(crate::overlay::LINGERS).await;
            crate::local::close().await;
        }
    });
    updates.keep(|k| k.back = Some(updates.back()));
    crate::tray::put_away(app);
}

struct Found {
    version: String,
    notes: Option<String>,
    package: Option<Package>,
}

/// How long to wait before looking again, when it didn't work so many times in a row.
fn pause(misses: usize) -> u64 {
    match misses {
        0 => EVERY,
        1 => 2 * MINUTE,
        2 => 10 * MINUTE,
        _ => 60 * MINUTE,
    }
}

/// Somebody has the window open. A Mac doesn't call one visible that is minimised or hidden, but there it is gone soon
/// after it was closed.
fn in_sight(app: &AppHandle) -> bool {
    app.get_webview_window(crate::tray::MAIN_WINDOW).is_some_and(|w| cfg!(target_os = "macos") || w.is_visible().unwrap_or(false))
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    let read = |v: &str| {
        let mut parts = v.trim().trim_start_matches('v').split(['-', '+']).next()?.split('.').map(|p| p.parse::<u64>().ok());
        Some((parts.next()??, parts.next().flatten().unwrap_or(0), parts.next().flatten().unwrap_or(0)))
    };
    matches!((read(candidate), read(current)), (Some(a), Some(b)) if a > b)
}

/// What brings a newer version to this copy.
fn way() -> Way {
    let Ok(program) = std::env::current_exe() else { return Way::Package };
    #[cfg(target_os = "linux")]
    {
        let _ = program;
        // Where it may not be replaced, somebody else looks after it.
        if crate::appimage::file().is_some_and(|f| crate::appimage::may_replace(&f)) { Way::Itself } else { Way::Package }
    }
    #[cfg(target_os = "macos")]
    {
        use rustix::fs::{statvfs, StatVfsMountFlags};
        if bundle(&program).is_none() {
            return Way::Package;
        }
        // The disk image it is sent in, and where macOS runs what was opened right out of a download.
        let fixed = statvfs(&program).is_ok_and(|disk| disk.f_flag.contains(StatVfsMountFlags::RDONLY));
        if fixed { Way::Moved } else { Way::Itself }
    }
    #[cfg(target_os = "windows")]
    {
        let _ = program;
        if cfg!(debug_assertions) { Way::Package } else { Way::Itself }
    }
}

/// `/Applications/OpenDictate.app`, from what lies in it.
#[cfg(target_os = "macos")]
fn bundle(program: &std::path::Path) -> Option<&std::path::Path> {
    program.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"))
}

/// Installed for one user, not for all of a computer.
#[cfg(target_os = "windows")]
fn for_one() -> bool {
    matches!(tauri::utils::platform::bundle_type(), Some(tauri::utils::config::BundleType::Nsis))
}

/// It can be put in place without a password, or a window that nobody expects.
fn changes_quietly() -> bool {
    #[cfg(target_os = "macos")]
    {
        use rustix::fs::{access, Access};
        let Ok(program) = std::env::current_exe() else { return false };
        bundle(&program).is_some_and(|app| [Some(app), app.parent()].into_iter().flatten().all(|p| access(p, Access::WRITE_OK).is_ok()))
    }
    #[cfg(target_os = "windows")]
    {
        for_one()
    }
    #[cfg(target_os = "linux")]
    {
        true
    }
}

/// What went wrong, for somebody who doesn't know how updates work.
fn plainly(e: &anyhow::Error) -> String {
    use tauri_plugin_updater::Error as E;
    let io = |e: &std::io::Error| match e.kind() {
        std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => Some("There isn’t enough room on the disk."),
        // The installer was held back, by the user or by what looks for viruses.
        _ if cfg!(windows) => Some("Windows didn’t let the new version be installed."),
        std::io::ErrorKind::PermissionDenied => Some("OpenDictate isn’t allowed to replace itself where it is."),
        _ => None,
    };
    let known = match e.downcast_ref::<E>() {
        Some(E::Reqwest(_)) => Some("GitHub can’t be reached."),
        Some(E::Network(_) | E::ReleaseNotFound) => Some("GitHub isn’t answering properly."),
        Some(E::Minisign(_) | E::SignatureUtf8(_) | E::Base64(_)) => Some("What arrived was damaged, and has been thrown away."),
        Some(E::Io(e)) => io(e),
        Some(_) => None,
        None if e.is::<reqwest::Error>() => Some("GitHub can’t be reached."),
        None => e.downcast_ref::<std::io::Error>().and_then(io),
    };
    known.map_or_else(|| format!("{e:#}"), str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.1.1", "0.1.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        assert!(!is_newer("garbage", "0.1.0"));
    }

    #[test]
    fn a_new_version_is_news_until_somebody_has_looked() {
        // Somebody who starts for the first time doesn't miss anything.
        let (first, _) = Kept::default().begin("0.6.0", false, 0);
        assert_eq!((first.ran.as_deref(), &first.news), (Some("0.6.0"), &None));
        // Somebody who has had an earlier version, which didn't note anything.
        let (from_before, _) = Kept::default().begin("0.6.0", true, 0);
        assert_eq!(from_before.news.as_deref(), Some("0.6.0"));
        // It stays news at the next start, and is gone when it was looked at.
        let (still, _) = from_before.clone().begin("0.6.0", true, 0);
        assert_eq!(still.news.as_deref(), Some("0.6.0"));
        let (seen, _) = Kept { news: None, ..still }.begin("0.6.0", true, 0);
        assert_eq!(seen.news, None);
        // The next one is news again, also when nobody has looked at the one before.
        assert_eq!(from_before.begin("0.6.1", true, 0).0.news.as_deref(), Some("0.6.1"));
        // Going back isn't.
        assert_eq!(seen.begin("0.5.0", true, 0).0.news, None);
    }

    #[test]
    fn nothing_that_was_skipped_is_missed() {
        let next = |kept: &Kept, version: &str| kept.clone().begin(version, true, 0).0;
        let look = |kept: Kept| Kept { news: None, ..kept };
        // Right from a version that took no note of itself, over the one that brought the most.
        let skipped = next(&Kept::default(), "0.6.1");
        assert_eq!(skipped.new_since().as_deref(), Some("0.5.3"));
        // It says so until somebody has looked, and then only what comes next is new.
        assert_eq!(next(&skipped, "0.6.1").new_since().as_deref(), Some("0.5.3"));
        assert_eq!(look(skipped.clone()).new_since(), None);
        assert_eq!(next(&look(skipped), "0.7.0").new_since().as_deref(), Some("0.6.1"));
        // 0.6.0 didn't write down what came before it. Whoever hasn't looked at its news misses nothing either.
        let written = |text| serde_json::from_str::<Kept>(text).unwrap();
        assert_eq!(next(&written(r#"{"ran":"0.6.0","news":"0.6.0"}"#), "0.6.1").new_since().as_deref(), Some("0.5.3"));
        assert_eq!(next(&written(r#"{"ran":"0.6.0","news":null}"#), "0.6.1").new_since().as_deref(), Some("0.6.0"));
        // Nothing is new to somebody who starts for the first time.
        assert_eq!(Kept::default().begin("0.6.1", false, 0).0.new_since(), None);
    }

    #[test]
    fn tells_of_a_new_icon_once() {
        let ran = |version: &str| Kept { ran: Some(version.into()), ..Default::default() };
        // Before 0.6 nobody took note of which version ran, and they all had the icon before this one.
        assert!(Kept::default().has_another_icon());
        assert!(ran("0.5.3").has_another_icon());
        assert!(!ran(ICON_SINCE).has_another_icon());
        assert!(!ran("1.0.0").has_another_icon());
    }

    #[test]
    fn knows_when_it_only_started_again() {
        let ended = |at| Kept { back: Some(Back { at, hidden: true, page: None, call: false }), ..Default::default() };
        let now = 10_000_000;
        assert!(ended(now - 2_000).begin("0.6.0", true, now).1.is_some_and(|b| b.hidden));
        // Somebody opens it hours later, because something went wrong in between.
        assert_eq!(ended(now - 2 * SOON).begin("0.6.0", true, now).1, None);
        // It counts once.
        let (kept, _) = ended(now).begin("0.6.0", true, now);
        assert_eq!(kept.begin("0.6.0", true, now).1, None);
    }

    #[test]
    fn asks_again_soon_and_then_less_often() {
        assert_eq!([0, 1, 2, 3, 50].map(pause), [EVERY, 2 * MINUTE, 10 * MINUTE, 60 * MINUTE, 60 * MINUTE]);
    }

    #[test]
    fn says_what_went_wrong_in_plain_words() {
        let e = |e: tauri_plugin_updater::Error| plainly(&e.into());
        assert_eq!(e(tauri_plugin_updater::Error::Network("Download request failed with status: 504".into())), "GitHub isn’t answering properly.");
        let held_back = if cfg!(windows) { "Windows didn’t let the new version be installed." } else { "OpenDictate isn’t allowed to replace itself where it is." };
        assert_eq!(e(std::io::Error::from(std::io::ErrorKind::PermissionDenied).into()), held_back);
        assert_eq!(e(std::io::Error::from(std::io::ErrorKind::StorageFull).into()), "There isn’t enough room on the disk.");
        assert_eq!(plainly(&anyhow!("Something nobody has thought of")), "Something nobody has thought of");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn finds_the_app_it_lies_in() {
        use std::path::Path;
        assert_eq!(bundle(Path::new("/Applications/OpenDictate.app/Contents/MacOS/opendictate")), Some(Path::new("/Applications/OpenDictate.app")));
        assert_eq!(bundle(Path::new("/Users/ada/opendictate/target/debug/opendictate")), None);
    }
}
