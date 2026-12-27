//! The moon of lines as it stands among the small icons at the edge of the screen. At that size it has to lie on whole
//! pixels, or it is a smudge: so it is drawn for each size, not made smaller from a large one.

/// The part of the square it takes at most.
#[cfg(not(target_os = "macos"))]
pub const FILL: f32 = 0.9;
/// The menu bar of a Mac has more air in it.
#[cfg(target_os = "macos")]
pub const FILL: f32 = 0.78;

const LINES: u32 = 5;

/// A line of it, in pixels.
#[derive(Debug, PartialEq)]
struct Line {
    x: u32,
    y: u32,
    long: u32,
    thick: u32,
}

/// As large as there is room for, with lines that are as thick as the gaps between them, or a pixel thicker.
fn lines(size: u32, fill: f32) -> Vec<Line> {
    let most = (size as f32 * fill) as u32;
    let of = |step: u32| (1 + step.div_ceil(2), 1 + step / 2);
    let height = |(thick, gap): (u32, u32)| LINES * thick + (LINES - 1) * gap;
    let (thick, gap) = (0..).map(of).take_while(|s| height(*s) <= most).last().unwrap_or(of(0));
    let (whole, odd) = (height((thick, gap)), size % 2);
    let radius = whole as f32 / 2.0;
    let top = size.saturating_sub(whole) / 2;
    (0..LINES)
        .map(|i| {
            let y = i * (thick + gap);
            // The ends of a line are round, which takes something away from the outer ones.
            let off = y as f32 + thick as f32 / 2.0 - radius;
            let half = (radius * radius - 0.92 * off * off).max(0.0).sqrt();
            let long = (((2.0 * half - odd as f32) / 2.0).round() as u32 * 2 + odd).clamp(thick, size);
            Line { x: (size - long) / 2, y: top + y, long, thick }
        })
        .collect()
}

/// Red, green, blue and opacity of each pixel.
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub fn pixels(size: u32, fill: f32, [r, g, b, a]: [u8; 4]) -> Vec<u8> {
    const PARTS: u32 = 8;
    let lines = lines(size, fill);
    let covered = |x: u32, y: u32| {
        let Some(l) = lines.iter().find(|l| (l.y..l.y + l.thick).contains(&y) && (l.x..l.x + l.long).contains(&x)) else { return 0 };
        let radius = l.thick as f32 / 2.0;
        let (left, right, middle) = (l.x as f32 + radius, (l.x + l.long) as f32 - radius, l.y as f32 + radius);
        (0..PARTS * PARTS)
            .filter(|n| {
                let at = |pixel: u32, part: u32| pixel as f32 + (part as f32 + 0.5) / PARTS as f32;
                let (px, py) = (at(x, n % PARTS), at(y, n / PARTS));
                (px - px.clamp(left, right)).hypot(py - middle) <= radius
            })
            .count() as u32
    };
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            out.extend([r, g, b, (covered(x, y) * u32::from(a) / (PARTS * PARTS)) as u8]);
        }
    }
    out
}

/// The same as a drawing, for desktops that give it their own colour. KDE does so with what is of the class `kde`: it
/// says there what its colour is, and only what is filled right there gets it. GNOME fills every shape, and those of the
/// class `gnome` in another colour. `colour` is for desktops that do neither.
#[cfg(any(target_os = "linux", test))]
pub fn drawing(size: u32, colour: &str, kde: &str, gnome: &str, opacity: f32) -> String {
    let class = if gnome.is_empty() { String::new() } else { format!(r#" class="{gnome}""#) };
    let lines: String = lines(size, FILL)
        .iter()
        .map(|l| {
            let radius = l.thick as f32 / 2.0;
            format!(r#"<rect{class} x="{}" y="{}" width="{}" height="{}" rx="{radius}"/>"#, l.x, l.y, l.long, l.thick)
        })
        .collect();
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 {size} {size}"><style id="current-color-scheme" type="text/css">.{kde}{{color:{colour}}}</style><g class="{kde}" fill="currentColor" opacity="{opacity}">{lines}</g></svg>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lies_on_whole_pixels_in_the_middle_at_every_size() {
        for (size, fill, whole) in [(16, 0.9, 14), (20, 0.9, 18), (22, 0.9, 18), (24, 0.9, 18), (32, 0.9, 27), (44, 0.9, 36), (18, 0.78, 14), (36, 0.78, 27)] {
            let lines = lines(size, fill);
            assert_eq!(lines.len(), 5);
            let (first, last) = (&lines[0], &lines[4]);
            assert_eq!(last.y + last.thick - first.y, whole, "{size}");
            assert!((size - last.y - last.thick).abs_diff(first.y) <= 1, "{size}");
            for (a, b) in [(0, 4), (1, 3)] {
                assert_eq!(lines[a].long, lines[b].long, "{size}");
            }
            assert!(lines[0].long < lines[1].long && lines[1].long <= lines[2].long);
            assert!(lines.iter().all(|l| 2 * l.x + l.long == size), "{size}: {lines:?}");
        }
        // However small, it is there.
        assert_eq!(lines(8, 0.9).len(), 5);
    }

    #[test]
    fn is_drawn_in_one_colour() {
        let picture = pixels(22, 0.9, [255, 80, 70, 255]);
        assert_eq!(picture.len(), 22 * 22 * 4);
        assert!(picture.chunks(4).all(|p| p[..3] == [255, 80, 70]));
        let at = |x: usize, y: usize| picture[(y * 22 + x) * 4 + 3];
        assert_eq!((at(11, 10), at(11, 12), at(0, 0)), (255, 0, 0));
        // Half as strong is half as strong everywhere.
        assert_eq!(pixels(22, 0.9, [0, 0, 0, 128])[(10 * 22 + 11) * 4 + 3], 128);
    }

    #[test]
    fn takes_the_colour_of_the_desktop() {
        let text = drawing(22, "#f2f2f2", "ColorScheme-NegativeText", "error", 1.0);
        assert!(text.starts_with("<svg ") && text.ends_with("</svg>"));
        assert!(text.contains(r#"<style id="current-color-scheme" type="text/css">.ColorScheme-NegativeText{color:#f2f2f2}</style>"#));
        assert!(text.contains(r#"<g class="ColorScheme-NegativeText" fill="currentColor""#));
        assert_eq!(text.matches(r#"<rect class="error" "#).count(), 5);
        assert_eq!(drawing(22, "#000", "ColorScheme-Text", "", 1.0).matches("<rect x=").count(), 5);
    }
}
