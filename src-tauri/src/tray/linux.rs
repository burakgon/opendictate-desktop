//! The desktops on Linux draw the icon themselves (StatusNotifierItem): they are told what it is called and where it
//! lies, and give it the colour of the others next to it. Where there is none of this, as in i3's bar, GTK's old way is
//! left.

use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        LazyLock, OnceLock,
    },
    time::Duration,
};

use ashpd::desktop::settings::{ColorScheme, Settings};
use futures_util::StreamExt;
use ksni::{
    menu::{StandardItem, SubMenu},
    MenuItem, OfflineReason, ToolTip, Tray, TrayMethods,
};
use tauri::AppHandle;
use tokio::sync::watch;

use super::{moon, Entry, Look, Shown};

static WANTED: OnceLock<watch::Sender<Option<Shown>>> = OnceLock::new();

pub fn show(app: &AppHandle, shown: Option<Shown>) {
    let wanted = WANTED.get_or_init(|| {
        let (tell, told) = watch::channel(None);
        tauri::async_runtime::spawn(keep(app.clone(), told));
        tell
    });
    let changed = wanted.send_if_modified(|now| {
        let new = *now != shown;
        if new {
            now.clone_from(&shown);
        }
        new
    });
    if changed {
        old::update(app, shown.as_ref());
    }
}

/// Has the icon be what is wanted, from the first time that it is until OpenDictate ends.
async fn keep(app: AppHandle, mut wanted: watch::Receiver<Option<Shown>>) {
    let folder = lay_out();
    let mut there: Option<ksni::Handle<Icon>> = None;
    tauri::async_runtime::spawn(follow_colours());
    loop {
        let shown = wanted.borrow_and_update().clone();
        let on_light = ON_LIGHT.load(Ordering::Relaxed);
        match (shown, there.take()) {
            (Some(shown), Some(handle)) => {
                handle.update(|icon| (icon.shown, icon.on_light) = (shown, on_light)).await;
                there = Some(handle);
            }
            (Some(shown), None) => {
                let icon = Icon { app: app.clone(), folder: folder.clone(), shown, on_light };
                // The desktop may still be starting, too.
                match icon.assume_sni_available(true).spawn().await {
                    Ok(handle) => {
                        log::info!("tray icon: shown");
                        there = Some(handle);
                    }
                    Err(e) => log::warn!("tray icon: {e}"),
                }
            }
            (None, Some(handle)) => {
                handle.shutdown().await;
                log::info!("tray icon: hidden");
            }
            (None, None) => {}
        }
        if wanted.changed().await.is_err() {
            return;
        }
    }
}

/// Whether the desktop is a light one, for those that leave the colour to us.
static ON_LIGHT: AtomicBool = AtomicBool::new(false);

async fn follow_colours() -> Option<()> {
    let settings = Settings::new().await.ok()?;
    let now = settings.color_scheme().await.unwrap_or_default();
    let mut colours = std::pin::pin!(futures_util::stream::iter([now]).chain(settings.receive_color_scheme_changed().await.ok()?));
    while let Some(scheme) = colours.next().await {
        let light = scheme == ColorScheme::PreferLight;
        if ON_LIGHT.swap(light, Ordering::Relaxed) != light {
            WANTED.get()?.send_modify(|_| {});
        }
    }
    None
}

/// Every look in every size, each on whole pixels.
fn lay_out() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR").or_else(|| std::env::var_os("XDG_CACHE_HOME")).map(PathBuf::from)?;
    // KDE wants the last part to be called so.
    let folder = base.join("opendictate/icons");
    for look in [Look::Rests, Look::Listens, Look::Paused] {
        for on_light in [false, true] {
            // What fits at 22 also fits at one and a half times that, and at twice.
            for (place, size) in [("16x16", 16), ("22x22", 22), ("24x24", 24), ("32x32", 32), ("48x48", 48), ("scalable", 22)] {
                let file = folder.join(format!("hicolor/{place}/status/{}.svg", name(look, on_light)));
                let drawing = draw(look, on_light, size);
                if fs::read_to_string(&file).is_ok_and(|now| now == drawing) {
                    continue;
                }
                let written = fs::create_dir_all(file.parent()?).and_then(|()| fs::write(&file, &drawing));
                if let Err(e) = written {
                    log::warn!("{}: {e}", file.display());
                    return None;
                }
            }
        }
    }
    Some(folder)
}

/// GNOME takes the end of it for a sign that it may choose the colour. There is no other hyphen in it: where KDE doesn't
/// know a name at once, it leaves away what follows the last one, and ends up with the icon of the app. With another
/// drawing it needs another name, or desktops that remember what they have seen would show the old one.
fn name(look: Look, on_light: bool) -> String {
    let word = match look {
        Look::Rests => "Rests",
        Look::Listens => "Listens",
        Look::Paused => "Paused",
    };
    if look != Look::Rests && own_red() {
        return format!("OpenDictateMoon{word}");
    }
    format!("OpenDictateMoon{word}{}-symbolic", if on_light { "OnLight" } else { "" })
}

/// GNOME has a red of its own for what it may colour, a dark one, which is hardly to be seen on its black bar. There ours
/// is left as it is.
fn own_red() -> bool {
    static GNOME: LazyLock<bool> = LazyLock::new(|| std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|d| d == "GNOME")));
    *GNOME
}

/// The colour where nobody gives it one, its class for KDE and for GNOME, and how strong it is.
fn style(look: Look, on_light: bool) -> ([u8; 3], &'static str, &'static str, f32) {
    // GNOME's bar is black for many who have chosen a light desktop. This one can be seen on both.
    let red = if own_red() { [240, 68, 56] } else if on_light { [217, 45, 32] } else { [255, 98, 89] };
    match look {
        Look::Rests => (if on_light { [42, 42, 42] } else { [242, 242, 242] }, "ColorScheme-Text", "", 1.0),
        Look::Listens => (red, "ColorScheme-NegativeText", "error", 1.0),
        Look::Paused => (red, "ColorScheme-NegativeText", "error", 0.55),
    }
}

fn draw(look: Look, on_light: bool, size: u32) -> String {
    let ([r, g, b], kde, gnome, opacity) = style(look, on_light);
    moon::drawing(size, &format!("#{r:02x}{g:02x}{b:02x}"), kde, gnome, opacity)
}

fn pixels(look: Look, on_light: bool, size: u32) -> Vec<u8> {
    let ([r, g, b], _, _, opacity) = style(look, on_light);
    moon::pixels(size, moon::FILL, [r, g, b, (opacity * 255.0) as u8])
}

struct Icon {
    app: AppHandle,
    folder: Option<PathBuf>,
    shown: Shown,
    on_light: bool,
}

impl Icon {
    fn chosen(&self, id: String) {
        // KDE may be a moment late with it.
        super::clicked(ksni::current_xdg_activation_token().or_else(|| {
            std::thread::sleep(Duration::from_millis(2));
            ksni::current_xdg_activation_token()
        }));
        let app = self.app.clone();
        let _ = self.app.run_on_main_thread(move || super::on_menu(&app, &id));
    }

    fn entry(entry: &Entry) -> MenuItem<Icon> {
        // One underscore would mark the letter behind it.
        let plain = |says: &str| says.replace('_', "__");
        match entry {
            Entry::Item(id, says) => {
                let id = id.clone();
                StandardItem { label: plain(says), activate: Box::new(move |icon: &mut Icon| icon.chosen(id.clone())), ..Default::default() }.into()
            }
            Entry::More(says, entries) => SubMenu { label: plain(says), submenu: entries.iter().map(Icon::entry).collect(), ..Default::default() }.into(),
            Entry::Line => MenuItem::Separator,
        }
    }
}

impl Tray for Icon {
    fn id(&self) -> String {
        crate::hotkeys::portal_backend::APP_ID.into()
    }

    fn title(&self) -> String {
        "OpenDictate".into()
    }

    fn icon_name(&self) -> String {
        self.folder.as_ref().map(|_| name(self.shown.look, self.on_light)).unwrap_or_default()
    }

    fn icon_theme_path(&self) -> String {
        self.folder.as_ref().map(|f| f.display().to_string()).unwrap_or_default()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let picture = |size: u32| {
            let mut data = pixels(self.shown.look, self.on_light, size);
            // Here the opacity comes first.
            data.chunks_exact_mut(4).for_each(|p| p.rotate_right(1));
            ksni::Icon { width: size as i32, height: size as i32, data }
        };
        [16, 22, 24, 32, 44, 48].map(picture).into()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip { title: self.title(), description: self.shown.says.clone(), ..Default::default() }
    }

    fn icon_accessible_desc(&self) -> String {
        [self.title(), self.shown.says.clone()].join(" ").trim().into()
    }

    fn x_ayatana_label(&self) -> String {
        self.shown.beside.clone().unwrap_or_default()
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        self.shown.menu.iter().map(Icon::entry).collect()
    }

    fn activate(&mut self, _: i32, _: i32) {
        self.chosen("open".into());
    }

    fn watcher_online(&self) {
        old::use_it(&self.app, false);
    }

    fn watcher_offline(&self, reason: OfflineReason) -> bool {
        log::info!("tray icon: nobody shows it ({reason:?})");
        old::use_it(&self.app, true);
        true
    }
}

/// The way of X11, for bars that know no other.
mod old {
    use std::cell::RefCell;

    use gtk::{
        gdk_pixbuf::{Colorspace, Pixbuf},
        glib::{self, translate::from_glib, Bytes, Object},
        prelude::*,
    };

    use super::*;

    thread_local! {
        /// The icon, and what it shows. Everything here is on the main thread.
        static ICON: RefCell<(Option<Object>, bool, Option<Shown>)> = const { RefCell::new((None, false, None)) };
    }

    /// Whether the new way has come to nothing.
    pub fn use_it(app: &AppHandle, yes: bool) {
        if crate::platform::on_wayland() {
            return;
        }
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let shown = ICON.with_borrow_mut(|(_, used, shown)| {
                *used = yes;
                shown.clone()
            });
            update(&handle, shown.as_ref());
        });
    }

    pub fn update(app: &AppHandle, shown: Option<&Shown>) {
        ICON.with_borrow_mut(|(icon, used, last)| {
            *last = shown.cloned();
            let Some(shown) = shown.filter(|_| *used) else {
                if let Some(icon) = icon {
                    icon.set_property("visible", false);
                }
                return;
            };
            let icon = icon.get_or_insert_with(|| create(app));
            let size = icon.property::<i32>("size").clamp(16, 64);
            icon.set_property("pixbuf", picture(shown.look, size as u32));
            icon.set_property("tooltip-text", ["OpenDictate", &shown.says].map(str::trim).join("\n").trim());
            icon.set_property("visible", true);
        });
    }

    fn create(app: &AppHandle) -> Object {
        // SAFETY: it only names the kind.
        let kind: glib::Type = unsafe { from_glib(gtk::ffi::gtk_status_icon_get_type()) };
        let icon = Object::with_type(kind);
        icon.set_property("title", "OpenDictate");
        let handle = app.clone();
        icon.connect("activate", false, move |_| {
            crate::tray::show_main(&handle, None);
            None
        });
        let handle = app.clone();
        icon.connect("popup-menu", false, move |values| {
            let (button, time) = (values[1].get().unwrap_or(0), values[2].get().unwrap_or(0));
            let entries = ICON.with_borrow(|(_, _, shown)| shown.as_ref().map(|s| s.menu.clone()).unwrap_or_default());
            menu(&handle, &entries).popup_easy(button, time);
            None
        });
        icon.connect("size-changed", false, move |values| {
            let size = values[1].get().unwrap_or(22).clamp(16, 64);
            if let (Ok(icon), Some(look)) = (values[0].get::<Object>(), ICON.with_borrow(|(_, _, shown)| shown.as_ref().map(|s| s.look))) {
                icon.set_property("pixbuf", picture(look, size as u32));
            }
            Some(true.to_value())
        });
        icon
    }

    fn picture(look: Look, size: u32) -> Pixbuf {
        let side = size as i32;
        Pixbuf::from_bytes(&Bytes::from_owned(pixels(look, false, size)), Colorspace::Rgb, true, 8, side, side, side * 4)
    }

    fn menu(app: &AppHandle, entries: &[Entry]) -> gtk::Menu {
        let menu = gtk::Menu::new();
        for entry in entries {
            match entry {
                Entry::Item(id, says) => {
                    let (item, app, id) = (gtk::MenuItem::with_label(says), app.clone(), id.clone());
                    item.connect_activate(move |_| crate::tray::on_menu(&app, &id));
                    menu.append(&item);
                }
                Entry::More(says, entries) => {
                    let item = gtk::MenuItem::with_label(says);
                    item.set_submenu(Some(&self::menu(app, entries)));
                    menu.append(&item);
                }
                Entry::Line => menu.append(&gtk::SeparatorMenuItem::new()),
            }
        }
        menu.show_all();
        menu
    }
}
