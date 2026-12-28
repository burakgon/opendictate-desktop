//! Notices when the user puts right a word that OpenDictate has just typed. It looks at the text field
//! again now and then, through the accessibility API, for a minute or until the focus is elsewhere.
//!
//! What is in the field stays here: it is kept in memory as long as it is watched, and never logged.
//! Only the word, as it was and as it is, is handed on.

use std::{
    ops::Range as Span,
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

use objc2::{rc::autoreleasepool, runtime::AnyObject};
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::{NSNumber, NSString};

use super::{
    caret, ffi, permissions,
    system::{self, copy_attribute, Cf},
};
use crate::{active_app, corrections::corrected};

/// Between two looks: soon at first, then less and less often.
const SOON: Duration = Duration::from_secs(1);
const LATER: Duration = Duration::from_secs(3);
/// Nobody goes back to a text after that.
const LONGEST: Duration = Duration::from_secs(60);
/// How often the text is looked for before it is given up, as an app needs a moment until it has it.
const TRIES: usize = 4;
/// More than that isn't read at once, in UTF-16 units.
const MOST: usize = 4000;
/// Signs on both sides of the text that have to stay the same.
const SIDE: usize = 32;
/// Room for a text that gets longer, and for line breaks an app makes.
const ROOM: usize = 64;

/// Counts the texts. Whoever watches an older one stops.
static TURN: AtomicU64 = AtomicU64::new(0);

/// `typed` was just inserted into the focused field. Calls `found(before, after)` once at most, when
/// somebody has put right one word or short name in it. Returns at once.
pub fn watch(typed: String, found: impl FnOnce(String, String) + Send + 'static) {
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    if typed.encode_utf16().count() > MOST - 2 * SIDE - ROOM || !permissions::accessibility_trusted() {
        return;
    }
    let work = move || {
        if let Some((before, after)) = follow(turn, &typed).filter(|_| is_on(turn)) {
            log::debug!("a word was put right");
            found(before, after);
        }
    };
    if let Err(e) = thread::Builder::new().name("corrections".into()).spawn(work) {
        log::warn!("can't look for corrections: {e}");
    }
}

/// Nobody is to look any longer, for example because the next dictation begins.
pub fn stop() {
    TURN.fetch_add(1, Ordering::SeqCst);
}

fn is_on(turn: u64) -> bool {
    TURN.load(Ordering::SeqCst) == turn
}

fn follow(turn: u64, typed: &str) -> Option<(String, String)> {
    let began = Instant::now();
    let app = system::frontmost_pid()?;
    let mut tries = 0;
    let place = loop {
        thread::sleep(Duration::from_millis(250));
        if !is_on(turn) {
            return None;
        }
        if let Some(place) = autoreleasepool(|_| Place::find(app, typed)) {
            break place;
        }
        tries += 1;
        if tries == TRIES {
            log::debug!("the app doesn't say what is in the field, so corrections aren't seen");
            return None;
        }
    };
    let (mut last, mut wait, mut silent) = (None, SOON, 0);
    while began.elapsed() < LONGEST {
        thread::sleep(wait);
        wait = (wait * 5 / 4).min(LATER);
        if !is_on(turn) {
            return None;
        }
        let now = match autoreleasepool(|_| place.look(app)) {
            Look::Gone => return None,
            // It may only be busy.
            Look::Silent if silent == 2 => return None,
            Look::Silent => {
                silent += 1;
                continue;
            }
            Look::Text(now) => now,
        };
        silent = 0;
        // Somebody may still be at it, so it counts once it has stayed the same.
        if let Some(now) = now.as_ref().filter(|n| last.as_ref() == Some(*n) && **n != place.text) {
            if let Some(pair) = corrected(&place.text, now) {
                return Some(pair);
            }
        }
        last = now;
    }
    None
}

enum Look {
    /// The focus is elsewhere, or the field was emptied: the message was sent.
    Gone,
    /// The app didn't answer.
    Silent,
    /// The text, unless what is around it has changed.
    Text(Option<String>),
}

/// How a field is read.
#[derive(Clone, Copy)]
enum Way {
    Whole,
    /// Only a part of a long one, in UTF-16 units.
    Part { start: usize, long: usize },
}

/// Where the text is.
struct Place {
    field: Cf,
    way: Way,
    text: String,
    before: String,
    after: String,
}

impl Place {
    fn find(app: i32, typed: &str) -> Option<Self> {
        let field = caret::focused()?;
        if system::frontmost_pid() != Some(app) || is_private(app).unwrap_or(true) || pid(&field).and_then(is_private).unwrap_or(false) || is_secure(&field) {
            return None;
        }
        let cursor = caret::cursor(&field).and_then(|c| usize::try_from(c.start).ok());
        let whole = count(&field).is_none_or(|n| n <= MOST).then_some(Way::Whole);
        let part = cursor.map(|at| {
            let long = typed.encode_utf16().count();
            Way::Part { start: at.saturating_sub(long + SIDE + ROOM), long: long + 2 * (SIDE + ROOM) }
        });
        [whole, part].into_iter().flatten().find_map(|way| {
            let all = read(&field, way)?;
            let start = if let Way::Part { start, .. } = way { start } else { 0 };
            let at = locate(&all, typed, cursor.map(|c| c.saturating_sub(start)))?;
            let (before, after) = sides(&all, &at);
            Some((way, all[at].to_string(), before, after))
        })
        .map(|(way, text, before, after)| Self { field, way, text, before, after })
    }

    fn look(&self, app: i32) -> Look {
        if system::frontmost_pid() != Some(app) {
            return Look::Gone;
        }
        let Some(field) = caret::focused() else { return Look::Silent };
        // SAFETY: both are elements that live.
        if !unsafe { ffi::CFEqual(field.0, self.field.0) } || is_secure(&field) {
            return Look::Gone;
        }
        match read(&field, self.way) {
            None => Look::Silent,
            Some(all) if !all.contains(char::is_alphanumeric) => Look::Gone,
            Some(all) => Look::Text(between(&all, &self.before, &self.after, &self.text).map(String::from)),
        }
    }
}

fn pid(element: &Cf) -> Option<i32> {
    let mut pid = 0;
    // SAFETY: a live element, and room for the number.
    (unsafe { ffi::AXUIElementGetPid(element.0, &mut pid) } == ffi::kAXErrorSuccess).then_some(pid)
}

/// Password managers, and terminals that `active_app` doesn't know by these names.
const NEVER: &[&str] = &[
    "com.1password.1password", "com.agilebits.onepassword7", "com.agilebits.onepassword4", "com.bitwarden.desktop", "org.keepassxc.keepassxc", "org.keepassx.keepassxc",
    "com.hicknhacksoftware.macpass", "com.apple.passwords", "com.apple.keychainaccess", "com.dashlane.dashlanephonefinal", "com.lastpass.lastpass",
    "com.lastpass.lastpassmacdesktop", "in.sinew.enpass-desktop", "in.sinew.enpass-desktop.app", "com.keepersecurity.passwordmanager", "me.proton.pass.electron",
    "com.nordsec.nordpass", "com.markmcguill.strongbox", "com.markmcguill.strongbox.pro", "com.markmcguill.strongbox.mac", "com.markmcguill.strongbox.graphene",
    "com.outercorner.secrets", "com.keepassium.ios", "com.keepassium.ios.pro", "com.sibersystems.roboformmac",
    "com.googlecode.iterm2", "dev.warp.warp-stable", "com.raphaelamorim.rio", "org.tabby",
];

/// Whether nobody has to look into an app: it has passwords in it, it is a terminal, or it is ours. Not
/// known for what isn't an app, such as the process that Safari shows a page with.
fn is_private(pid: i32) -> Option<bool> {
    if u32::try_from(pid) == Ok(std::process::id()) {
        return Some(true);
    }
    let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?;
    let names = [app.bundleIdentifier(), app.localizedName()].map(|n| n.map(|n| n.to_string()).unwrap_or_default());
    Some(names.iter().any(|n| is_named_private(n)))
}

fn is_named_private(name: &str) -> bool {
    let small = name.to_lowercase();
    NEVER.contains(&small.as_str()) || small.starts_with("io.github.burakgon.opendictate") || active_app::is_terminal(name)
}

fn is_secure(field: &Cf) -> bool {
    ["AXSubrole", "AXRole"].iter().any(|what| copy_attribute(field.0, what).and_then(|v| text(&v)).is_some_and(|t| t == "AXSecureTextField"))
}

fn text(value: &Cf) -> Option<String> {
    // SAFETY: everything the accessibility API hands out is an object, and it is asked what it is.
    unsafe { &*value.0.cast::<AnyObject>() }.downcast_ref::<NSString>().map(|t| t.to_string())
}

fn count(field: &Cf) -> Option<usize> {
    let value = copy_attribute(field.0, "AXNumberOfCharacters")?;
    // SAFETY: as above.
    unsafe { &*value.0.cast::<AnyObject>() }.downcast_ref::<NSNumber>().map(|n| n.as_usize())
}

fn read(field: &Cf, way: Way) -> Option<String> {
    match way {
        // Not every app says beforehand how much there is, and it may have become more.
        Way::Whole if count(field).is_some_and(|n| n > 2 * MOST) => None,
        Way::Whole => text(&copy_attribute(field.0, "AXValue")?).filter(|t| t.len() <= 8 * MOST),
        Way::Part { start, long } => {
            let long = count(field)?.checked_sub(start)?.min(long);
            caret::string(field, start as isize, long as isize)
        }
    }
}

/// Where `typed` is in `all`. Only letters and digits have to be the same, as apps make other quotes and
/// line breaks. When it is there more than once, it is the one that ends next to the cursor, which is
/// counted in UTF-16 units; or the last one.
fn locate(all: &str, typed: &str, cursor: Option<usize>) -> Option<Span<usize>> {
    let mut units = 0;
    let there: Vec<(char, usize, usize)> = all
        .char_indices()
        .filter_map(|(at, c)| {
            units += c.len_utf16();
            c.is_alphanumeric().then_some((c, at, units))
        })
        .collect();
    let letters: Vec<char> = typed.chars().filter(|c| c.is_alphanumeric()).collect();
    if letters.is_empty() || letters.len() > there.len() {
        return None;
    }
    let found = there.windows(letters.len()).filter(|w| w.iter().zip(&letters).all(|(a, b)| a.0 == *b));
    let ends = |w: &[(char, usize, usize)]| w.last().map_or(0, |l| l.2);
    let best = found.min_by_key(|w| cursor.map_or(usize::MAX - ends(w), |c| c.abs_diff(ends(w))))?;
    let (first, last) = (best.first()?, best.last()?);
    Some(first.1..last.1 + last.0.len_utf8())
}

/// A little of what is on both sides.
fn sides(all: &str, at: &Span<usize>) -> (String, String) {
    let before = &all[..at.start];
    let from = before.char_indices().rev().nth(SIDE - 1).map_or(0, |(i, _)| i);
    (before[from..].into(), all[at.end..].chars().take(SIDE).collect())
}

/// What is between the two sides now. `None` when they aren't what they were.
fn between<'a>(all: &'a str, before: &str, after: &str, was: &str) -> Option<&'a str> {
    // A side that is shorter reaches to the end of the field.
    let (opens, closes) = (before.chars().count() < SIDE, after.chars().count() < SIDE);
    let starts: Vec<usize> = if opens { all.starts_with(before).then_some(before.len()).into_iter().collect() } else { all.match_indices(before).map(|(i, b)| i + b.len()).collect() };
    let ends: Vec<usize> = if closes { all.ends_with(after).then(|| all.len() - after.len()).into_iter().collect() } else { all.match_indices(after).map(|(i, _)| i).collect() };
    // The same words can be there several times. The text has about the length it had.
    let pairs = starts.iter().flat_map(|s| ends.iter().filter(move |e| *e >= s).map(move |e| (*s, *e)));
    let (start, end) = pairs.min_by_key(|(s, e)| (e - s).abs_diff(was.len()))?;
    Some(&all[start..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_was_typed() {
        let all = "Hi 😀 Ask Pria. Then: Ask Pria.\n";
        assert_eq!(locate(all, "Ask Pria. ", None).map(|r| all[r.clone()].to_string() + &r.start.to_string()), Some("Ask Pria24".into()));
        // The cursor is behind the first one: 😀 counts twice.
        assert_eq!(locate(all, "Ask Pria. ", Some(15)), Some(8..16));
        let all = "\u{201c}It\u{2019}s\nfine\u{201d}";
        assert_eq!(locate(all, "\"It's fine\"", None).map(|r| &all[r]), Some("It\u{2019}s\nfine"));
        assert_eq!(locate("Ask Tom", "Ask Pria", None), None);
        assert_eq!(locate("Ask", "👍", None), None);
    }

    #[test]
    fn sees_what_became_of_it() {
        let change = |all: &str, typed: &str, now: &str| {
            let at = locate(all, typed, None).unwrap();
            let (before, after) = sides(all, &at);
            between(now, &before, &after, &all[at]).map(String::from)
        };
        assert_eq!(change("Ask Pria. ", "Ask Pria.", "Ask Priya. ").as_deref(), Some("Ask Priya"));
        assert_eq!(change("Hi! Ask Pria", "Ask Pria", "Hi! Ask Priya").as_deref(), Some("Ask Priya"));
        // Something around it changed, or more was written.
        assert_eq!(change("Hi! Ask Pria", "Ask Pria", "Ho! Ask Priya"), None);
        assert_eq!(change("Ask Pria.", "Ask Pria.", "Ask Priya. Now"), None);
        // In a long text only what is near has to stay.
        let long = |start: &str, name: &str| format!("{start} {} Ask {name}, {} end", "ö lorem ipsum ".repeat(9), "dolor sit ç amet ".repeat(9));
        assert_eq!(change(&long("One", "Pria"), "Ask Pria", &long("Other", "Priya")).as_deref(), Some("Ask Priya"));
    }

    #[test]
    fn leaves_some_apps_alone() {
        for name in ["com.1password.1password", "com.apple.Passwords", "com.apple.Terminal", "com.googlecode.iterm2", "io.github.burakgon.OpenDictate", "net.kovidgoyal.kitty", "dev.warp.Warp-Stable"] {
            assert!(is_named_private(name), "{name}");
        }
        for name in ["com.apple.mail", "com.apple.Notes", "Slack", "com.google.Chrome"] {
            assert!(!is_named_private(name), "{name}");
        }
    }
}
