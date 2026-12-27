//! Where a text was typed: its lines on the screen. Asked through the accessibility API, so only apps
//! that tell it are known: those made with the system's own text fields, and Safari. Chrome, Firefox
//! and what is made with Electron tell it only when a screen reader is at work. They could be made to
//! believe there is one, but that slows them down, and all that is done with it is to draw something
//! there: nobody misses it where it isn't known.
//!
//! It is asked after the text was typed, so nobody waits for it, and the text is looked for before the
//! cursor. So nothing is ever drawn where the text isn't.

use std::{
    ffi::c_void,
    ptr, thread,
    time::{Duration, Instant},
};

use objc2::rc::{autoreleasepool, Retained};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::NSString;

use super::{
    ffi,
    system::{self, copy_attribute, Cf},
};

/// Seconds an app has to answer one question.
const PATIENCE: f32 = 0.25;
/// An app needs a moment before it has the text. After that nobody would see where it comes from.
const WAITS: Duration = Duration::from_millis(240);
/// More lines than that are never drawn on.
const LINES: usize = 6;
/// Apps make more or less letters out of a text than there were: other line breaks, for example.
const ROOM: isize = 24;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Range {
    start: isize,
    long: isize,
}

/// What is in one of the boxes the accessibility API hands out.
fn value<T: Default>(from: &Cf, kind: u32) -> Option<T> {
    let mut out = T::default();
    // SAFETY: `kind` says what is in it, and `T` is that. It is checked before it is written.
    unsafe {
        (ffi::CFGetTypeID(from.0) == ffi::AXValueGetTypeID() && ffi::AXValueGetValue(from.0, kind, ptr::from_mut(&mut out).cast::<c_void>())).then_some(out)
    }
}

fn frame(element: &Cf) -> Option<CGRect> {
    let at: CGPoint = value(&copy_attribute(element.0, "AXPosition")?, ffi::kAXValueTypeCGPoint)?;
    let size: CGSize = value(&copy_attribute(element.0, "AXSize")?, ffi::kAXValueTypeCGSize)?;
    Some(CGRect::new(at, size))
}

/// Whether it can be a line of text.
fn is_line(r: &CGRect) -> bool {
    (6.0..160.0).contains(&r.size.height) && r.size.width >= 0.0 && r.origin.x.is_finite() && r.origin.y.is_finite()
}

/// What the user types into.
fn focused() -> Option<Cf> {
    // SAFETY: the elements are ours, and `Cf` releases them.
    let of = |element: ffi::AXUIElementRef| unsafe {
        let element = Cf(element);
        if element.0.is_null() {
            return None;
        }
        ffi::AXUIElementSetMessagingTimeout(element.0, PATIENCE);
        copy_attribute(element.0, "AXFocusedUIElement")
    };
    // macOS doesn't always know. The app in front does.
    let found = of(unsafe { ffi::AXUIElementCreateSystemWide() }).or_else(|| of(unsafe { ffi::AXUIElementCreateApplication(system::frontmost_pid()?) }))?;
    // SAFETY: as above.
    unsafe { ffi::AXUIElementSetMessagingTimeout(found.0, PATIENCE) };
    Some(found)
}

fn cursor(field: &Cf) -> Option<Range> {
    value(&copy_attribute(field.0, "AXSelectedTextRange")?, ffi::kAXValueTypeCFRange)
}

/// Safari only gets ready to answer when it is asked for the first time, and needs a while for that.
/// So it is asked something while the user still speaks.
pub fn wake() {
    if super::permissions::accessibility_trusted() {
        thread::spawn(|| autoreleasepool(|_| focused().and_then(|f| cursor(&f))));
    }
}

/// The lines of `text`, which was just typed. Counted as macOS counts for this, from the top left of
/// the first screen. Empty, if the app doesn't tell, or if the text isn't there.
pub fn lines(text: &str) -> Vec<CGRect> {
    if !super::permissions::accessibility_trusted() {
        return vec![];
    }
    let began = Instant::now();
    loop {
        if let Some(found) = autoreleasepool(|_| find(&focused()?, text)) {
            log::debug!("the text is in {} lines, found after {} ms", found.len(), began.elapsed().as_millis());
            return found;
        }
        if began.elapsed() > WAITS {
            log::debug!("the app doesn't say where the text is");
            return vec![];
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn find(field: &Cf, text: &str) -> Option<Vec<CGRect>> {
    let end = cursor(field)?.start;
    let from = (end - text.encode_utf16().count() as isize - ROOM).max(0);
    let (first, last) = place(&string(field, from, end - from)?, text)?;
    let (first, long) = (from + first, last - first + 1);
    let (a, z) = (bounds(field, first, 1)?, bounds(field, first + long - 1, 1)?);
    let frame = frame(field);
    Some(between(a, z, bounds(field, first, long), frame).into_iter().filter(|r| seen(frame.as_ref(), r)).collect())
}

/// Where the first letter of `text` is in what is before the cursor, and its last one, in UTF-16
/// units. Only letters and digits have to be the same.
fn place(before: &str, text: &str) -> Option<(isize, isize)> {
    let letters = |t: &str| -> Vec<(char, isize)> {
        let mut at = 0;
        t.chars()
            .filter_map(|c| {
                let i = at;
                at += c.len_utf16() as isize;
                c.is_alphanumeric().then_some((c, i))
            })
            .collect()
    };
    let (there, typed) = (letters(before), letters(text));
    let part = &there[there.len().checked_sub(typed.len())?..];
    let same = part.iter().zip(&typed).all(|(a, b)| a.0 == b.0);
    Some((part.first()?.1, part.last()?.1)).filter(|_| same)
}

/// Asks an app about some of the text in a field.
fn about(field: &Cf, what: &str, start: isize, long: isize) -> Option<Cf> {
    let range = Range { start, long };
    let name = NSString::from_str(what);
    let mut found: ffi::CFTypeRef = ptr::null();
    // SAFETY: a range is what these questions want, and `Cf` releases it and the answer.
    unsafe {
        let range = Cf(ffi::AXValueCreate(ffi::kAXValueTypeCFRange, ptr::from_ref(&range).cast::<c_void>()));
        if range.0.is_null() {
            return None;
        }
        let err = ffi::AXUIElementCopyParameterizedAttributeValue(field.0, Retained::as_ptr(&name).cast(), range.0, &mut found);
        (err == ffi::kAXErrorSuccess && !found.is_null()).then_some(Cf(found))
    }
}

/// Where some of the text is on the screen.
fn bounds(field: &Cf, start: isize, long: isize) -> Option<CGRect> {
    value(&about(field, "AXBoundsForRange", start, long)?, ffi::kAXValueTypeCGRect).filter(is_line)
}

fn string(field: &Cf, start: isize, long: isize) -> Option<String> {
    let found = about(field, "AXStringForRange", start, long)?;
    // SAFETY: a CFString is an NSString, and it is looked at before it is one.
    unsafe { (ffi::CFGetTypeID(found.0) == ffi::CFStringGetTypeID()).then(|| (*found.0.cast::<NSString>()).to_string()) }
}

/// Whether something can be seen, as far as the text field goes.
fn seen(frame: Option<&CGRect>, r: &CGRect) -> bool {
    frame.is_none_or(|f| {
        let mid = r.origin.y + r.size.height / 2.0;
        (f.origin.y - 2.0..f.origin.y + f.size.height + 2.0).contains(&mid) && (f.origin.x - 8.0..f.origin.x + f.size.width + 8.0).contains(&r.origin.x)
    })
}

/// The lines from the first letter to the last one. `all` is what surrounds the whole text.
fn between(first: CGRect, last: CGRect, all: Option<CGRect>, frame: Option<CGRect>) -> Vec<CGRect> {
    let high = first.size.height;
    let end = last.origin.x + last.size.width;
    let line = |x: f64, y: f64, to: f64| CGRect::new(CGPoint::new(x, y), CGSize::new((to - x).max(1.0), high));
    let down = last.origin.y - first.origin.y;
    if down < high * 0.5 {
        return vec![line(first.origin.x, first.origin.y, end)];
    }
    let n = ((down / high).round() as usize + 1).max(2);
    let around = all.or(frame);
    let left = around.map_or(first.origin.x.min(last.origin.x), |r| r.origin.x);
    let right = around.map_or(end.max(first.origin.x), |r| r.origin.x + r.size.width);
    (0..n.min(LINES))
        .map(|i| {
            let y = first.origin.y + down * i as f64 / (n - 1) as f64;
            line(if i == 0 { first.origin.x } else { left }, y, if i == n - 1 { end } else { right })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
        CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
    }

    #[test]
    fn finds_a_text_before_the_cursor() {
        assert_eq!(place("For Friday: Can we meet at 10? ", "Can we meet at 10? "), Some((12, 28)));
        // Other quotes, and a line break more than there was.
        assert_eq!(place("so:\n\n\u{201c}It\u{2019}s 😀 fine\u{201d}\n", "\"It's 😀 fine\"\n"), Some((6, 17)));
        // Something else is there, not yet all of it, or somebody types on already.
        assert_eq!(place("For Friday: Can we meet at 11? ", "Can we meet at 10? "), None);
        assert_eq!(place("meet at 10? ", "Can we meet at 10? "), None);
        assert_eq!(place("Can we meet at 10? A", "Can we meet at 10? "), None);
        // Nothing that could be found.
        assert_eq!(place("Hello 👍", "👍"), None);
    }

    #[test]
    fn finds_the_lines_between_two_letters() {
        assert_eq!(between(rect(100.0, 50.0, 8.0, 20.0), rect(300.0, 50.0, 6.0, 20.0), None, None), [rect(100.0, 50.0, 206.0, 20.0)]);
        let all = rect(20.0, 50.0, 400.0, 60.0);
        assert_eq!(
            between(rect(100.0, 50.0, 8.0, 20.0), rect(60.0, 90.0, 6.0, 20.0), Some(all), None),
            [rect(100.0, 50.0, 320.0, 20.0), rect(20.0, 70.0, 400.0, 20.0), rect(20.0, 90.0, 46.0, 20.0)]
        );
        assert_eq!(between(rect(0.0, 0.0, 8.0, 20.0), rect(60.0, 900.0, 6.0, 20.0), Some(all), None).len(), LINES);
    }
}
