//! Asks whether to record a call that has just begun, whoever would like to be asked. Windows doesn't
//! tell a call from a voice memo, so there nobody is.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use tauri::{AppHandle, Manager};

use super::{
    calls::{in_call, EVERY},
    Meetings,
};
use crate::engine::Engine;

/// How many looks in a row it takes to count as a call, or as over.
const LOOKS: u32 = 3;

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

/// What [`Watch::asked`] is, for the next start.
static ASKED: AtomicBool = AtomicBool::new(false);

/// Somebody was asked about the call that is going on.
pub fn asked() -> bool {
    ASKED.load(Ordering::Relaxed)
}

/// `asked`: somebody was, before OpenDictate started again.
pub fn watch(app: &AppHandle, asked: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut watch = Watch { asked, ..Default::default() };
        loop {
            ASKED.store(watch.asked, Ordering::Relaxed);
            tokio::time::sleep(EVERY).await;
            let (engine, meetings) = (app.state::<Arc<Engine>>(), app.state::<Arc<Meetings>>());
            if !engine.settings.read().meetings.remind {
                watch = Watch::default();
                continue;
            }
            let call = tauri::async_runtime::spawn_blocking(in_call).await.ok().flatten().unwrap_or(false);
            if watch.look(call) && !meetings.recording() {
                #[cfg(target_os = "linux")]
                offer(&app);
                #[cfg(not(target_os = "linux"))]
                engine.notify(crate::engine::Notice {
                    text: "Record this call?".into(),
                    detail: Some("OpenDictate can take notes.".into()),
                    act: Some(crate::engine::Act::RecordCall),
                    ..Default::default()
                });
            }
        }
    });
}

/// Here the strip lets every click through, so it is asked where there is a button for the answer.
#[cfg(target_os = "linux")]
fn offer(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let meetings = app.state::<Arc<Meetings>>().inner().clone();
        // Somebody has begun without being asked, or the call is over.
        let over = || meetings.recording() || !asked();
        let otherwise = "To have notes taken, choose Record meeting in OpenDictate.";
        match crate::notify::ask("Record this call?", "OpenDictate can take notes.", otherwise, "Record", over).await {
            Ok(true) if !meetings.recording() => super::commands::toggle(&app, super::store::Kind::default()),
            Ok(_) => {}
            Err(e) => log::info!("nobody can be asked about the call: {e}"),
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
        // OpenDictate has started again in the middle of a call.
        let mut w = Watch { asked: true, ..Default::default() };
        assert!(![true, true, true, true, false, false, false].map(|c| w.look(c)).contains(&true));
        assert_eq!([true, true, true].map(|c| w.look(c)), [false, false, true]);
    }
}
