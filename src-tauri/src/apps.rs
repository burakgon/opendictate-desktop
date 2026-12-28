//! What an app is called, what it looks like, and what it is for. The history only keeps what
//! `active_app` said: the name of a Mac app in the user's language, on Linux an id or a window class in
//! small letters, on Windows the name of the program's file. All of these are understood here, and
//! bundle ids as well.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use parking_lot::Mutex;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct App {
    pub id: String,
    /// As people know it.
    pub name: String,
    /// A picture as a `data:` URL, 64 pixels wide unless it is an SVG.
    pub icon: Option<String>,
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mail,
    Chat,
    Other,
}

/// An app without a picture may only be on its way, for example while it is updated.
const AGAIN: Duration = Duration::from_secs(60);
#[cfg(not(target_os = "linux"))]
const SIZE: usize = 64;

/// What the system knows about an app.
#[derive(Default)]
struct Found {
    name: Option<String>,
    icon: Option<String>,
}

/// Takes a moment for an app that wasn't asked for before: files are read.
pub fn about(id: &str) -> App {
    static KNOWN: Mutex<Option<HashMap<String, (App, Instant)>>> = Mutex::new(None);
    if let Some((app, at)) = KNOWN.lock().get_or_insert_default().get(id) {
        if app.icon.is_some() || at.elapsed() < AGAIN {
            return app.clone();
        }
    }
    let found = if id.trim().is_empty() { Found::default() } else { system::look(id) };
    let app = App { id: id.into(), name: found.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| name_from(id)), icon: found.icon, kind: kind(id) };
    KNOWN.lock().get_or_insert_default().insert(id.into(), (app.clone(), Instant::now()));
    app
}

/// Quick enough to be asked while somebody waits. A web page is `Other`, whatever is on it.
pub fn kind(id: &str) -> Kind {
    let found = listed(id);
    // "Nachrichten" is what Messages is called on a German Mac.
    #[cfg(target_os = "macos")]
    let found = found.or_else(|| listed(&system::bundle_id(id)?));
    found.map_or(Kind::Other, |(_, kind, _)| *kind)
}

fn url(kind: &str, bytes: &[u8]) -> String {
    format!("data:image/{kind};base64,{}", STANDARD.encode(bytes))
}

type Listed = (&'static str, Kind, &'static [&'static str]);

/// Bundle ids and names on a Mac, desktop ids and window classes on Linux, names of programs on Windows,
/// all in small letters.
#[rustfmt::skip]
const LISTED: &[Listed] = &[
    ("Mail", Kind::Mail, &["com.apple.mail", "mail", "hxoutlook"]),
    ("Outlook", Kind::Mail, &["com.microsoft.outlook", "microsoft outlook", "outlook", "olk"]),
    ("Thunderbird", Kind::Mail, &["org.mozilla.thunderbird", "thunderbird", "thunderbird-default"]),
    ("Betterbird", Kind::Mail, &["eu.betterbird.betterbird", "betterbird"]),
    ("Spark", Kind::Mail, &["com.readdle.sparkdesktop", "com.readdle.sparkdesktop.appstore", "com.readdle.smartemail-mac", "spark", "spark desktop", "spark mail"]),
    ("Mimestream", Kind::Mail, &["com.mimestream.mimestream", "mimestream"]),
    ("Airmail", Kind::Mail, &["it.bloop.airmail2", "com.airmailapp.btb2", "airmail"]),
    ("Superhuman", Kind::Mail, &["com.superhuman.electron", "com.superhuman.mail", "superhuman"]),
    ("Canary Mail", Kind::Mail, &["io.canarymail.mac", "canary mail"]),
    ("Mailspring", Kind::Mail, &["com.mailspring.mailspring", "com.getmailspring.mailspring", "mailspring"]),
    ("MailMate", Kind::Mail, &["com.freron.mailmate", "mailmate"]),
    ("Postbox", Kind::Mail, &["com.postbox-inc.postbox", "postbox"]),
    ("Missive", Kind::Mail, &["com.missiveapp.osx", "missive"]),
    ("Front", Kind::Mail, &["com.frontapp.front", "front"]),
    ("HEY", Kind::Mail, &["com.hey.app.desktop", "hey"]),
    ("Spike", Kind::Mail, &["com.pingapp.app"]),
    ("Shortwave", Kind::Mail, &["com.electron.shortwave", "shortwave"]),
    ("Notion Mail", Kind::Mail, &["notion.mail.id", "notion mail"]),
    ("Proton Mail", Kind::Mail, &["ch.protonmail.desktop", "me.proton.mail", "proton mail", "proton-mail"]),
    ("Tuta", Kind::Mail, &["com.tutanota.tutanota", "tutanota-desktop"]),
    ("eM Client", Kind::Mail, &["em client", "mailclient"]),
    ("Mailbird", Kind::Mail, &["com.getmailbird.mailbird.appstore", "mailbird"]),
    ("The Bat!", Kind::Mail, &["thebat", "thebat64"]),
    ("Geary", Kind::Mail, &["org.gnome.geary", "geary"]),
    ("Evolution", Kind::Mail, &["org.gnome.evolution", "evolution"]),
    ("KMail", Kind::Mail, &["org.kde.kmail2", "org.kde.kmail", "kmail2", "kmail"]),
    ("Kontact", Kind::Mail, &["org.kde.kontact", "kontact"]),
    ("Claws Mail", Kind::Mail, &["org.claws_mail.claws-mail", "claws-mail"]),
    ("Sylpheed", Kind::Mail, &["sylpheed"]),
    ("elementary Mail", Kind::Mail, &["io.elementary.mail"]),
    ("Messages", Kind::Chat, &["com.apple.mobilesms", "com.apple.ichat", "messages"]),
    ("WhatsApp", Kind::Chat, &["net.whatsapp.whatsapp", "desktop.whatsapp", "whatsapp", "whatsapp.root"]),
    ("ZapZap", Kind::Chat, &["com.rtosta.zapzap", "zapzap"]),
    ("Telegram", Kind::Chat, &["ru.keepcoder.telegram", "com.tdesktop.telegram", "org.telegram.desktop", "telegram", "telegram desktop", "telegram lite", "telegram-desktop", "telegramdesktop"]),
    ("Kotatogram", Kind::Chat, &["io.github.kotatogram", "kotatogram"]),
    ("Signal", Kind::Chat, &["org.whispersystems.signal-desktop", "org.signal.signal", "signal", "signal-desktop"]),
    ("Slack", Kind::Chat, &["com.tinyspeck.slackmacgap", "com.slack.slack", "slack"]),
    ("Discord", Kind::Chat, &["com.hnc.discord", "com.hnc.discordcanary", "com.hnc.discordptb", "com.discordapp.discord", "discord", "discord canary", "discord ptb", "discordcanary", "discordptb"]),
    ("Vesktop", Kind::Chat, &["dev.vencord.vesktop", "vesktop"]),
    ("Legcord", Kind::Chat, &["app.legcord.legcord", "legcord"]),
    ("Microsoft Teams", Kind::Chat, &["com.microsoft.teams2", "com.microsoft.teams", "microsoft teams", "ms-teams", "teams", "com.github.ismaelmartinez.teams_for_linux", "teams-for-linux"]),
    ("Element", Kind::Chat, &["im.riot.app", "im.riot.riot", "element", "element-desktop"]),
    ("Fractal", Kind::Chat, &["org.gnome.fractal", "fractal"]),
    ("Nheko", Kind::Chat, &["im.nheko.nheko", "nheko"]),
    ("NeoChat", Kind::Chat, &["org.kde.neochat", "neochat"]),
    ("FluffyChat", Kind::Chat, &["im.fluffychat.fluffychat", "fluffychat"]),
    ("Cinny", Kind::Chat, &["in.cinny.cinny", "cinny"]),
    ("Zulip", Kind::Chat, &["org.zulip.zulip-electron", "org.zulip.zulip", "zulip"]),
    ("Mattermost", Kind::Chat, &["mattermost.desktop", "com.mattermost.desktop", "mattermost", "mattermost-desktop"]),
    ("Rocket.Chat", Kind::Chat, &["chat.rocket", "chat.rocket.rocketchat", "rocket.chat"]),
    ("Beeper", Kind::Chat, &["com.automattic.beeper.desktop", "beeper", "beeper desktop", "beepertexts"]),
    ("Google Chat", Kind::Chat, &["com.google.chat", "google chat"]),
    ("Webex", Kind::Chat, &["cisco-systems.spark", "webex"]),
    ("WeChat", Kind::Chat, &["com.tencent.xinwechat", "com.tencent.wechat", "wechat", "weixin"]),
    ("QQ", Kind::Chat, &["com.tencent.qq", "com.qq.qq", "qq"]),
    ("Lark", Kind::Chat, &["com.electron.lark", "com.larksuite.larkapp", "cn.feishu.feishu", "lark", "larksuite", "feishu"]),
    ("DingTalk", Kind::Chat, &["com.alibaba.dingtalkmac", "com.dingtalk.dingtalk", "dingtalk"]),
    ("LINE", Kind::Chat, &["jp.naver.line.mac", "line"]),
    ("KakaoTalk", Kind::Chat, &["com.kakao.kakaotalkmac", "kakaotalk"]),
    ("Zalo", Kind::Chat, &["com.vng.zalo", "zalo"]),
    ("Viber", Kind::Chat, &["com.viber.osx", "com.viber.viber", "viber", "rakuten viber", "viberpc"]),
    ("Messenger", Kind::Chat, &["com.facebook.archon", "messenger"]),
    ("Caprine", Kind::Chat, &["com.sindresorhus.caprine", "caprine"]),
    ("Skype", Kind::Chat, &["com.skype.skype", "com.skype.client", "skype", "skypeforlinux"]),
    ("Threema", Kind::Chat, &["ch.threema.threema-desktop", "threema"]),
    ("Wire", Kind::Chat, &["com.wearezeta.zclient.mac", "com.wire.wiredesktop", "wire"]),
    // There is a well-known timer called Session, too.
    ("Session", Kind::Chat, &["com.loki-project.messenger-desktop", "network.loki.session", "session-desktop"]),
    ("Keybase", Kind::Chat, &["keybase.electron", "keybase"]),
    ("Ferdium", Kind::Chat, &["org.ferdium.ferdium-app", "com.ferdium.ferdium-app", "org.ferdium.ferdium", "ferdium"]),
    ("Franz", Kind::Chat, &["com.meetfranz.franz", "franz"]),
    ("Dino", Kind::Chat, &["im.dino.dino", "dino"]),
    ("Gajim", Kind::Chat, &["org.gajim.gajim", "gajim"]),
    ("Pidgin", Kind::Chat, &["im.pidgin.pidgin", "pidgin"]),
    ("Polari", Kind::Chat, &["org.gnome.polari", "polari"]),
    ("Konversation", Kind::Chat, &["org.kde.konversation", "konversation"]),
    ("HexChat", Kind::Chat, &["io.github.hexchat", "hexchat"]),
    ("Halloy", Kind::Chat, &["org.squidowl.halloy", "halloy"]),
];

/// An id without what only says that it belongs to a file.
fn bare(id: &str) -> String {
    let id = id.trim().to_lowercase();
    let id = id.rsplit(['/', '\\']).next().unwrap_or_default();
    id.trim_end_matches(".exe").trim_end_matches(".desktop").to_string()
}

fn listed(id: &str) -> Option<&'static Listed> {
    // A desktop id that is called .desktop itself loses too much.
    let (whole, bare) = (id.trim().to_lowercase(), bare(id));
    // Snaps are called after the package and the app in it: signal-desktop_signal-desktop.
    let snap = bare.split_once('_').filter(|(package, app)| package == app).map(|(_, app)| app);
    LISTED.iter().find(|(_, _, ids)| ids.iter().any(|i| *i == whole || *i == bare || Some(*i) == snap))
}

/// Parts of an id that say nothing about whose it is.
const EMPTY: &[&str] = &["app", "application", "client", "desktop", "electron", "gui", "mac", "macos", "osx", "linux", "stable", "main"];

/// A name for an app that isn't there any more.
fn name_from(id: &str) -> String {
    if let Some((name, ..)) = listed(id) {
        return (*name).into();
    }
    let id = id.trim();
    // It is one already. "zoom.us" is one, too.
    let is_file = id.contains(['/', '\\']) || id.to_lowercase().ends_with(".exe");
    if !is_file && (id.contains(' ') || (id.matches('.').count() < 2 && id.chars().any(char::is_uppercase))) {
        return id.into();
    }
    let file = id.rsplit(['/', '\\']).next().unwrap_or(id);
    let file = if file.to_lowercase().ends_with(".exe") { file.get(..file.len() - 4).unwrap_or(file) } else { file };
    let parts: Vec<&str> = if file.matches('.').count() < 2 { vec![file] } else { file.split('.').collect() };
    let own = parts.iter().rev().find(|p| !p.is_empty() && !EMPTY.contains(&p.to_lowercase().as_str())).unwrap_or(&file);
    let words: Vec<String> = own
        .split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut letters = w.chars();
            letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
        })
        .collect();
    if words.is_empty() { id.into() } else { words.join(" ") }
}

#[cfg(target_os = "macos")]
mod system {
    use std::path::{Path, PathBuf};

    use objc2::{
        rc::{autoreleasepool, Retained},
        runtime::AnyObject,
        AnyThread,
    };
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSDeviceRGBColorSpace, NSGraphicsContext, NSImageInterpolation, NSRunningApplication, NSWorkspace};
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::{NSArray, NSDictionary, NSString, NSURLLocalizedNameKey, NSURL};

    use super::*;

    /// Nothing here needs the main thread: NSWorkspace may be asked for apps and icons from any, and the
    /// picture is drawn into a bitmap that nobody else has.
    pub(super) fn look(id: &str) -> Found {
        autoreleasepool(|_| {
            let Some(place) = place(id) else { return Found::default() };
            Found { name: label(&place), icon: icon(&place).map(|png| url("png", &png)) }
        })
    }

    /// Of an app that is running, by the name it goes by.
    pub(super) fn bundle_id(name: &str) -> Option<String> {
        autoreleasepool(|_| Some(running(name)?.bundleIdentifier()?.to_string()))
    }

    fn running(name: &str) -> Option<Retained<NSRunningApplication>> {
        let apps = NSWorkspace::sharedWorkspace().runningApplications();
        apps.iter().find(|a| a.bundleURL().is_some() && a.localizedName().is_some_and(|n| n.to_string() == name))
    }

    fn place(id: &str) -> Option<PathBuf> {
        let by_id = || NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(id))?.to_file_path();
        let by_name = || running(id)?.bundleURL()?.to_file_path();
        id.contains('.').then(by_id).flatten().or_else(by_name).or_else(|| installed(id))
    }

    /// What the Finder calls it.
    fn label(app: &Path) -> Option<String> {
        // SAFETY: a constant of the system's.
        let key = unsafe { NSURLLocalizedNameKey };
        let known = NSURL::from_file_path(app)?.resourceValuesForKeys_error(&NSArray::from_slice(&[key])).ok()?;
        let name = known.objectForKey(key)?.downcast::<NSString>().ok()?.to_string();
        Some(name.trim_end_matches(".app").to_string())
    }

    /// What it says about itself, which is what a running app is called: "Code" for Visual Studio Code.
    fn own_names(app: &Path) -> Vec<String> {
        let read = || {
            let file = NSURL::from_file_path(app.join("Contents/Info.plist"))?;
            // SAFETY: the keys of a property list are strings, and the values are looked at before they are used.
            unsafe { NSDictionary::<NSString, AnyObject>::dictionaryWithContentsOfURL_error(&file) }.ok()
        };
        let Some(info) = read() else { return vec![] };
        let text = |key| Some(info.objectForKey(&NSString::from_str(key))?.downcast::<NSString>().ok()?.to_string());
        ["CFBundleDisplayName", "CFBundleName"].into_iter().filter_map(text).collect()
    }

    /// An app that isn't running, by its name.
    fn installed(name: &str) -> Option<PathBuf> {
        static APPS: Mutex<Option<(HashMap<String, PathBuf>, Instant)>> = Mutex::new(None);
        let mut apps = APPS.lock();
        if !apps.as_ref().is_some_and(|(all, at)| all.contains_key(name) || at.elapsed() < AGAIN) {
            *apps = Some((all(), Instant::now()));
        }
        apps.as_ref()?.0.get(name).filter(|p| p.exists()).cloned()
    }

    fn all() -> HashMap<String, PathBuf> {
        let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications"));
        // Safari lies in the last one, and the Finder in the one before.
        let places = ["/Applications", "/System/Applications", "/System/Library/CoreServices", "/System/Cryptexes/App/System/Applications"];
        let inside = |dir: &Path| -> Vec<PathBuf> { std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect() };
        let is_app = |p: &Path| p.extension().is_some_and(|e| e == "app");
        let mut found = vec![];
        for dir in places.iter().map(PathBuf::from).chain(home) {
            for path in inside(&dir) {
                if is_app(&path) {
                    found.push(path);
                } else if path.extension().is_none() && path.is_dir() {
                    // Utilities, and folders some makers have.
                    found.extend(inside(&path).into_iter().filter(|p| is_app(p)));
                }
            }
        }
        let mut names = HashMap::new();
        for app in &found {
            let file = app.file_stem().map(|n| n.to_string_lossy().into_owned());
            for name in label(app).into_iter().chain(file) {
                names.entry(name).or_insert_with(|| app.clone());
            }
        }
        // What the Finder shows counts more than what an app says.
        for app in &found {
            for name in own_names(app) {
                names.entry(name).or_insert_with(|| app.clone());
            }
        }
        names
    }

    fn icon(app: &Path) -> Option<Vec<u8>> {
        let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(app.to_str()?));
        let side = SIZE as isize;
        // SAFETY: without planes it makes room for the picture itself.
        let bitmap = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(), std::ptr::null_mut(), side, side, 8, 4, true, false, NSDeviceRGBColorSpace, 0, 0,
            )
        }?;
        let own = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
        // Every thread has a current one of its own.
        let before = NSGraphicsContext::currentContext();
        NSGraphicsContext::setCurrentContext(Some(&own));
        own.setImageInterpolation(NSImageInterpolation::High);
        image.drawInRect(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(SIZE as f64, SIZE as f64)));
        own.flushGraphics();
        NSGraphicsContext::setCurrentContext(before.as_deref());
        // SAFETY: there are no properties that could be of a wrong type.
        Some(unsafe { bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?.to_vec())
    }
}

#[cfg(target_os = "linux")]
mod system {
    use gtk::gdk_pixbuf::Pixbuf;

    use super::{desktop::*, *};

    pub(super) fn look(id: &str) -> Found {
        let dirs = crate::active_app::desktop_dirs();
        let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let language = env("LC_ALL").or_else(|| env("LC_MESSAGES")).or_else(|| env("LANG")).unwrap_or_default();
        let Some(entry) = find(id, &dirs, &languages(&language)) else { return Found::default() };
        let home = env("HOME").map(std::path::PathBuf::from).unwrap_or_default();
        let config = env("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), std::path::PathBuf::from);
        let read = |file: &str| std::fs::read_to_string(config.join(file)).unwrap_or_default();
        let chosen = value(&read("kdeglobals"), "Icons", "Theme").or_else(|| value(&read("gtk-3.0/settings.ini"), "Settings", "gtk-icon-theme-name"));
        // Beside every folder with apps is one with icons.
        let mut icons = vec![home.join(".icons")];
        icons.extend(dirs.iter().filter_map(|d| Some(d.parent()?.join("icons"))));
        let icon = entry.icon.and_then(|name| icon_file(&name, &icons, &themes(chosen, &icons))).and_then(|file| picture(&file));
        Found { name: Some(entry.name), icon }
    }

    fn picture(file: &std::path::Path) -> Option<String> {
        if file.extension().is_some_and(|e| e == "svg") {
            return Some(url("svg+xml", &std::fs::read(file).ok()?));
        }
        // Nothing of GTK is needed for this, so it may be done on any thread.
        let small = Pixbuf::from_file_at_scale(file, 64, 64, true).ok()?;
        Some(url("png", &small.save_to_bufferv("png", &[]).ok()?))
    }
}

/// `.desktop` files and folders with icons, as freedesktop.org describes them.
#[cfg(any(target_os = "linux", test))]
mod desktop {
    use std::{
        collections::HashSet,
        fs,
        path::{Path, PathBuf},
    };

    use super::EMPTY;

    /// An SVG that is larger has a photo in it, or worse.
    const LARGEST: u64 = 200 * 1024;

    pub struct Entry {
        pub name: String,
        pub icon: Option<String>,
    }

    /// A value from a file with `[sections]`.
    pub fn value(contents: &str, section: &str, key: &str) -> Option<String> {
        let mut inside = false;
        for line in contents.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                inside = name == section;
            } else if let Some((k, v)) = line.split_once('=').filter(|_| inside) {
                if k.trim() == key {
                    return Some(v.trim().to_string()).filter(|v| !v.is_empty());
                }
            }
        }
        None
    }

    /// What to look for in `Name[…]`, the best first: "sr_RS.UTF-8@latin" → sr_RS@latin, sr_RS, sr@latin, sr.
    pub fn languages(locale: &str) -> Vec<String> {
        let (rest, variant) = locale.split_once('@').map_or((locale, None), |(r, v)| (r, Some(v)));
        let place = rest.split('.').next().unwrap_or_default();
        let language = place.split('_').next().unwrap_or_default();
        if matches!(language, "" | "C" | "POSIX") {
            return vec![];
        }
        let mut all = vec![];
        for name in [place, language] {
            all.extend(variant.map(|v| format!("{name}@{v}")));
            all.push(name.to_string());
        }
        all.dedup();
        all
    }

    /// How well a file is about the app: 0 is best.
    fn fit(id: &str, stem: &str, contents: &str) -> Option<u32> {
        let get = |key| value(contents, "Desktop Entry", key).map(|v| v.to_lowercase());
        let last = |name: &str| name.rsplit('.').next().filter(|l| !EMPTY.contains(l)).map(str::to_string);
        let program = |line: String| {
            // Quotes are only there for a path with spaces, which nobody has.
            let first = line.split_whitespace().next()?.trim_matches('"').to_string();
            first.rsplit('/').next().map(str::to_string)
        };
        let by = if stem == id {
            0
        } else if get("StartupWMClass").is_some_and(|c| c == id) {
            1
        } else if get("X-SnapInstanceName").is_some_and(|n| n == id) || stem.split_once('_').is_some_and(|(_, app)| app == id) {
            2
        } else if last(stem).is_some_and(|l| l == id) || last(id).is_some_and(|l| l == stem) {
            3
        } else if get("Name").is_some_and(|n| n == id) {
            4
        } else if get("Exec").and_then(program).is_some_and(|p| p == id) {
            5
        } else {
            return None;
        };
        // Those that only open links are called like the app itself.
        Some(by + if get("NoDisplay").is_some_and(|v| v == "true") { 10 } else { 0 })
    }

    pub fn find(id: &str, dirs: &[PathBuf], languages: &[String]) -> Option<Entry> {
        let id = id.trim().to_lowercase();
        let mut seen = HashSet::new();
        let mut best: Option<(u32, String)> = None;
        for dir in dirs {
            for file in fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
                let Some(stem) = file.file_name().and_then(|n| n.to_str()?.strip_suffix(".desktop")).map(str::to_lowercase) else { continue };
                if seen.contains(&stem) {
                    continue;
                }
                let Ok(contents) = fs::read_to_string(&file) else { continue };
                let fit = fit(&id, &stem, &contents);
                // The first folder that has it counts, also when it only says that there is none.
                seen.insert(stem);
                if value(&contents, "Desktop Entry", "Hidden").is_some_and(|v| v == "true") {
                    continue;
                }
                if let Some(fit) = fit.filter(|f| best.as_ref().is_none_or(|(b, _)| f < b)) {
                    best = Some((fit, contents));
                }
            }
        }
        let (_, contents) = best?;
        let get = |key: &str| value(&contents, "Desktop Entry", key);
        let name = languages.iter().find_map(|l| get(&format!("Name[{l}]"))).or_else(|| get("Name"))?;
        Some(Entry { name, icon: get("Icon") })
    }

    /// The themes to look in, one after the other. What is in none of the first is in hicolor.
    pub fn themes(chosen: Option<String>, icons: &[PathBuf]) -> Vec<String> {
        let mut all: Vec<String> = chosen.into_iter().collect();
        let mut i = 0;
        while i < all.len() && all.len() < 12 {
            let index = icons.iter().find_map(|d| fs::read_to_string(d.join(&all[i]).join("index.theme")).ok()).unwrap_or_default();
            for next in value(&index, "Icon Theme", "Inherits").unwrap_or_default().split(',').map(str::trim) {
                if !next.is_empty() && next != "hicolor" && !all.iter().any(|t| t == next) {
                    all.push(next.into());
                }
            }
            i += 1;
        }
        for usual in ["hicolor", "breeze", "Adwaita", "Yaru"] {
            if !all.iter().any(|t| t == usual) {
                all.push(usual.into());
            }
        }
        all
    }

    /// "48x48", "48" and "24x24@2x" → 48
    fn pixels(folder: &str) -> Option<u32> {
        let (size, scale) = folder.split_once('@').unwrap_or((folder, "1"));
        let size: u32 = size.split('x').next()?.parse().ok()?;
        size.checked_mul(scale.trim_end_matches('x').parse().ok()?)
    }

    pub fn icon_file(name: &str, icons: &[PathBuf], themes: &[String]) -> Option<PathBuf> {
        let small = |f: &Path| fs::metadata(f).is_ok_and(|m| m.is_file() && m.len() <= LARGEST);
        let is_svg = |f: &Path| f.extension().is_some_and(|e| e == "svg");
        if Path::new(name).is_absolute() {
            return Some(PathBuf::from(name)).filter(|f| if is_svg(f) { small(f) } else { f.is_file() });
        }
        // It is a name, not a way to somewhere else.
        if name.contains('/') {
            return None;
        }
        let name = [".png", ".svg", ".xpm"].iter().find_map(|e| name.strip_suffix(e)).unwrap_or(name);
        for theme in themes {
            let mut best: Option<(u32, PathBuf)> = None;
            for theme in icons.iter().map(|d| d.join(theme)) {
                for one in folders(&theme) {
                    let Some(called) = one.file_name().and_then(|n| n.to_str()) else { continue };
                    // Most have 48x48/apps, some have apps/48.
                    let sizes = if called == "apps" { folders(&one) } else { vec![one.join("apps")] };
                    for dir in sizes {
                        let size = if called == "apps" { dir.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string() } else { called.to_string() };
                        if size.contains("symbolic") {
                            continue;
                        }
                        let (svg, png) = (dir.join(format!("{name}.svg")), dir.join(format!("{name}.png")));
                        let mut offer = |worth: u32, file: PathBuf| {
                            if best.as_ref().is_none_or(|(b, _)| worth < *b) {
                                best = Some((worth, file));
                            }
                        };
                        if small(&svg) {
                            offer(1, svg);
                        }
                        if let Some(size) = pixels(&size).filter(|_| png.is_file()) {
                            offer(if size == 64 { 0 } else if size > 64 { size } else { 100_000 - size }, png);
                        }
                    }
                }
            }
            if let Some((_, file)) = best {
                return Some(file);
            }
        }
        let loose = icons.iter().filter_map(|d| Some(d.parent()?.join("pixmaps")));
        loose.flat_map(|d| ["png", "svg", "xpm"].map(|e| d.join(format!("{name}.{e}")))).find(|f| if is_svg(f) { small(f) } else { f.is_file() })
    }

    fn folders(dir: &Path) -> Vec<PathBuf> {
        fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()
    }
}

#[cfg(target_os = "windows")]
mod system {
    use std::{
        mem,
        path::{Path, PathBuf},
        ptr, slice,
    };

    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        Graphics::Gdi::{DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP},
        Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
            Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
        },
        UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO},
    };

    use super::*;
    use crate::active_app;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn wide_path(path: &Path) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str().encode_wide().chain([0]).collect()
    }

    pub(super) fn look(id: &str) -> Found {
        let Some(path) = place(id) else { return Found::default() };
        Found { name: label(&path), icon: icon(&path).map(|png| url("png", &png)) }
    }

    /// Where a program is that the history only knows the name of: it had the focus, Windows was told
    /// about it, or it is running.
    fn place(id: &str) -> Option<PathBuf> {
        let name = bare(id);
        active_app::path_of(&name).filter(|p| p.is_file()).or_else(|| registered(&name)).or_else(|| running(&name))
    }

    fn registered(name: &str) -> Option<PathBuf> {
        let key = wide(&format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{name}.exe"));
        [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|root| {
            let mut path = [0u16; 1024];
            let mut size = mem::size_of_val(&path) as u32;
            // SAFETY: the key ends with a zero, and `size` tells how many bytes there is room for.
            let failed = unsafe { RegGetValueW(root, key.as_ptr(), ptr::null(), RRF_RT_REG_SZ, ptr::null_mut(), path.as_mut_ptr().cast(), &mut size) };
            let end = path.iter().position(|c| *c == 0)?;
            let path = PathBuf::from(String::from_utf16_lossy(&path[..end]).trim_matches('"'));
            (failed == 0 && path.is_file()).then_some(path)
        })
    }

    fn running(name: &str) -> Option<PathBuf> {
        let file = format!("{name}.exe");
        let mut found = None;
        // SAFETY: the list is closed again, and the entry says how large it is.
        unsafe {
            let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if list == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut entry = PROCESSENTRY32W { dwSize: mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(list, &mut entry);
            while more != 0 && found.is_none() {
                let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                if String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase() == file {
                    found = active_app::program(entry.th32ProcessID);
                }
                more = Process32NextW(list, &mut entry);
            }
            CloseHandle(list);
        }
        found
    }

    /// What the program says it is: "Microsoft Outlook" for OUTLOOK.EXE.
    fn label(path: &Path) -> Option<String> {
        let file = wide_path(path);
        // SAFETY: the file's name ends with a zero, and there is as much room as Windows asked for.
        let block = unsafe {
            let size = GetFileVersionInfoSizeW(file.as_ptr(), ptr::null_mut());
            // In whole numbers of 32 bits, as what is in there expects.
            let mut block = vec![0u32; (size as usize).div_ceil(4)];
            if size == 0 || GetFileVersionInfoW(file.as_ptr(), 0, size, block.as_mut_ptr().cast()) == 0 {
                return None;
            }
            block
        };
        // Texts are counted in signs, and everything else in bytes: `size` is how much one of these is of 16 bits.
        let ask = |what: &str, size: usize| -> Option<&[u16]> {
            let what = wide(what);
            let (mut at, mut long) = (ptr::null_mut(), 0u32);
            // SAFETY: the answer lies in `block`, which lives as long as it.
            let found = unsafe { VerQueryValueW(block.as_ptr().cast(), what.as_ptr(), &mut at, &mut long) } != 0;
            let long = long as usize / size;
            // SAFETY: as above, and no longer than Windows said it is.
            (found && !at.is_null() && long > 0).then(|| unsafe { slice::from_raw_parts(at.cast_const().cast::<u16>(), long) })
        };
        // Two numbers for each language, and the first one will do.
        let language = ask(r"\VarFileInfo\Translation", 2).filter(|l| l.len() >= 2).map(|l| (l[0], l[1]));
        language.into_iter().chain([(0x0409, 0x04b0), (0x0409, 0x04e4)]).find_map(|(language, page)| {
            ["FileDescription", "ProductName"].into_iter().find_map(|what| {
                let text = String::from_utf16_lossy(ask(&format!(r"\StringFileInfo\{language:04x}{page:04x}\{what}"), 1)?);
                let text = text.split('\0').next().unwrap_or_default().trim();
                (!text.is_empty()).then(|| text.trim_end_matches(".exe").to_string())
            })
        })
    }

    fn icon(path: &Path) -> Option<Vec<u8>> {
        // It takes a name of this length and no other.
        let mut file = [0u16; 260];
        let name = wide_path(path);
        file.get_mut(..name.len())?.copy_from_slice(&name);
        let (side, mut icon, mut id) = (SIZE as i32, ptr::null_mut() as HICON, 0u32);
        // SAFETY: there is room for the one icon that is asked for, and what comes with it is given back.
        unsafe {
            let got = PrivateExtractIconsW(file.as_ptr(), 0, side, side, &mut icon, &mut id, 1, 0);
            if got == 0 || got == u32::MAX || icon.is_null() {
                return None;
            }
            let mut parts = ICONINFO::default();
            let known = GetIconInfo(icon, &mut parts) != 0;
            DestroyIcon(icon);
            if !known {
                return None;
            }
            let colours = pixels(parts.hbmColor);
            let mask = pixels(parts.hbmMask);
            DeleteObject(parts.hbmColor);
            DeleteObject(parts.hbmMask);
            png(colours?, mask)
        }
    }

    /// Blue, green, red and how much of it is seen, from the top left.
    ///
    /// # Safety
    /// It has to be a bitmap, or null.
    unsafe fn pixels(bitmap: HBITMAP) -> Option<Vec<u8>> {
        if bitmap.is_null() {
            return None;
        }
        let mut out = vec![0u8; SIZE * SIZE * 4];
        // Less than nothing high: the first line is the upper one.
        let head = BITMAPINFOHEADER {
            biSize: mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE as i32,
            biHeight: -(SIZE as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let mut info = BITMAPINFO { bmiHeader: head, ..Default::default() };
        let screen = GetDC(ptr::null_mut());
        let lines = GetDIBits(screen, bitmap, 0, SIZE as u32, out.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
        ReleaseDC(ptr::null_mut(), screen);
        (lines == SIZE as i32).then_some(out)
    }

    fn png(mut colours: Vec<u8>, mask: Option<Vec<u8>>) -> Option<Vec<u8>> {
        // Old icons don't say how much is seen. Their mask is white where nothing is.
        let old = colours.chunks_exact(4).all(|p| p[3] == 0);
        for (i, p) in colours.chunks_exact_mut(4).enumerate() {
            p.swap(0, 2);
            if old {
                p[3] = if mask.as_ref().is_some_and(|m| m[i * 4] != 0) { 0 } else { 255 };
            }
        }
        let mut out = vec![];
        let mut file = png::Encoder::new(&mut out, SIZE as u32, SIZE as u32);
        file.set_color(png::ColorType::Rgba);
        file.set_depth(png::BitDepth::Eight);
        let mut file = file.write_header().ok()?;
        file.write_image_data(&colours).ok()?;
        file.finish().ok()?;
        Some(out)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn knows_a_program_of_windows() {
            let app = super::super::about("explorer");
            assert!(app.name.contains("Explorer") && app.icon.is_some_and(|i| i.starts_with("data:image/png;base64,")), "{}", app.name);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use super::{desktop::*, *};

    #[test]
    fn tells_mail_from_chat() {
        for id in ["com.apple.mail", "Mail", "OUTLOOK.EXE", "olk", "org.gnome.Geary", "org.mozilla.thunderbird", "Microsoft Outlook", "org.kde.kmail2", "thunderbird_thunderbird"] {
            assert_eq!(kind(id), Kind::Mail, "{id}");
        }
        for id in ["com.tinyspeck.slackmacgap", "Slack", "slack.exe", "org.telegram.desktop", "telegram-desktop_telegram-desktop", "ms-teams", "com.apple.MobileSMS", "signal", "Rocket.Chat"] {
            assert_eq!(kind(id), Kind::Chat, "{id}");
        }
        for id in ["", "firefox", "com.apple.Safari", "Google Chrome", "chrome-mail.google.com__-default", "code", "org.kde.konsole", "mail_reader"] {
            assert_eq!(kind(id), Kind::Other, "{id}");
        }
    }

    #[test]
    fn lists_every_id_once_and_in_small_letters() {
        let mut seen = std::collections::HashSet::new();
        for id in LISTED.iter().flat_map(|(_, _, ids)| *ids) {
            assert!(seen.insert(id) && *id == id.to_lowercase(), "{id}");
        }
    }

    #[test]
    fn finds_a_name_in_an_id() {
        for (id, name) in [
            ("com.tinyspeck.slackmacgap", "Slack"),
            ("org.telegram.desktop", "Telegram"),
            ("com.acme.desktop", "Acme"),
            ("org.gnome.TextEditor", "TextEditor"),
            ("brave-browser", "Brave Browser"),
            ("firefox", "Firefox"),
            ("notepad.exe", "Notepad"),
            (r"C:\Program Files\Acme\acme_writer.exe", "Acme Writer"),
            ("Visual Studio Code", "Visual Studio Code"),
            ("zoom.us", "Zoom.us"),
            ("Karten", "Karten"),
            ("", ""),
        ] {
            assert_eq!(name_from(id), name, "{id}");
        }
    }

    #[test]
    fn an_app_that_is_gone_still_has_a_name() {
        let app = about("com.example.long-gone");
        assert_eq!((app.name.as_str(), app.icon), ("Long Gone", None));
    }

    #[test]
    fn knows_which_language_to_look_for() {
        assert_eq!(languages("tr_TR.UTF-8"), ["tr_TR", "tr"]);
        assert_eq!(languages("sr_RS.UTF-8@latin"), ["sr_RS@latin", "sr_RS", "sr@latin", "sr"]);
        assert_eq!(languages("de"), ["de"]);
        assert!(languages("C.UTF-8").is_empty() && languages("").is_empty());
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("opendictate-apps-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }

        fn write(&self, file: &str, contents: &str) {
            let file = self.0.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, contents).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finds_desktop_files() {
        let f = Folder::new("files");
        f.write("sys/code.desktop", "[Desktop Entry]\nName=Visual Studio Code\nIcon=vscode\nExec=/usr/share/code/code %F\nStartupWMClass=Code\n\n[Desktop Action new]\nName=New Window\nIcon=other\n");
        f.write("sys/code-url-handler.desktop", "[Desktop Entry]\nName=Code - URL Handler\nNoDisplay=true\nStartupWMClass=Code\n");
        f.write("sys/org.gnome.Calendar.desktop", "[Desktop Entry]\nName=Calendar\nName[tr]=Takvim\nName[de]=Kalender\nIcon=org.gnome.Calendar\n");
        f.write("sys/signal-desktop_signal-desktop.desktop", "[Desktop Entry]\nName=Signal\nIcon=/snap/signal/icon.png\n");
        f.write("sys/gone.desktop", "[Desktop Entry]\nName=Gone\n");
        f.write("user/gone.desktop", "[Desktop Entry]\nHidden=true\n");
        let dirs = [f.0.join("user"), f.0.join("sys")];
        let name = |id: &str, language: &str| find(id, &dirs, &languages(language)).map(|e| e.name);
        assert_eq!(name("code", "tr_TR.UTF-8").as_deref(), Some("Visual Studio Code"));
        assert_eq!(name("org.gnome.calendar", "tr_TR.UTF-8").as_deref(), Some("Takvim"));
        assert_eq!(name("calendar", "de_AT.UTF-8").as_deref(), Some("Kalender"));
        assert_eq!(name("signal-desktop", "C").as_deref(), Some("Signal"));
        assert_eq!(name("gone", "C"), None);
        assert_eq!(name("something", "C"), None);
        assert_eq!(find("code", &dirs, &[]).unwrap().icon.as_deref(), Some("vscode"));
    }

    #[test]
    fn finds_icons() {
        let f = Folder::new("icons");
        f.write("icons/hicolor/16x16/apps/a.png", "");
        f.write("icons/hicolor/256x256/apps/a.png", "");
        f.write("icons/hicolor/128x128/apps/a.png", "");
        f.write("icons/hicolor/symbolic/apps/a.svg", "<svg/>");
        f.write("icons/hicolor/scalable/apps/b.svg", "<svg/>");
        f.write("icons/hicolor/48x48/apps/b.png", "");
        f.write("icons/hicolor/32x32@2/apps/b.png", "");
        f.write("icons/hicolor/scalable/apps/large.svg", &"x".repeat(300_000));
        f.write("icons/Mine/index.theme", "[Icon Theme]\nName=Mine\nInherits=Theirs,hicolor\n");
        f.write("icons/Theirs/apps/48/c.svg", "<svg/>");
        f.write("pixmaps/d.png", "");
        let icons = [f.0.join("icons")];
        let themes = themes(Some("Mine".into()), &icons);
        assert_eq!(themes[..3], ["Mine", "Theirs", "hicolor"]);
        let file = |name: &str| icon_file(name, &icons, &themes).map(|p| p.strip_prefix(&f.0).unwrap().to_str().unwrap().replace('\\', "/"));
        assert_eq!(file("a").as_deref(), Some("icons/hicolor/128x128/apps/a.png"));
        assert_eq!(file("b.png").as_deref(), Some("icons/hicolor/32x32@2/apps/b.png"));
        assert_eq!(file("c").as_deref(), Some("icons/Theirs/apps/48/c.svg"));
        assert_eq!(file("d").as_deref(), Some("pixmaps/d.png"));
        assert_eq!(file("large"), None);
        assert_eq!(file("../pixmaps/d"), None);
        assert_eq!(file(f.0.join("pixmaps/d.png").to_str().unwrap()).as_deref(), Some("pixmaps/d.png"));
    }

    /// Apps every Mac has. `OD_PICTURES=/some/folder` puts their icons there.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "asks the system"]
    fn knows_the_apps_of_a_mac() {
        for (id, name) in [("com.apple.mail", "Mail"), ("com.apple.Safari", "Safari"), ("com.apple.Notes", "Notes"), ("Calculator", "Calculator"), ("Safari", "Safari"), ("Terminal", "Terminal")] {
            let began = Instant::now();
            let app = about(id);
            println!("{id}: {} in {:?}, {} bytes", app.name, began.elapsed(), app.icon.as_ref().map_or(0, String::len));
            let png = STANDARD.decode(app.icon.expect("an icon").strip_prefix("data:image/png;base64,").expect("a PNG")).unwrap();
            assert_eq!((&png[16..20], &png[20..24]), (&[0, 0, 0, 64][..], &[0, 0, 0, 64][..]));
            if let Some(to) = std::env::var_os("OD_PICTURES") {
                fs::write(PathBuf::from(to).join(format!("{id}.png")), png).unwrap();
            }
            println!("  expected {name} on an English Mac");
        }
        let began = Instant::now();
        assert_eq!(kind("Something nobody has"), Kind::Other);
        println!("the kind of an unknown app in {:?}", began.elapsed());
    }
}
