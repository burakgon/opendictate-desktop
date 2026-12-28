//! Text as pictures: what there is to read in the strip, and the letters the light turns into.

use objc2::{rc::Retained, runtime::AnyObject, AnyThread};
use objc2_app_kit::{
    NSAttributedStringNSExtendedStringDrawing, NSAttributedStringNSStringDrawing, NSBaselineOffsetAttributeName, NSColor, NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSGraphicsContext, NSLineBreakMode,
    NSMutableParagraphStyle,
    NSParagraphStyleAttributeName, NSStringDrawingOptions,
};
use objc2_core_foundation::{CFRetained, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGBitmapContextGetBytesPerRow, CGBitmapContextGetData, CGColorSpace, CGContext, CGImage,
    CGImageAlphaInfo,
};
use objc2_foundation::{NSAttributedString, NSDictionary, NSNumber, NSString};

pub struct Look<'a> {
    pub font: &'a NSFont,
    pub colour: &'a NSColor,
    /// How high a line is.
    pub line: CGFloat,
    /// At most as many, and as wide.
    pub lines: usize,
    pub wide: CGFloat,
}

fn attributed(text: &str, font: &NSFont, colour: &NSColor, line: Option<(CGFloat, usize)>) -> Retained<NSAttributedString> {
    let style = NSMutableParagraphStyle::new();
    let mut up = 0.0;
    if let Some((line, lines)) = line {
        // In the middle of its line, and not at the bottom of it.
        up = (line - font.ascender() + font.descender()) / 2.0;
        style.setMinimumLineHeight(line);
        style.setMaximumLineHeight(line);
        style.setLineBreakMode(if lines > 1 { NSLineBreakMode::ByWordWrapping } else { NSLineBreakMode::ByTruncatingTail });
    }
    // SAFETY: AppKit constants, each with a value of the kind it is for.
    unsafe {
        let up = NSNumber::new_f64(up);
        let keys = [NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName, NSBaselineOffsetAttributeName];
        let values: [&AnyObject; 4] = [font, colour, &style, &up];
        let all = NSDictionary::from_slices(&keys, &values);
        NSAttributedString::initWithString_attributes(NSAttributedString::alloc(), &NSString::from_str(text), Some(&all))
    }
}

/// Draws into `context` with what AppKit has for that.
fn into(context: &CGContext, draw: impl FnOnce()) {
    let own = NSGraphicsContext::graphicsContextWithCGContext_flipped(context, false);
    let before = NSGraphicsContext::currentContext();
    NSGraphicsContext::setCurrentContext(Some(&own));
    draw();
    NSGraphicsContext::setCurrentContext(before.as_deref());
}

/// A picture of some text, and how large it is in points.
pub fn picture(text: &str, look: &Look, scale: CGFloat) -> Option<(CFRetained<CGImage>, CGSize)> {
    if text.is_empty() {
        return None;
    }
    let text = attributed(text, look.font, look.colour, Some((look.line, look.lines)));
    let how = NSStringDrawingOptions::UsesLineFragmentOrigin | NSStringDrawingOptions::TruncatesLastVisibleLine;
    let most = CGSize::new(look.wide, look.line * look.lines as CGFloat + 1.0);
    let found = text.boundingRectWithSize_options_context(most, how, None).size;
    let size = CGSize::new(found.width.ceil().min(look.wide), (found.height / look.line).round().clamp(1.0, look.lines as CGFloat) * look.line);
    // A little more than the text: some letters lean over their end.
    let [w, h] = [size.width + 2.0, size.height].map(|x| (x * scale).ceil() as usize);
    let space = CGColorSpace::with_name(Some(unsafe { objc2_core_graphics::kCGColorSpaceSRGB }))?;
    // SAFETY: it makes room for itself.
    let context = unsafe { CGBitmapContextCreate(std::ptr::null_mut(), w, h, 8, 0, Some(&space), CGImageAlphaInfo::PremultipliedLast.0) }?;
    CGContext::scale_ctm(Some(&context), scale, scale);
    into(&context, || text.drawWithRect_options_context(CGRect::new(CGPoint::ZERO, CGSize::new(look.wide.min(size.width + 2.0), size.height)), how, None));
    CGBitmapContextCreateImage(Some(&context)).map(|image| (image, CGSize::new(w as CGFloat / scale, h as CGFloat / scale)))
}

/// A picture of pixels: red, green, blue and how much there is of them, already multiplied by that.
fn image(pixels: &mut [u8], across: usize, down: usize) -> Option<CFRetained<CGImage>> {
    assert_eq!(pixels.len(), across * down * 4);
    let space = CGColorSpace::with_name(Some(unsafe { objc2_core_graphics::kCGColorSpaceSRGB }))?;
    // SAFETY: there are that many pixels, and the picture made of them is a copy.
    let context = unsafe { CGBitmapContextCreate(pixels.as_mut_ptr().cast(), across, down, 8, across * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0) }?;
    CGBitmapContextCreateImage(Some(&context))
}

/// From nothing to everything over that many pixels, and two more with everything.
pub fn dusk(wide: usize) -> Option<CFRetained<CGImage>> {
    let mut pixels: Vec<u8> = (0..wide + 2).flat_map(|x| [((x as f32 + 0.5) / wide as f32 * 255.0).min(255.0) as u8; 4]).collect();
    image(&mut pixels, wide + 2, 1)
}

/// A blurred picture of a word, with room around it: what `blur(5px)` makes of it in CSS. It is small,
/// as there is nothing sharp in it.
pub fn haze(text: &str, font: &NSFont, white: u8, line: CGFloat) -> Option<(CFRetained<CGImage>, CGSize)> {
    const ROOM: usize = 14;
    const NEAR: usize = 4;
    let high = line + ROOM as CGFloat * 2.0;
    let base = ROOM as CGFloat + (line - font.ascender() - font.descender()) / 2.0;
    let word = grey(text, font, ROOM as CGFloat, high, base, 1.0)?;
    let (w, h) = (word.across, word.down);
    let mut now: Vec<f32> = word.pixels.iter().map(|p| f32::from(*p)).collect();
    // Three means in a row are as good as a bell.
    for (n, m, step, next) in [(h, w, 1, w), (w, h, w, 1)] {
        for _ in 0..3 {
            let was = now.clone();
            for i in 0..n {
                for j in 0..m {
                    let around = j.saturating_sub(NEAR)..(j + NEAR + 1).min(m);
                    now[i * next + j * step] = around.map(|k| was[i * next + k * step]).sum::<f32>() / (NEAR * 2 + 1) as f32;
                }
            }
        }
    }
    let mut pixels: Vec<u8> = now.iter().flat_map(|a| { let c = (a * f32::from(white) / 255.0) as u8; [c, c, c, *a as u8] }).collect();
    image(&mut pixels, w, h).map(|image| (image, CGSize::new(w as CGFloat, h as CGFloat)))
}

/// A word in grey, as the sheet of letters wants it: its pixels, how many there are in a row, how
/// many rows, and how wide the word is in points.
pub struct Grey {
    pub pixels: Vec<u8>,
    pub across: usize,
    pub down: usize,
    pub wide: CGFloat,
}

/// How wide a word is.
pub fn wide(text: &str, font: &NSFont) -> CGFloat {
    attributed(text, font, &NSColor::whiteColor(), None).size().width
}

/// Draws a word with some room to its left and right. `base` is where its letters stand, from below.
pub fn grey(text: &str, font: &NSFont, room: CGFloat, high: CGFloat, base: CGFloat, scale: CGFloat) -> Option<Grey> {
    let text = attributed(text, font, &NSColor::whiteColor(), None);
    let wide = text.size().width;
    let (across, down) = (((wide + room * 2.0) * scale).ceil() as usize, (high * scale).round() as usize);
    let space = CGColorSpace::new_device_gray()?;
    // SAFETY: it makes room for itself.
    let context = unsafe { CGBitmapContextCreate(std::ptr::null_mut(), across, down, 8, 0, Some(&space), CGImageAlphaInfo::None.0) }?;
    CGContext::set_should_smooth_fonts(Some(&context), false);
    CGContext::scale_ctm(Some(&context), scale, scale);
    // Without the origin of its lines, a rectangle begins where the letters stand.
    into(&context, || text.drawWithRect_options_context(CGRect::new(CGPoint::new(room, base), CGSize::new(wide + room, high)), NSStringDrawingOptions(0), None));
    let (data, each) = (CGBitmapContextGetData(Some(&context)).cast::<u8>(), CGBitmapContextGetBytesPerRow(Some(&context)));
    if data.is_null() {
        return None;
    }
    let mut pixels = Vec::with_capacity(across * down);
    for y in 0..down {
        // SAFETY: the context is that large, and nobody draws into it any more.
        pixels.extend_from_slice(unsafe { std::slice::from_raw_parts(data.add(y * each), across) });
    }
    Some(Grey { pixels, across, down, wide })
}
