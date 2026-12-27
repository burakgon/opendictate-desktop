//! Where text is typed: the place of the text cursor on the screen, and later the lines of the
//! text that was put there. Asked through the accessibility API, so only apps that tell it are
//! known: those made with the system's own text fields, and most browsers. All that is done with it
//! is to draw something there, so nobody misses it where it isn't known.

use std::{ffi::c_void, ptr, thread, time::Duration};

use objc2::rc::{autoreleasepool, Retained};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::NSString;

use super::{
    ffi,
    system::{copy_attribute, Cf},
};

/// Seconds an app has to answer. It is asked while the user waits for the text.
const PATIENCE: f32 = 0.03;
/// More lines than that are never drawn on.
const LINES: usize = 6;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Range {
    start: isize,
    long: isize,
}

/// The place of the text cursor. Counted as macOS counts for this, from the top left of the first
/// screen.
pub struct Caret {
    element: Cf,
    start: isize,
    pub at: CGRect,
    /// The text field around it.
    frame: Option<CGRect>,
}

// SAFETY: accessibility elements may be used from any thread, and it is only ever used by one.
unsafe impl Send for Caret {}

/// The cursor in the focused app.
pub fn find() -> Option<Caret> {
    if !super::permissions::accessibility_trusted() {
        return None;
    }
    autoreleasepool(|_| {
        // SAFETY: standard calls on objects we own; every Copy result is released by `Cf`.
        let element = unsafe {
            let system = Cf(ffi::AXUIElementCreateSystemWide());
            if system.0.is_null() {
                return None;
            }
            ffi::AXUIElementSetMessagingTimeout(system.0, PATIENCE);
            let element = copy_attribute(system.0, "AXFocusedUIElement")?;
            ffi::AXUIElementSetMessagingTimeout(element.0, PATIENCE);
            element
        };
        let selected: Range = value(&copy_attribute(element.0, "AXSelectedTextRange")?, ffi::kAXValueTypeCFRange)?;
        let mut caret = Caret { frame: frame(&element), element, start: selected.start, at: CGRect::ZERO };
        caret.at = caret.place(selected.long)?;
        Some(caret)
    })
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

impl Caret {
    /// Where some of the text is.
    fn bounds(&self, start: isize, long: isize) -> Option<CGRect> {
        if start < 0 {
            return None;
        }
        let range = Range { start, long };
        let name = NSString::from_str("AXBoundsForRange");
        let mut found: ffi::CFTypeRef = ptr::null();
        // SAFETY: a range is what this wants, and the box around it is released by `Cf`.
        unsafe {
            let range = Cf(ffi::AXValueCreate(ffi::kAXValueTypeCFRange, ptr::from_ref(&range).cast::<c_void>()));
            if range.0.is_null() {
                return None;
            }
            let err = ffi::AXUIElementCopyParameterizedAttributeValue(self.element.0, Retained::as_ptr(&name).cast(), range.0, &mut found);
            if err != ffi::kAXErrorSuccess || found.is_null() {
                return None;
            }
        }
        value(&Cf(found), ffi::kAXValueTypeCGRect).filter(is_line)
    }

    /// Whether something can be seen, as far as the text field goes.
    fn seen(&self, r: &CGRect) -> bool {
        self.frame.is_none_or(|f| {
            let mid = r.origin.y + r.size.height / 2.0;
            (f.origin.y - 2.0..f.origin.y + f.size.height + 2.0).contains(&mid) && (f.origin.x - 8.0..f.origin.x + f.size.width + 8.0).contains(&r.origin.x)
        })
    }

    /// A cursor has no width, and not every app says where one is. Then it is beside a letter.
    fn place(&self, selected: isize) -> Option<CGRect> {
        let thin = |x: f64, r: CGRect| CGRect::new(CGPoint::new(x, r.origin.y), CGSize::new(1.0, r.size.height));
        let found = if selected > 0 {
            self.bounds(self.start, 1).map(|r| thin(r.origin.x, r))
        } else {
            self.bounds(self.start, 0)
                .map(|r| thin(r.origin.x, r))
                .or_else(|| self.bounds(self.start, 1).map(|r| thin(r.origin.x, r)))
                .or_else(|| self.bounds(self.start - 1, 1).map(|r| thin(r.origin.x + r.size.width, r)))
        };
        // In an empty field it stands at the beginning.
        let empty = || {
            let f = self.frame.filter(|f| self.start == 0 && f.size.height > 12.0 && f.size.width > 40.0)?;
            let high = f.size.height.min(22.0);
            let top = if f.size.height < 44.0 { (f.size.height - high) / 2.0 } else { 6.0 };
            Some(CGRect::new(CGPoint::new(f.origin.x + 7.0, f.origin.y + top), CGSize::new(1.0, high)))
        };
        found.or_else(empty).filter(|r| self.seen(r))
    }

    /// Whether the user is still there.
    fn focused(&self) -> bool {
        // SAFETY: as above.
        unsafe {
            let system = Cf(ffi::AXUIElementCreateSystemWide());
            ffi::AXUIElementSetMessagingTimeout(system.0, PATIENCE);
            copy_attribute(system.0, "AXFocusedUIElement").is_some_and(|now| ffi::CFEqual(now.0, self.element.0))
        }
    }

    /// The lines of the text that was put there, `long` UTF-16 units of it. Waits a moment if the
    /// app doesn't have it yet. Empty, if it doesn't tell, or if somebody types there already.
    pub fn lines(&self, long: usize) -> Vec<CGRect> {
        autoreleasepool(|_| {
            if !self.focused() {
                return vec![];
            }
            for i in 0..3 {
                thread::sleep(Duration::from_millis(if i > 0 { 40 } else { 0 }));
                let now: Option<Range> = copy_attribute(self.element.0, "AXSelectedTextRange").and_then(|v| value(&v, ffi::kAXValueTypeCFRange));
                let Some(now) = now else { return vec![] };
                let end = now.start;
                // Not there yet, or somebody types already.
                if end <= self.start || (end - self.start).abs_diff(long as isize) > 2 {
                    continue;
                }
                let first = self.bounds(self.start, 1);
                let last = self.bounds(end - 1, 1).or_else(|| self.bounds(end - 2, 1));
                let (Some(first), Some(last)) = (first, last) else { return vec![] };
                return between(first, last, self.bounds(self.start, end - self.start), self.frame).into_iter().filter(|r| self.seen(r)).collect();
            }
            vec![]
        })
    }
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
