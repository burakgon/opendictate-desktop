//! The strip shown at the edge of the screen while listening and working.
//!
//! On macOS it is a native panel (see `crate::macos::overlay`): no web view, never takes
//! focus, floats above full-screen apps.
//!
//! On Wayland compositors that support `wlr-layer-shell` (KDE Plasma, Hyprland, Sway, ...)
//! the window becomes a layer surface: it is anchored to the screen edge, never takes keyboard
//! focus and lets clicks pass through. Elsewhere it is a borderless, non-focusable,
//! always-on-top window placed near the bottom of the screen.

#[cfg(not(target_os = "macos"))]
use tauri::{LogicalSize, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use std::time::Duration;

use tauri::AppHandle;

use crate::{ear::Heard, engine::Status, settings::OverlayPosition};

/// After this time the strip is gone in any case. It goes by itself when it has shown everything:
/// the words, how they run to where they are typed, and the tick.
pub const LINGERS: Duration = Duration::from_millis(3600);

#[cfg(not(target_os = "macos"))]
pub const LABEL: &str = "overlay";
/// The strip is up to 560 px wide and 112 high, with 28 px around it for its shadow. So it stands 28 px away from the edge
/// of the screen when the window lies right at it: src/strip/strip.ts.
#[cfg(not(target_os = "macos"))]
const WIDTH: f64 = 616.0;
#[cfg(not(target_os = "macos"))]
const HEIGHT: f64 = 168.0;
/// The strip needs that long to leave.
#[cfg(not(target_os = "macos"))]
const LEAVES: Duration = Duration::from_millis(500);
/// Counts how often the window was shown, so that nobody hides it when it has come back since.
#[cfg(not(target_os = "macos"))]
static SHOWN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Creates the (hidden) overlay. Must be called on the main thread.
#[cfg(target_os = "macos")]
pub fn create(app: &AppHandle, position: OverlayPosition) -> tauri::Result<()> {
    use crate::{
        engine::{Act, Engine, Input, Trigger},
        meetings, tray,
    };
    let ear = tauri::Manager::state::<std::sync::Arc<Engine>>(app).recorder().ear.clone();
    let app = app.clone();
    crate::macos::overlay::create(position, ear, move |act| match act {
        Act::RecordCall => meetings::commands::toggle(&app, Some(meetings::store::Kind::Computer)),
        Act::Show(page) => tray::show_main(&app, Some(&page)),
        Act::Retry => tauri::Manager::state::<std::sync::Arc<Engine>>(&app).send(Input::Trigger(Trigger::Retry)),
        Act::Cancel => tauri::Manager::state::<std::sync::Arc<Engine>>(&app).send(Input::Trigger(Trigger::Cancel)),
    });
    Ok(())
}

/// Creates the (hidden) overlay window.
#[cfg(not(target_os = "macos"))]
pub fn create(app: &AppHandle, position: OverlayPosition) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("overlay.html".into()))
        .title("OpenDictate")
        .inner_size(WIDTH, HEIGHT)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .focusable(false)
        .shadow(false)
        .visible(false)
        .visible_on_all_workspaces(true)
        .build()?;

    #[cfg(target_os = "linux")]
    {
        // Click-through is applied after the window is shown (see `show`): tao panics when
        // asked to change the input region of a window that isn't realized yet.
        linux::give_size(&window);
        let layered = linux::init_layer_shell(&window, position);
        LAYER_SHELL.store(layered, std::sync::atomic::Ordering::Relaxed);
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = position;
        let _ = window.set_ignore_cursor_events(true);
    }
    Ok(())
}

/// Shows the latest status in the native overlay (the web overlay listens to `od://status`).
pub fn update(_app: &AppHandle, status: &Status) {
    #[cfg(target_os = "macos")]
    crate::macos::overlay::update(status);
    #[cfg(not(target_os = "macos"))]
    let _ = status;
}

/// What was heard since the last time, for the web overlay. The native one listens for itself.
pub fn hear(_app: &AppHandle, steps: &[Heard]) {
    #[cfg(target_os = "macos")]
    let _ = steps;
    #[cfg(not(target_os = "macos"))]
    {
        use tauri::Emitter;
        // Three places are more than anybody can see.
        let all: Vec<f32> = steps.iter().flat_map(|h| [h.level, h.hiss]).map(|x| (x * 1000.0).round() / 1000.0).collect();
        let _ = _app.emit_to(LABEL, "od://heard", all);
    }
}

#[cfg(target_os = "linux")]
static LAYER_SHELL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the overlay can be shown without risking focus theft. On Wayland compositors without
/// layer-shell (GNOME) a regular window can't stay on top and might take keyboard focus, which
/// would swallow the pasted text - so the overlay stays off there (sounds + tray still work).
pub fn available() -> bool {
    #[cfg(target_os = "linux")]
    {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
            && std::env::var("GDK_BACKEND").map(|b| !b.starts_with("x11")).unwrap_or(true);
        uses_layer_shell() || !wayland || std::env::var_os("OPENDICTATE_FORCE_OVERLAY").is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn uses_layer_shell() -> bool {
    #[cfg(target_os = "linux")]
    {
        LAYER_SHELL.load(std::sync::atomic::Ordering::Relaxed)
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

#[cfg(not(target_os = "macos"))]
fn place(window: &WebviewWindow, position: OverlayPosition) {
    if uses_layer_shell() {
        #[cfg(target_os = "linux")]
        linux::set_edge(window, position);
        return;
    }
    // Where the pointer is, somebody works.
    let pointer = window.cursor_position().ok().and_then(|p| window.monitor_from_point(p.x, p.y).ok().flatten());
    let monitor = pointer
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let scale = m.scale_factor();
        let area = m.work_area();
        let w = (WIDTH * scale) as i32;
        let h = (HEIGHT * scale) as i32;
        let x = area.position.x + (area.size.width as i32 - w) / 2;
        let y = match position {
            OverlayPosition::Bottom => area.position.y + area.size.height as i32 - h,
            OverlayPosition::Top => area.position.y,
        };
        let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

pub fn show(app: &AppHandle, position: OverlayPosition) {
    if !available() {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        crate::macos::overlay::show(position);
    }
    #[cfg(not(target_os = "macos"))]
    show_window(app, position);
}

#[cfg(not(target_os = "macos"))]
fn show_window(app: &AppHandle, position: OverlayPosition) {
    SHOWN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = app2.get_webview_window(LABEL) {
            if !w.is_visible().unwrap_or(false) {
                log::debug!("overlay: show");
                place(&w, position);
                let _ = w.set_size(LogicalSize::new(WIDTH, HEIGHT));
                // On another screen a pixel may have another size.
                place(&w, position);
                let _ = w.show();
                #[cfg(target_os = "linux")]
                linux::make_click_through(&w);
            }
        }
    });
}

/// The strip tells where it is, as `[x, y, width, height]`, or asks with `None`: does its window have to be cut out around
/// it, because nothing in it can be seen through?
#[tauri::command]
pub fn cut_strip(window: tauri::WebviewWindow, at: Option<[i32; 4]>) -> bool {
    #[cfg(target_os = "linux")]
    return linux::cut(&window, at);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, at);
        false
    }
}

pub fn hide(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        crate::macos::overlay::hide();
    }
    #[cfg(not(target_os = "macos"))]
    hide_window(app);
}

/// The strip leaves first, and then its window is hidden.
#[cfg(not(target_os = "macos"))]
fn hide_window(app: &AppHandle) {
    use std::sync::atomic::Ordering::Relaxed;
    let _ = tauri::Emitter::emit_to(app, LABEL, "od://leave", ());
    let shown = SHOWN.load(Relaxed);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(LEAVES).await;
        let app2 = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let (Some(w), true) = (app2.get_webview_window(LABEL), SHOWN.load(Relaxed) == shown) {
                let _ = w.hide();
            }
        });
    });
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        ffi::{c_int, c_void, CString},
        sync::OnceLock,
    };

    use gtk::prelude::*;
    use libloading::{Library, Symbol};
    use tauri::WebviewWindow;

    use super::{OverlayPosition, HEIGHT, WIDTH};

    const LAYER_OVERLAY: c_int = 3;
    const EDGE_TOP: c_int = 2;
    const EDGE_BOTTOM: c_int = 3;
    const KEYBOARD_NONE: c_int = 0;

    struct LayerShell {
        lib: Library,
    }

    fn lib() -> Option<&'static LayerShell> {
        static LIB: OnceLock<Option<LayerShell>> = OnceLock::new();
        LIB.get_or_init(|| {
            for name in ["libgtk-layer-shell.so.0", "libgtk-layer-shell.so"] {
                if let Ok(lib) = unsafe { Library::new(name) } {
                    return Some(LayerShell { lib });
                }
            }
            log::info!("gtk-layer-shell not installed; the overlay uses a regular window");
            None
        })
        .as_ref()
    }

    impl LayerShell {
        unsafe fn call0<R>(&self, name: &[u8]) -> Option<R> {
            let f: Symbol<unsafe extern "C" fn() -> R> = self.lib.get(name).ok()?;
            Some(f())
        }
        unsafe fn call1(&self, name: &[u8], w: *mut c_void) {
            if let Ok(f) = self.lib.get::<unsafe extern "C" fn(*mut c_void)>(name) {
                f(w)
            }
        }
        unsafe fn call2(&self, name: &[u8], w: *mut c_void, a: c_int) {
            if let Ok(f) = self.lib.get::<unsafe extern "C" fn(*mut c_void, c_int)>(name) {
                f(w, a)
            }
        }
        unsafe fn call3(&self, name: &[u8], w: *mut c_void, a: c_int, b: c_int) {
            if let Ok(f) = self.lib.get::<unsafe extern "C" fn(*mut c_void, c_int, c_int)>(name) {
                f(w, a, b)
            }
        }
    }

    fn is_wayland() -> bool {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
            && std::env::var("GDK_BACKEND").map(|b| !b.starts_with("x11")).unwrap_or(true)
    }

    /// A web view has no size of its own. Without one, GTK begins a window with 200 px on X11 and keeps
    /// that as the least, and a layer surface collapses.
    pub fn give_size(window: &WebviewWindow) {
        let Ok(gtk_window) = window.gtk_window() else { return };
        gtk_window.set_size_request(WIDTH as i32, HEIGHT as i32);
        if let Some(child) = gtk_window.child() {
            child.set_size_request(WIDTH as i32, HEIGHT as i32);
        }
    }

    pub fn init_layer_shell(window: &WebviewWindow, position: OverlayPosition) -> bool {
        if !is_wayland() || std::env::var_os("OPENDICTATE_NO_LAYER_SHELL").is_some() {
            return false;
        }
        let Some(ls) = lib() else { return false };
        let Ok(gtk_window) = window.gtk_window() else { return false };
        unsafe {
            if ls.call0::<c_int>(b"gtk_layer_is_supported\0").unwrap_or(0) == 0 {
                log::info!("compositor has no layer-shell support; using a regular overlay window");
                return false;
            }
            log::debug!("overlay: realized before layer-shell init: {}", gtk_window.is_realized());
            if gtk_window.is_realized() {
                gtk_window.unrealize();
            }
            let ptr = gtk_window.as_ptr() as *mut c_void;
            ls.call1(b"gtk_layer_init_for_window\0", ptr);
            ls.call2(b"gtk_layer_set_layer\0", ptr, LAYER_OVERLAY);
            ls.call2(b"gtk_layer_set_keyboard_mode\0", ptr, KEYBOARD_NONE);
            // It stands beside the panels, not over them.
            ls.call2(b"gtk_layer_set_exclusive_zone\0", ptr, 0);
            if let Ok(f) = ls.lib.get::<unsafe extern "C" fn(*mut c_void, *const std::ffi::c_char)>(b"gtk_layer_set_namespace\0") {
                let ns = CString::new("opendictate").unwrap();
                f(ptr, ns.as_ptr());
            }
        }
        set_edge(window, position);
        log::info!("overlay: using wlr-layer-shell");
        true
    }

    pub fn set_edge(window: &WebviewWindow, position: OverlayPosition) {
        let (Some(ls), Ok(gtk_window)) = (lib(), window.gtk_window()) else { return };
        let ptr = gtk_window.as_ptr() as *mut c_void;
        let (edge, other) = match position {
            OverlayPosition::Bottom => (EDGE_BOTTOM, EDGE_TOP),
            OverlayPosition::Top => (EDGE_TOP, EDGE_BOTTOM),
        };
        unsafe {
            ls.call3(b"gtk_layer_set_anchor\0", ptr, other, 0);
            ls.call3(b"gtk_layer_set_anchor\0", ptr, edge, 1);
        }
    }

    /// On X11 only a compositor lets the desktop be seen through a window. Without one, all of it but the strip would be
    /// black, so nothing else is left of it.
    pub fn cut(window: &WebviewWindow, at: Option<[i32; 4]>) -> bool {
        let Ok(gtk_window) = window.gtk_window() else { return false };
        let solid = WidgetExt::screen(&gtk_window).is_some_and(|s| !s.is_composited());
        if !solid {
            gtk_window.shape_combine_region(None);
        } else if let Some(at) = at {
            let rows: Vec<_> = rows(at).into_iter().map(|[x, y, w, h]| gtk::cairo::RectangleInt::new(x, y, w, h)).collect();
            gtk_window.shape_combine_region(Some(&gtk::cairo::Region::create_rectangles(&rows)));
        }
        solid
    }

    /// The strip has round ends: src/strip/strip.ts.
    fn rows([x, y, w, h]: [i32; 4]) -> Vec<[i32; 4]> {
        let r = f64::from(w.min(h)).min(56.0) / 2.0;
        let row = |i: i32| {
            let middle = f64::from(i) + 0.5;
            let off = (r - middle).max(middle - (f64::from(h) - r)).max(0.0);
            let less = (r - (r * r - off * off).max(0.0).sqrt()).round() as i32;
            [x + less, y + i, w - 2 * less, 1]
        };
        (0..h).map(row).filter(|r| r[2] > 0).collect()
    }

    /// Lets pointer events fall through the transparent overlay.
    pub fn make_click_through(window: &WebviewWindow) {
        if let Ok(gtk_window) = window.gtk_window() {
            let region = gtk::cairo::Region::create();
            gtk_window.input_shape_combine_region(Some(&region));
        }
    }

    #[cfg(test)]
    #[test]
    fn cuts_the_strip_out() {
        let all = rows([100, 20, 200, 44]);
        assert_eq!(all.len(), 44);
        assert_eq!(all[22], [100, 42, 200, 1]);
        assert_eq!(all[0][2], all[43][2]);
        assert!(all[0][2] > 150 && all[0][2] < 180, "{:?}", all[0]);
        assert!(all.iter().all(|r| r[0] - 100 == 300 - (r[0] + r[2])), "the same on both sides");
        // With more to read it is higher, and its sides are straight.
        assert_eq!(rows([0, 0, 500, 112])[30], [0, 30, 500, 1]);
        assert!(rows([0; 4]).is_empty());
    }
}
