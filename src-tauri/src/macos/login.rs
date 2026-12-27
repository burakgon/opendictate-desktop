//! Opening by itself when somebody logs in.
//!
//! macOS lists what does under "Open at Login", with the app's own name and icon. Up to version
//! 0.5.3 there was a launch agent instead. macOS shows those with the name of whoever has signed
//! the app, so it looked as if a person was at work in the background.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use objc2::{available, msg_send, rc::Retained};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSString, NSURL};
use objc2_service_management::{SMAppService, SMAppServiceStatus};

const NAME: &str = "OpenDictate";

/// The launch agent: of an earlier version, and of this one on macOS 12, which knows nothing else.
fn agent() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/LaunchAgents").join(format!("{NAME}.plist")))
}

fn status() -> SMAppServiceStatus {
    // SAFETY: a question without side effects, where there is somebody to ask.
    unsafe { SMAppService::mainAppService().status() }
}

pub fn is_on() -> bool {
    let known = available!(macos = 13.0) && status() == SMAppServiceStatus::Enabled;
    known || agent().is_some_and(|a| a.exists())
}

pub fn turn(on: bool) -> Result<()> {
    let agent = agent().context("There is no home folder.")?;
    if !available!(macos = 13.0) {
        return if on { write(&agent) } else { forget(&agent) };
    }
    // SAFETY: both may be called from any thread.
    let done = unsafe {
        let app = SMAppService::mainAppService();
        match (on, app.status()) {
            (true, SMAppServiceStatus::Enabled) => Ok(()),
            (true, _) => app.registerAndReturnError(),
            (false, SMAppServiceStatus::Enabled | SMAppServiceStatus::RequiresApproval) => app.unregisterAndReturnError(),
            (false, _) => Ok(()),
        }
    };
    if on && status() == SMAppServiceStatus::RequiresApproval {
        // Somebody has switched it off there, and only there it can be switched on again.
        // SAFETY: opens System Settings.
        unsafe { SMAppService::openSystemSettingsLoginItems() };
        return Err(anyhow!("macOS wants to hear it from you: switch on {NAME} there."));
    }
    done.map_err(|e| anyhow!("macOS refused: {}", e.localizedDescription()))?;
    // From now on there is no need for the other one. It would open the app a second time.
    forget(&agent)
}

/// Does what an earlier version did with a launch agent as macOS wants it today.
pub fn take_over() -> Result<()> {
    let Some(agent) = agent().filter(|a| a.exists() && available!(macos = 13.0)) else { return Ok(()) };
    let ours = std::env::current_exe()?;
    let program = std::fs::read_to_string(&agent).ok().and_then(|plist| program(&plist));
    // Another copy may be at home there, but not one that is gone.
    if program.is_some_and(|p| p != ours && p.exists()) {
        return Ok(());
    }
    // SAFETY: a question about a file.
    let allowed = unsafe { SMAppService::statusForLegacyURL(&NSURL::fileURLWithPath(&NSString::from_str(&agent.to_string_lossy()))) };
    if allowed == SMAppServiceStatus::RequiresApproval {
        // Somebody has switched it off in System Settings. That holds, whatever does it from now on.
        log::info!("{NAME} was switched off among what opens at login, and stays so");
        return forget(&agent);
    }
    turn(true)?;
    log::info!("macOS now lists {NAME} under its own name among what opens at login");
    Ok(())
}

/// What the agent starts.
fn program(plist: &str) -> Option<PathBuf> {
    let (_, args) = plist.split_once("<key>ProgramArguments</key>")?;
    let (_, first) = args.split_once("<string>")?;
    let (first, _) = first.split_once("</string>")?;
    Some(first.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&").into())
}

fn write(agent: &Path) -> Result<()> {
    let ours = std::env::current_exe()?.display().to_string().replace('&', "&amp;").replace('<', "&lt;");
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{NAME}</string>
  <key>AssociatedBundleIdentifiers</key>
  <string>io.github.burakgon.OpenDictate</string>
  <key>ProgramArguments</key>
  <array>
    <string>{ours}</string>
    <string>--hidden</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#
    );
    std::fs::create_dir_all(agent.parent().context("There is no such folder.")?)?;
    Ok(std::fs::write(agent, plist)?)
}

fn forget(agent: &Path) -> Result<()> {
    match std::fs::remove_file(agent) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Whether macOS has just opened the app because somebody logged in. It says so in what it sends
/// first, and that is only there while the app starts.
pub fn opened() -> bool {
    let code = |c: &[u8; 4]| u32::from_be_bytes(*c);
    let Some(event) = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent() else { return false };
    // SAFETY: plain questions. Every code is a number of four bytes.
    unsafe {
        let what: u32 = msg_send![&event, eventID];
        let why: Option<Retained<NSAppleEventDescriptor>> = msg_send![&event, paramDescriptorForKeyword: code(b"prdt")];
        let why: u32 = why.map_or(0, |why| msg_send![&why, enumCodeValue]);
        what == code(b"oapp") && why == code(b"lgit")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_knows_what_an_agent_starts() {
        let old = "<dict><key>Label</key><string>OpenDictate</string>\n<key>ProgramArguments</key>\n  <array><string>/Applications/A &amp; B/OpenDictate.app/Contents/MacOS/opendictate</string><string>--hidden</string></array></dict>";
        assert_eq!(program(old), Some("/Applications/A & B/OpenDictate.app/Contents/MacOS/opendictate".into()));
        assert_eq!(program("<plist/>"), None);
        let dir = std::env::temp_dir().join(format!("opendictate-login-{}", std::process::id()));
        let file = dir.join("agents/OpenDictate.plist");
        write(&file).unwrap();
        assert_eq!(program(&std::fs::read_to_string(&file).unwrap()), std::env::current_exe().ok());
        forget(&file).unwrap();
        forget(&file).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nobody_logged_in_just_now() {
        assert!(!opened());
    }
}
