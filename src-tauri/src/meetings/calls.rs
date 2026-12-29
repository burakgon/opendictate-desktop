//! Noticing that an app is in a call. A meeting that is being recorded meanwhile is that call, and
//! whoever speaks at the microphone is the user.

use std::time::Duration;

/// Whether it is sure to be one. Windows only tells who listens, and some apps do that all day long.
pub const CERTAIN: bool = !cfg!(target_os = "windows");

/// How often is looked.
pub const EVERY: Duration = Duration::from_secs(4);

/// Whether an app both listens and plays, the way calls do. Dictation and voice memos only listen.
/// `None` where the system doesn't tell.
#[cfg(target_os = "macos")]
pub fn in_call() -> Option<bool> {
    // FaceTime and Safari leave their sound to these.
    const OF_APPLE: [&str; 3] = ["com.apple.avconferenced", "com.apple.FaceTime", "com.apple.WebKit.GPU"];
    let apps = crate::macos::system_audio::apps_in_conversation()?;
    Some(apps.iter().any(|app| !app.starts_with("com.apple.") || OF_APPLE.contains(&app.as_str())))
}

/// Whether the microphone is in use. Where the system tells nothing else, before macOS 14, that may be a call.
pub fn somebody_listens() -> bool {
    #[cfg(target_os = "macos")]
    return crate::macos::system_audio::microphone_in_use();
    #[cfg(not(target_os = "macos"))]
    return true;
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

#[cfg(test)]
mod tests {
    use super::*;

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
