//! Turning the computer's sound off for a moment, and on again whatever happens.

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
    thread,
    time::Duration,
};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::files;

/// How it was before.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Before {
    /// Which speakers these are.
    pub of: String,
    /// Some can't be muted, only turned down.
    pub volume: Option<f32>,
}

/// The computer is silent until this is dropped.
pub struct Silence(Before);

/// How many of them there are. Locked by whoever mutes or unmutes something.
static NOW: Mutex<usize> = Mutex::new(0);

impl Silence {
    /// `None` if it is silent already, or can't be: then nothing has changed.
    pub fn begin() -> Option<Self> {
        let mut now = NOW.lock();
        if *now == 0 {
            // Speakers that were unplugged the last time may be there again.
            hear_all_again();
        }
        let before = system::mute()?;
        change(|all| all.push(before.clone()));
        *now += 1;
        log::info!("the computer is muted");
        Some(Self(before))
    }
}

impl Drop for Silence {
    fn drop(&mut self) {
        let mut now = NOW.lock();
        *now -= 1;
        if !hear_again(&self.0) {
            wait_for_them();
        }
    }
}

/// Says which speakers OpenDictate has muted. Nobody should have to find out why they are silent after a crash.
static NOTE: OnceLock<PathBuf> = OnceLock::new();

fn left() -> Vec<Before> {
    NOTE.get().and_then(|path| std::fs::read(path).ok()).and_then(|note| serde_json::from_slice(&note).ok()).unwrap_or_default()
}

fn change(how: impl FnOnce(&mut Vec<Before>)) {
    let Some(path) = NOTE.get() else { return };
    let mut all = left();
    how(&mut all);
    if all.is_empty() {
        let _ = std::fs::remove_file(path);
    } else {
        let _ = serde_json::to_vec(&all).map(|note| files::write_private(path, &note));
    }
}

fn hear_again(speakers: &Before) -> bool {
    let done = system::unmute(speakers);
    if done {
        change(|all| all.retain(|b| b != speakers));
        log::info!("the computer can be heard again");
    }
    done
}

/// `false` if some of them are still missing.
fn hear_all_again() -> bool {
    for speakers in left() {
        hear_again(&speakers);
    }
    left().is_empty()
}

/// Speakers that were unplugged meanwhile are still silent when they come back. Whoever calls this keeps `NOW` locked.
fn wait_for_them() {
    static WAITS: AtomicBool = AtomicBool::new(false);
    if WAITS.swap(true, Ordering::Relaxed) {
        return;
    }
    log::warn!("the computer can't be unmuted: that is tried again until its speakers are back");
    thread::spawn(|| {
        let mut pause = Duration::from_secs(1);
        loop {
            pause = (pause * 2).min(Duration::from_secs(60));
            thread::sleep(pause);
            let now = NOW.lock();
            if *now == 0 && hear_all_again() {
                WAITS.store(false, Ordering::Relaxed);
                return;
            }
        }
    });
}

/// If OpenDictate ended while the computer was muted, it is heard again now.
pub fn unmute_after_a_crash(folder: &Path) {
    NOTE.get_or_init(|| folder.join("muted.json"));
    if left().is_empty() {
        return;
    }
    log::info!("OpenDictate ended while the computer was muted");
    // Windows would tie the main thread to a kind of COM that its windows can't live with.
    thread::spawn(|| {
        let now = NOW.lock();
        if *now == 0 && !hear_all_again() {
            wait_for_them();
        }
    });
}

#[cfg(target_os = "macos")]
use crate::macos::system_audio as system;

#[cfg(target_os = "linux")]
mod system {
    use super::Before;

    fn pactl(args: &[&str]) -> Option<String> {
        let out = crate::outside::command("pactl").args(args).env("LC_ALL", "C").output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn name(sink: &str) -> &str {
        if sink.is_empty() { "@DEFAULT_SINK@" } else { sink }
    }

    pub fn mute() -> Option<Before> {
        let of = crate::meetings::capture::default_sink();
        // Whoever has muted it wants it to stay like that.
        pactl(&["get-sink-mute", name(&of)]).filter(|m| m.trim() == "Mute: no")?;
        pactl(&["set-sink-mute", name(&of), "1"])?;
        Some(Before { of, volume: None })
    }

    pub fn unmute(before: &Before) -> bool {
        pactl(&["set-sink-mute", name(&before.of), "0"]).is_some()
    }
}

#[cfg(target_os = "windows")]
pub mod system {
    use windows::{
        core::{Interface, Result, HSTRING},
        Win32::{
            Media::Audio::{
                eConsole, eRender, AudioSessionStateActive, Endpoints::IAudioEndpointVolume, IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator,
                MMDeviceEnumerator,
            },
            System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED},
        },
    };

    use super::Before;

    /// The speakers of that name, or those that are used now.
    fn speakers(of: &str) -> Result<IMMDevice> {
        // SAFETY: plain calls of COM, which is ready on this thread by then: that it was before is no mistake.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            if of.is_empty() { all.GetDefaultAudioEndpoint(eRender, eConsole) } else { all.GetDevice(&HSTRING::from(of)) }
        }
    }

    /// Whether another program is playing something right now.
    pub fn something_plays() -> bool {
        let looks = || -> Result<bool> {
            // SAFETY: as above.
            unsafe {
                let all = speakers("")?.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
                for i in 0..all.GetCount()? {
                    let one = all.GetSession(i)?;
                    let ours = || one.cast::<IAudioSessionControl2>().and_then(|c| c.GetProcessId()).is_ok_and(|id| id == std::process::id());
                    if one.GetState()? == AudioSessionStateActive && !ours() {
                        return Ok(true);
                    }
                }
            }
            Ok(false)
        };
        // Where that can't be told, listening does no harm.
        looks().unwrap_or(true)
    }

    fn volume(speakers: &IMMDevice) -> Result<IAudioEndpointVolume> {
        // SAFETY: as above.
        unsafe { speakers.Activate(CLSCTX_ALL, None) }
    }

    fn name(speakers: &IMMDevice) -> Result<String> {
        // SAFETY: Windows allocates the name, and leaves it to us to free it.
        unsafe {
            let id = speakers.GetId()?;
            let name = id.to_string();
            CoTaskMemFree(Some(id.0.cast_const().cast()));
            Ok(name.unwrap_or_default())
        }
    }

    pub fn mute() -> Option<Before> {
        let mute = || -> Result<Option<Before>> {
            let speakers = speakers("")?;
            let (of, volume) = (name(&speakers)?, volume(&speakers)?);
            // SAFETY: as above; no context is told who changes it.
            unsafe {
                if volume.GetMute()?.as_bool() {
                    return Ok(None);
                }
                volume.SetMute(true, std::ptr::null())?;
            }
            Ok(Some(Before { of, volume: None }))
        };
        mute().inspect_err(|e| log::warn!("the computer can't be muted: {e}")).ok().flatten()
    }

    pub fn unmute(before: &Before) -> bool {
        // SAFETY: as above.
        let done = speakers(&before.of).and_then(|s| volume(&s)).and_then(|v| unsafe { v.SetMute(false, std::ptr::null()) });
        done.inspect_err(|e| log::warn!("the speakers are not there: {e}")).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speakers_that_are_gone_are_remembered() {
        let folder = std::env::temp_dir().join(format!("opendictate-muted-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = NOTE.get_or_init(|| folder.join("muted.json"));
        let gone = Before { of: "speakers that nobody has".into(), volume: None };
        change(|all| all.push(gone.clone()));
        assert!(!hear_all_again());
        assert_eq!(left(), [gone]);
        change(Vec::clear);
        assert!(!path.exists() && left().is_empty());
        let _ = std::fs::remove_dir(folder);
    }
}
