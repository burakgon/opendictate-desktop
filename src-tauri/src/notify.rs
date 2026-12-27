//! Notifications of the desktop: for errors when the strip can't be shown, and on Linux for what needs a button, because
//! there every click goes through the strip.

pub fn send(summary: String, body: String) {
    #[cfg(target_os = "linux")]
    tauri::async_runtime::spawn(async move {
        if let Err(e) = linux::show(&summary, &body, &[], 6000).await {
            log::debug!("notification: {e}");
        }
    });
    #[cfg(not(target_os = "linux"))]
    let _ = (summary, body);
}

#[cfg(target_os = "linux")]
pub use linux::ask;

#[cfg(target_os = "linux")]
mod linux {
    use std::{collections::HashMap, time::Duration};

    use futures_util::StreamExt;
    use zbus::{zvariant::Value, Connection, Proxy, Result};

    use crate::hotkeys::portal_backend::APP_ID;

    async fn desk() -> Result<Proxy<'static>> {
        let bus = Connection::session().await?;
        Proxy::new(&bus, "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications").await
    }

    /// `buttons`: what each is called in here, and what it says.
    async fn put(desk: &Proxy<'_>, summary: &str, body: &str, buttons: &[&str], ms: i32) -> Result<u32> {
        let hints = HashMap::from([("desktop-entry", Value::from(APP_ID))]);
        desk.call("Notify", &("OpenDictate", 0u32, APP_ID, summary, body, buttons, hints, ms)).await
    }

    pub async fn show(summary: &str, body: &str, buttons: &[&str], ms: i32) -> Result<u32> {
        put(&desk().await?, summary, body, buttons, ms).await
    }

    /// Asks for something that can be done now, and waits until somebody presses the button for it or `over` says that
    /// there is no need any more. `otherwise`: how to do it where notifications have no buttons.
    pub async fn ask(summary: &str, body: &str, otherwise: &str, button: &str, over: impl Fn() -> bool) -> Result<bool> {
        const DO: &str = "do";
        let desk = desk().await?;
        let can: Vec<String> = desk.call("GetCapabilities", &()).await?;
        if !can.iter().any(|c| c == "actions") {
            put(&desk, summary, otherwise, &[], 12_000).await?;
            return Ok(false);
        }
        let (mut pressed, mut closed) = (desk.receive_signal("ActionInvoked").await?, desk.receive_signal("NotificationClosed").await?);
        let id = put(&desk, summary, body, &[DO, button], 20_000).await?;
        loop {
            tokio::select! {
                // Pressing it closes it, and the one is told right after the other.
                biased;
                Some(m) = pressed.next() => {
                    if m.body().deserialize::<(u32, String)>().is_ok_and(|(which, what)| which == id && what == DO) {
                        // Not every desktop takes it away by itself, and to those that do this is no news.
                        let _ = desk.call::<_, _, ()>("CloseNotification", &(id)).await;
                        return Ok(true);
                    }
                }
                Some(m) = closed.next() => {
                    if m.body().deserialize::<(u32, u32)>().is_ok_and(|(which, _)| which == id) {
                        return Ok(false);
                    }
                }
                // Some desktops keep it in a list, where it would be asked long after the fact.
                _ = tokio::time::sleep(Duration::from_secs(1)) => {
                    if over() {
                        desk.call::<_, _, ()>("CloseNotification", &(id)).await?;
                        return Ok(false);
                    }
                }
            }
        }
    }
}
