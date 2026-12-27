//! Noticing that a call has begun, for people who would like to be asked whether to record it.

use std::{sync::Arc, time::Duration};

use tauri::{AppHandle, Manager};

use super::Meetings;
use crate::{
    engine::{Act, Engine, Notice},
    macos::system_audio,
};

const EVERY: Duration = Duration::from_secs(4);
/// Looks in a row before it counts as a call, and before it counts as over.
const LOOKS: u32 = 3;

/// Whether an app both listens and plays, the way calls do. Dictation and voice memos only listen.
fn in_call() -> bool {
    // On a Mac, FaceTime and Safari leave their sound to these two.
    const OF_APPLE: [&str; 3] = ["com.apple.avconferenced", "com.apple.FaceTime", "com.apple.WebKit.GPU"];
    system_audio::apps_in_conversation().iter().any(|app| !app.starts_with("com.apple.") || OF_APPLE.contains(&app.as_str()))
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
            let call = tauri::async_runtime::spawn_blocking(in_call).await.unwrap_or(false);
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
}
