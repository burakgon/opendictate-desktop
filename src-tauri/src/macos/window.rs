//! What the main window is made of. The page draws nothing behind its sidebar: the system's own
//! material lies there, under the web view, and lets the desktop shine through. Controls on the
//! page are of real glass where macOS has it (`-apple-visual-effect` in src/styles/window.css).

use std::ffi::c_void;

use objc2::{rc::Retained, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSColor, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindowOrderingMode,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSNumber, NSObjectNSKeyValueCoding, NSObjectProtocol, NSString};
use objc2_web_kit::WKWebViewConfiguration;

/// As wide as `.side` in src/styles/window.css.
const SIDEBAR: f64 = 268.0;

/// A web view that shows what is under it, and may draw with the system's glass.
pub fn see_through(mtm: MainThreadMarker) -> Retained<WKWebViewConfiguration> {
    // SAFETY: these take a boolean. Neither is documented: the first is what Tauri itself sets for
    // a transparent window, the second is only set where there is such a thing. Without it the page
    // draws its glass on its own.
    unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config.setValue_forKey(Some(&NSNumber::new_bool(false)), &NSString::from_str("drawsBackground"));
        let preferences = config.preferences();
        if preferences.respondsToSelector(sel!(_setUseSystemAppearance:)) {
            preferences.setValue_forKey(Some(&NSNumber::new_bool(true)), &NSString::from_str("useSystemAppearance"));
        }
        config
    }
}

/// Puts the material of sidebars under the web view. `web` is a WKWebView in its window.
pub fn lay_sidebar(web: *mut c_void) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    // SAFETY: the caller has just been given it by Tauri, on the main thread.
    let web: &NSView = unsafe { &*web.cast() };
    let (Some(under), Some(window)) = (unsafe { web.superview() }, web.window()) else { return };
    let height = under.bounds().size.height;
    let side = NSVisualEffectView::initWithFrame(
        NSVisualEffectView::alloc(mtm),
        CGRect::new(CGPoint::ZERO, CGSize::new(SIDEBAR, height)),
    );
    side.setMaterial(NSVisualEffectMaterial::Sidebar);
    side.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    side.setState(NSVisualEffectState::FollowsWindowActiveState);
    side.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable | NSAutoresizingMaskOptions::ViewMaxXMargin);
    under.addSubview_positioned_relativeTo(&side, NSWindowOrderingMode::Below, Some(web));
    // Next to it, until the page is there: about the colour of its paper.
    window.setBackgroundColor(Some(&NSColor::textBackgroundColor()));
}
