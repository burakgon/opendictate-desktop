//! Global hotkeys. Backends turn key presses into [`HotkeyEvent`]s for the engine.
//!
//! * Linux: `evdev` (reads keyboards directly; supports modifier-only keys and hold-to-talk)
//!   or the XDG `GlobalShortcuts` portal (no permissions needed).
//! * macOS: Carbon hotkeys for key combinations, plus a Quartz event tap for single modifier
//!   keys (Right ⌘, fn), mouse buttons and hold-to-talk on them.
//! * Windows: native global shortcuts.

use std::sync::atomic::AtomicBool;

use serde::Serialize;
use tokio::sync::mpsc::UnboundedSender;

use crate::settings::HotkeySettings;

#[cfg(target_os = "linux")]
pub mod evdev_backend;
#[cfg(target_os = "macos")]
pub mod macos_backend;
pub mod manager;
#[cfg(not(target_os = "linux"))]
pub mod native_backend;
#[cfg(target_os = "linux")]
pub mod portal_backend;

/// Set while the settings window records a new shortcut: backends then let every key through.
pub static PAUSED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Dictate,
    Command,
    /// Dictate and command share a key: tap dictates, hold runs a command.
    Shared,
    /// Starts or ends the recording of a meeting.
    Meeting,
}

impl Slot {
    pub fn id(self) -> &'static str {
        match self {
            Slot::Dictate => "dictate",
            Slot::Command => "command",
            Slot::Shared => "shared",
            Slot::Meeting => "meeting",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    Pressed(Slot),
    Released(Slot),
    /// Another key was pressed while a modifier-only hotkey was held (e.g. Ctrl+C).
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    Interrupted(Slot),
    Escape,
}

pub type EventTx = UnboundedSender<HotkeyEvent>;

#[derive(Debug, Clone)]
pub struct Binding {
    pub slot: Slot,
    pub tokens: Vec<String>,
}

impl Binding {
    pub fn modifier_only(&self) -> bool {
        !self.tokens.is_empty() && self.tokens.iter().all(|t| is_modifier(t))
    }
}

pub const MODIFIERS: &[&str] = &[
    "Ctrl", "Shift", "Alt", "Super", "LeftCtrl", "RightCtrl", "LeftShift", "RightShift", "LeftAlt", "RightAlt",
    "LeftSuper", "RightSuper", "Fn",
];

pub fn is_modifier(t: &str) -> bool {
    MODIFIERS.contains(&t)
}

/// Parses "Ctrl+Alt+Space" / "RightCtrl" into canonical tokens.
pub fn parse(accel: &str) -> Vec<String> {
    accel
        .split('+')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| {
            let canon = match s.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "cmdorctrl" | "commandorcontrol" => "Ctrl",
                "shift" => "Shift",
                "alt" | "option" => "Alt",
                "super" | "meta" | "cmd" | "command" | "win" | "logo" => "Super",
                "leftctrl" | "lctrl" | "controlleft" => "LeftCtrl",
                "rightctrl" | "rctrl" | "controlright" => "RightCtrl",
                "leftshift" | "lshift" | "shiftleft" => "LeftShift",
                "rightshift" | "rshift" | "shiftright" => "RightShift",
                "leftalt" | "lalt" | "altleft" => "LeftAlt",
                "rightalt" | "ralt" | "altgr" | "altright" => "RightAlt",
                "leftsuper" | "lsuper" | "metaleft" | "leftcmd" | "leftcommand" | "lcmd" => "LeftSuper",
                "rightsuper" | "rsuper" | "metaright" | "rightcmd" | "rightcommand" | "rcmd" => "RightSuper",
                "leftoption" | "loption" => "LeftAlt",
                "rightoption" | "roption" => "RightAlt",
                "fn" | "globe" | "function" => "Fn",
                "space" => "Space",
                "esc" | "escape" => "Escape",
                "enter" | "return" => "Enter",
                _ => "",
            };
            if canon.is_empty() {
                if s.len() == 1 {
                    s.to_ascii_uppercase()
                } else {
                    s.to_string()
                }
            } else {
                canon.to_string()
            }
        })
        .collect()
}

/// Builds the bindings for the current settings, merging identical keys into [`Slot::Shared`].
pub fn bindings(hotkeys: &HotkeySettings, command_enabled: bool) -> Vec<Binding> {
    let same = |a: &[String], b: &[String]| {
        let sorted = |t: &[String]| {
            let mut t = t.to_vec();
            t.sort();
            t
        };
        sorted(a) == sorted(b)
    };
    let (dictate, command) = (parse(&hotkeys.dictate), parse(&hotkeys.command));
    let mut out = Vec::new();
    if command_enabled && !dictate.is_empty() && same(&dictate, &command) {
        out.push(Binding { slot: Slot::Shared, tokens: dictate });
    } else {
        out.push(Binding { slot: Slot::Dictate, tokens: dictate });
        if command_enabled {
            out.push(Binding { slot: Slot::Command, tokens: command });
        }
    }
    let meeting = parse(&hotkeys.meeting);
    // A key can only do one thing, and dictating was there first.
    if !out.iter().any(|b| same(&b.tokens, &meeting)) {
        out.push(Binding { slot: Slot::Meeting, tokens: meeting });
    }
    out.retain(|b| !b.tokens.is_empty());
    out
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct HotkeyStatus {
    /// Backend actually in use: "evdev", "portal", "native" or "none".
    pub backend: String,
    pub ok: bool,
    pub message: String,
    /// Human-readable triggers reported by the portal, per slot.
    pub portal_triggers: Vec<(String, String)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_accelerators() {
        assert_eq!(parse("ctrl+alt+space"), vec!["Ctrl", "Alt", "Space"]);
        assert_eq!(parse("RightCtrl"), vec!["RightCtrl"]);
        assert_eq!(parse("Super+d"), vec!["Super", "D"]);
        assert_eq!(parse("rightcmd"), vec!["RightSuper"]);
        assert_eq!(parse("fn"), vec!["Fn"]);
        assert!(Binding { slot: Slot::Shared, tokens: parse("Fn") }.modifier_only());
    }

    #[test]
    fn merges_shared_keys() {
        let keys = |dictate: &str, command: &str, meeting: &str| HotkeySettings {
            dictate: dictate.into(),
            command: command.into(),
            meeting: meeting.into(),
            ..Default::default()
        };
        let slots = |k: HotkeySettings, command: bool| bindings(&k, command).iter().map(|b| b.slot).collect::<Vec<_>>();
        assert_eq!(slots(keys("RightCtrl", "RightCtrl", ""), true), [Slot::Shared]);
        assert_eq!(slots(keys("Ctrl+Alt+D", "Alt+Ctrl+D", ""), false), [Slot::Dictate]);
        assert_eq!(slots(keys("RightCtrl", "RightAlt", "Ctrl+Alt+M"), true), [Slot::Dictate, Slot::Command, Slot::Meeting]);
        assert_eq!(slots(keys("RightCtrl", "RightCtrl", "RightCtrl"), true), [Slot::Shared]);
        assert_eq!(slots(keys("", "", "F9"), true), [Slot::Meeting]);
        assert!(bindings(&keys("RightCtrl", "RightAlt", ""), true)[0].modifier_only());
    }
}
