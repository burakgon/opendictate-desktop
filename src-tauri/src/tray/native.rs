//! The icon as macOS and Windows have it.

use parking_lot::Mutex;
#[cfg(windows)]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{TrayIcon, TrayIconBuilder},
    AppHandle, Wry,
};

use super::{moon, Entry, Look, Shown};

const ID: &str = "main";

/// What is there, and how it was drawn.
static LAST: Mutex<Option<(Option<Shown>, Drawn)>> = Mutex::new(None);

pub fn show(app: &AppHandle, shown: Option<Shown>) {
    #[cfg(target_os = "macos")]
    if press::OPEN.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let last = LAST.lock().clone();
    let drawn = Drawn::for_now(shown.as_ref().map_or(Look::Rests, |s| s.look));
    if last.as_ref().is_some_and(|(s, d)| *s == shown && *d == drawn) {
        return;
    }
    let before = last.as_ref().and_then(|(s, _)| s.as_ref());
    if let Err(e) = change(app, before, shown.as_ref(), &drawn, last.as_ref().map(|(_, d)| d)) {
        // After a login that is quicker than the taskbar there is no place for it yet. It gets there with what it was made
        // with, and with everything else the next time.
        log::warn!("the tray icon: {e}");
        return;
    }
    if before.is_some() != shown.is_some() {
        log::info!("tray icon: {}", if shown.is_some() { "shown" } else { "hidden" });
    }
    *LAST.lock() = Some((shown, drawn));
}

/// It is made the first time it is wanted, so that a hidden one never flashes up. From then on it is only hidden.
fn change(app: &AppHandle, before: Option<&Shown>, now: Option<&Shown>, drawn: &Drawn, was: Option<&Drawn>) -> tauri::Result<()> {
    let there = app.tray_by_id(ID);
    let Some(now) = now else {
        return there.map_or(Ok(()), |icon| icon.set_visible(false));
    };
    // On a Mac one that was hidden comes back as a new one, without anything that was put on it.
    let new = before.is_none();
    let icon = match there {
        Some(icon) => icon,
        None => create(app, now, drawn)?,
    };
    if new {
        icon.set_visible(true)?;
        #[cfg(target_os = "macos")]
        press::heed(app, &icon)?;
    }
    if before.is_none_or(|b| b.menu != now.menu) {
        icon.set_menu(Some(menu(app, &now.menu)?))?;
    }
    if new || was != Some(drawn) {
        drawn.put(&icon)?;
    }
    icon.set_tooltip(Some(tip(now)))?;
    #[cfg(target_os = "macos")]
    {
        // How long it has been going on.
        icon.set_title(now.beside.as_deref())?;
        press::name(&icon, ["OpenDictate", &now.says].join(", ").trim_end_matches(", "))?;
    }
    Ok(())
}

fn create(app: &AppHandle, now: &Shown, drawn: &Drawn) -> tauri::Result<TrayIcon> {
    let builder = TrayIconBuilder::with_id(ID);
    // On a Mac a click opens the menu, elsewhere the window.
    #[cfg(target_os = "macos")]
    let builder = builder.show_menu_on_left_click(true);
    #[cfg(windows)]
    let builder = {
        watch(app);
        builder.icon(drawn.picture()).tooltip(tip(now)).show_menu_on_left_click(false).on_tray_icon_event(|icon, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                super::show_main(icon.app_handle(), None);
            }
        })
    };
    #[cfg(not(windows))]
    let _ = (now, drawn);
    builder.build(app)
}

/// What it says when the mouse rests on it.
fn tip(now: &Shown) -> String {
    ["OpenDictate", &now.says].join("\n").trim().into()
}

/// The library opens the menu for the mouse. This is for the keyboard and for VoiceOver, which press the icon like a button.
#[cfg(target_os = "macos")]
mod press {
    use std::{
        cell::RefCell,
        sync::atomic::{AtomicBool, Ordering},
    };

    use objc2::{define_class, msg_send, rc::Retained, runtime::AnyObject, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::NSAccessibility;
    use objc2_foundation::{NSObject, NSString};
    use tauri::{tray::TrayIcon, AppHandle};

    /// As long as the menu is open, the library allows nobody to change the icon. It is looked at again afterwards.
    pub static OPEN: AtomicBool = AtomicBool::new(false);

    thread_local! {
        /// The button doesn't keep it. Main thread only.
        static PRESS: RefCell<Option<Retained<Press>>> = const { RefCell::new(None) };
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and there is no Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "OpenDictateIcon"]
        #[ivars = AppHandle]
        struct Press;

        impl Press {
            #[unsafe(method(press:))]
            fn press(&self, _button: &AnyObject) {
                let app = self.ivars();
                let Some(icon) = app.tray_by_id(super::ID) else { return };
                OPEN.store(true, Ordering::Relaxed);
                let shown = icon.with_inner_tray_icon(|icon| icon.show_menu());
                OPEN.store(false, Ordering::Relaxed);
                if let Err(e) = shown {
                    log::error!("the menu of the tray icon: {e}");
                }
                crate::tray::refresh(app);
            }
        }
    );

    pub fn heed(app: &AppHandle, icon: &TrayIcon) -> tauri::Result<()> {
        let app = app.clone();
        icon.with_inner_tray_icon(move |icon| {
            let (Some(item), Some(mtm)) = (icon.ns_status_item(), MainThreadMarker::new()) else { return };
            let Some(button) = item.button(mtm) else { return };
            let press = Press::alloc(mtm).set_ivars(app);
            // SAFETY: the init of NSObject, and a method that takes the button that was pressed.
            let press: Retained<Press> = unsafe { msg_send![super(press), init] };
            unsafe {
                button.setTarget(Some(&press));
                button.setAction(Some(sel!(press:)));
            }
            PRESS.set(Some(press));
        })
    }

    /// What VoiceOver calls it. A picture says nothing.
    pub fn name(icon: &TrayIcon, name: &str) -> tauri::Result<()> {
        let name = name.to_string();
        icon.with_inner_tray_icon(move |icon| {
            let (Some(item), Some(mtm)) = (icon.ns_status_item(), MainThreadMarker::new()) else { return };
            if let Some(button) = item.button(mtm) {
                button.setAccessibilityLabel(Some(&NSString::from_str(&name)));
            }
        })
    }
}

/// Its items are handled by [`super::on_menu`], like those of the menu bar.
fn menu(app: &AppHandle, entries: &[Entry]) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::new(app)?;
    let key = |id: &str| match id {
        "settings" if cfg!(target_os = "macos") => Some("CmdOrCtrl+,"),
        "quit" if cfg!(target_os = "macos") => Some("CmdOrCtrl+Q"),
        _ => None,
    };
    for entry in entries {
        match entry {
            Entry::Item(id, says) => menu.append(&MenuItem::with_id(app, id, plain(says), true, key(id))?)?,
            Entry::Line => menu.append(&PredefinedMenuItem::separator(app)?)?,
            Entry::More(says, entries) => {
                let more = Submenu::new(app, plain(says), true)?;
                for entry in entries {
                    if let Entry::Item(id, says) = entry {
                        more.append(&MenuItem::with_id(app, id, plain(says), true, None::<&str>)?)?;
                    }
                }
                menu.append(&more)?;
            }
        }
    }
    Ok(menu)
}

/// One of these would mark the letter behind it.
fn plain(says: &str) -> String {
    says.replace('&', "&&")
}

/// Red says that a microphone is on.
#[cfg(target_os = "macos")]
#[derive(Clone, PartialEq)]
struct Drawn(Look);

#[cfg(target_os = "macos")]
impl Drawn {
    fn for_now(look: Look) -> Drawn {
        Drawn(look)
    }

    /// With a picture for each kind of screen, or it would be a smudge on those with large pixels.
    fn put(&self, icon: &TrayIcon) -> tauri::Result<()> {
        use objc2::{AnyThread, MainThreadMarker};
        use objc2_app_kit::{NSBitmapImageRep, NSDeviceRGBColorSpace, NSImage};
        use objc2_foundation::NSSize;

        const POINTS: u32 = 18;
        let look = self.0;
        icon.with_inner_tray_icon(move |inner| {
            let (Some(item), Some(mtm)) = (inner.ns_status_item(), MainThreadMarker::new()) else { return };
            let Some(button) = item.button(mtm) else { return };
            let size = NSSize::new(POINTS.into(), POINTS.into());
            let image = NSImage::initWithSize(NSImage::alloc(), size);
            for scale in [1, 2] {
                let side = POINTS * scale;
                // A template is given its colour by the menu bar.
                let colour = match look {
                    Look::Rests => [0, 0, 0, 255],
                    Look::Listens => [255, 69, 58, 255],
                    Look::Paused => [255, 69, 58, 140],
                };
                let mut pixels = moon::pixels(side, moon::FILL, colour);
                // Here the colour is already as weak as it is going to be.
                for p in pixels.chunks_exact_mut(4) {
                    let a = u16::from(p[3]);
                    p[..3].iter_mut().for_each(|c| *c = (u16::from(*c) * a / 255) as u8);
                }
                // SAFETY: it makes room for itself, for as many pixels as are copied into it.
                unsafe {
                    let Some(picture) = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                        NSBitmapImageRep::alloc(), std::ptr::null_mut(), side as isize, side as isize, 8, 4, true, false, NSDeviceRGBColorSpace, (side * 4) as isize, 32,
                    ) else { return };
                    std::ptr::copy_nonoverlapping(pixels.as_ptr(), picture.bitmapData(), pixels.len());
                    picture.setSize(size);
                    image.addRepresentation(&picture);
                }
            }
            image.setTemplate(look == Look::Rests);
            button.setImage(Some(&image));
        })
    }
}

/// The colour of the taskbar is chosen apart from that of the windows, and Windows doesn't change the icon with it.
#[cfg(windows)]
#[derive(Clone, PartialEq)]
struct Drawn {
    look: Look,
    on_light: bool,
    size: u32,
}

#[cfg(windows)]
const COLOURS: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

#[cfg(windows)]
impl Drawn {
    fn for_now(look: Look) -> Drawn {
        use windows_sys::Win32::UI::{
            HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi},
            WindowsAndMessaging::{FindWindowW, SM_CXSMICON},
        };
        let taskbar: Vec<u16> = "Shell_TrayWnd".encode_utf16().chain([0]).collect();
        // SAFETY: the name ends with a zero, and a window that isn't there has no size.
        let size = unsafe {
            let dpi = match GetDpiForWindow(FindWindowW(taskbar.as_ptr(), std::ptr::null())) {
                0 => GetDpiForSystem(),
                dpi => dpi,
            };
            GetSystemMetricsForDpi(SM_CXSMICON, dpi)
        };
        Drawn { look, on_light: crate::registry::number(COLOURS, "SystemUsesLightTheme") == Some(1), size: size.clamp(16, 64) as u32 }
    }

    fn put(&self, icon: &TrayIcon) -> tauri::Result<()> {
        icon.set_icon(Some(self.picture()))
    }

    fn picture(&self) -> tauri::image::Image<'static> {
        let colour = match (self.look, self.on_light) {
            (Look::Rests, false) => [255, 255, 255, 255],
            (Look::Rests, true) => [27, 27, 27, 255],
            (look, light) => {
                let [r, g, b] = if light { [217, 45, 32] } else { [255, 98, 89] };
                [r, g, b, if look == Look::Paused { 140 } else { 255 }]
            }
        };
        tauri::image::Image::new_owned(moon::pixels(self.size, moon::FILL, colour), self.size, self.size)
    }
}

/// Draws it again when the user chooses other colours.
#[cfg(windows)]
fn watch(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        while crate::registry::wait_for_change(COLOURS) {
            super::refresh(&app);
        }
    });
}
