//! What is under the page of the main window. The page covers all of it, so this is only seen until the page is there,
//! and beside it while the window grows.

use std::{ffi::c_void, ptr::NonNull};

use block2::RcBlock;
use objc2::{rc::Retained, MainThreadMarker};
use objc2_app_kit::{NSAppearance, NSColor, NSView};
use objc2_foundation::{NSNumber, NSObjectNSKeyValueCoding, NSString};
use objc2_web_kit::WKWebViewConfiguration;

/// A web view that shows what is under it as long as it has no page, instead of a white sheet.
pub fn see_through(mtm: MainThreadMarker) -> Retained<WKWebViewConfiguration> {
    // SAFETY: it takes a boolean. It isn't documented, but it is what Tauri itself sets for a transparent window.
    unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config.setValue_forKey(Some(&NSNumber::new_bool(false)), &NSString::from_str("drawsBackground"));
        config
    }
}

/// Gives the window the ground of its page: `--night` in src/styles/colours.css. `web` is a WKWebView in its window.
/// `night`: it is dark in there, whatever the window looks like.
pub fn lay_ground(web: *mut c_void, night: bool) {
    // SAFETY: the caller has just been given it by Tauri, on the main thread.
    let web: &NSView = unsafe { &*web.cast() };
    let Some(window) = web.window() else { return };
    let shade = RcBlock::new(move |look: NonNull<NSAppearance>| {
        // SAFETY: AppKit hands over the appearance it is about to draw with.
        let dark = night || unsafe { look.as_ref() }.name().to_string().contains("Dark");
        let grey = if dark { 12.0 } else { 222.0 } / 255.0;
        let colour = Retained::autorelease_ptr(NSColor::colorWithSRGBRed_green_blue_alpha(grey, grey, grey, 1.0));
        NonNull::new(colour).expect("a colour")
    });
    // SAFETY: it always returns a colour.
    let ground = unsafe { NSColor::colorWithName_dynamicProvider(None, &shade) };
    window.setBackgroundColor(Some(&ground));
}
