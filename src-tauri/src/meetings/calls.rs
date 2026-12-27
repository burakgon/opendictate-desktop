//! Noticing that an app is in a call. A meeting that is being recorded meanwhile is that call, and
//! whoever speaks at the microphone is the user. And whoever would like to be asked whether to
//! record a call is asked.

use std::{sync::Arc, time::Duration};

use tauri::{AppHandle, Manager};

use super::Meetings;
use crate::engine::{Act, Engine, Notice};

/// How often is looked, and how many looks in a row it takes to count as a call, or as over.
pub const EVERY: Duration = Duration::from_secs(4);
const LOOKS: u32 = 3;

/// Whether an app both listens and plays, the way calls do. Dictation and voice memos only listen.
/// `None` where the system doesn't tell.
#[cfg(target_os = "macos")]
pub fn in_call() -> Option<bool> {
    // FaceTime and Safari leave their sound to these.
    const OF_APPLE: [&str; 3] = ["com.apple.avconferenced", "com.apple.FaceTime", "com.apple.WebKit.GPU"];
    let apps = crate::macos::system_audio::apps_in_conversation()?;
    Some(apps.iter().any(|app| !app.starts_with("com.apple.") || OF_APPLE.contains(&app.as_str())))
}

#[cfg(target_os = "linux")]
pub fn in_call() -> Option<bool> {
    let list = |what: &str| {
        let out = crate::outside::command("pactl").args(["list", what]).env("LC_ALL", "C").output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let (listen, play) = (apps_in(&list("source-outputs")?), apps_in(&list("sink-inputs")?));
    Some(listen.iter().any(|app| play.contains(app)))
}

/// Windows only tells who uses the microphone.
#[cfg(target_os = "windows")]
pub fn in_call() -> Option<bool> {
    use crate::registry::{keys, number};
    const MICROPHONE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
    const CLASSIC: &str = "NonPackaged";
    // While it goes on there is no end.
    let uses = |app: &str| {
        let key = format!(r"{MICROPHONE}\{app}");
        number(&key, "LastUsedTimeStart").is_some_and(|t| t > 0) && number(&key, "LastUsedTimeStop") == Some(0)
    };
    let ours = std::env::current_exe().ok()?.file_name()?.to_string_lossy().to_lowercase();
    let packaged = keys(MICROPHONE).into_iter().filter(|k| k != CLASSIC);
    // Their names are paths, with another sign between the folders.
    let classic = keys(&format!(r"{MICROPHONE}\{CLASSIC}")).into_iter().filter(|k| k.rsplit('#').next().is_none_or(|exe| exe.to_lowercase() != ours));
    Some(packaged.chain(classic.map(|k| format!(r"{CLASSIC}\{k}"))).any(|app| uses(&app)))
}

/// The programs in a list of `pactl`, without those that only show how loud it is, and us.
#[cfg(any(target_os = "linux", test))]
fn apps_in(list: &str) -> Vec<String> {
    const NOT: [&str; 5] = ["opendictate", "parec", "plasmashell", "pavucontrol", "gnome-control-center"];
    let value = |entry: &str, name: &str| {
        let line = entry.lines().find_map(|l| l.trim().strip_prefix(name)?.trim_start().strip_prefix('='))?;
        Some(line.trim().trim_matches('"').to_string()).filter(|v| !v.is_empty())
    };
    list.split("\n\n")
        .filter(|e| value(e, "stream.monitor").is_none_or(|v| v != "true") && value(e, "media.name").is_none_or(|v| v != "Peak detect"))
        .filter_map(|e| value(e, "application.process.binary").or_else(|| value(e, "application.name")))
        .filter(|app| !NOT.contains(&app.to_lowercase().as_str()))
        .collect()
}

/// What the last looks add up to.
#[derive(Default)]
struct Watch {
    calls: u32,
    quiet: u32,
    asked: bool,
}

impl Watch {
    /// Returns whether to ask now: once per call.
    fn look(&mut self, call: bool) -> bool {
        if call {
            self.calls += 1;
            self.quiet = 0;
        } else {
            self.calls = 0;
            self.quiet += 1;
            self.asked &= self.quiet < LOOKS;
        }
        let ask = self.calls >= LOOKS && !self.asked;
        self.asked |= ask;
        ask
    }
}

/// Windows doesn't tell a call from a voice memo, so there nobody is asked.
#[cfg(not(target_os = "windows"))]
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut watch = Watch::default();
        loop {
            tokio::time::sleep(EVERY).await;
            let (engine, meetings) = (app.state::<Arc<Engine>>(), app.state::<Arc<Meetings>>());
            if !engine.settings.read().meetings.remind {
                watch = Watch::default();
                continue;
            }
            let call = tauri::async_runtime::spawn_blocking(in_call).await.ok().flatten().unwrap_or(false);
            if watch.look(call) && !meetings.recording() {
                engine.notify(Notice {
                    text: "Record this call?".into(),
                    detail: Some("OpenDictate can take notes.".into()),
                    act: Some(Act::RecordCall),
                    ..Default::default()
                });
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_once_per_call() {
        let mut w = Watch::default();
        let mut looks = |calls: &[bool]| calls.iter().map(|c| w.look(*c)).collect::<Vec<_>>();
        // Too short, then a call with a hole in it.
        assert_eq!(looks(&[true, true, false]), [false; 3]);
        assert_eq!(looks(&[true, true, true, true, false, true, true, true]), [false, false, true, false, false, false, false, false]);
        // Over, and the next one.
        assert_eq!(looks(&[false, false, false, true, true, true]), [false, false, false, false, false, true]);
    }

    #[test]
    fn looks_at_what_is_running() {
        let _ = in_call();
    }

    #[test]
    fn tells_a_call_from_a_memo() {
        let entry = |n: u32, lines: &str| format!("Source Output #{n}\n\tDriver: PipeWire\n\tMute: no\n\tProperties:\n\t\tclient.api = \"pipewire-pulse\"\n{lines}");
        let (chrome, memo) = ("\t\tapplication.name = \"Google Chrome input\"\n\t\tapplication.process.binary = \"chrome\"", "\t\tapplication.name = \"Recorder\"");
        // The desktop shows how loud the microphone is, OBS records what is played, and one of them is OpenDictate.
        let others = [
            entry(4, "\t\tmedia.name = \"Peak detect\"\n\t\tapplication.name = \"Mixer\""),
            entry(5, "\t\tapplication.process.binary = \"obs\"\n\t\tstream.monitor = \"true\""),
            entry(6, "\t\tapplication.name = \"ALSA plug-in [opendictate]\"\n\t\tapplication.process.binary = \"opendictate\""),
        ]
        .join("\n\n");
        assert_eq!(apps_in(&format!("{}\n\n{}\n\n{others}", entry(1, chrome), entry(2, memo))), ["chrome", "Recorder"]);
        assert!(apps_in("").is_empty());
    }
}
