//! What was said, a little at a time, to go below a picture.

use icu_segmenter::{options::LineBreakOptions, LineSegmenter};

/// How much fits into a row, and how long it stays. A Chinese character is as wide as two letters.
const ROW: usize = 42;
const MOST_MS: i64 = 7000;
/// Less than this isn't cut any further, however slowly it is said.
const LEAST: usize = 24;
/// Longer names are cut off.
const NAME: usize = 24;

pub struct Said {
    pub start: f32,
    pub end: f32,
    pub who: Option<String>,
    pub text: String,
}

#[derive(Debug, PartialEq)]
pub struct Cue {
    /// Milliseconds.
    start: i64,
    end: i64,
    text: String,
}

fn wide(c: char) -> bool {
    super::spaceless(c) || matches!(c, '\u{1100}'..='\u{115F}' | '\u{3130}'..='\u{318F}' | '\u{AC00}'..='\u{D7A3}' | '\u{1F300}'..='\u{1FAFF}')
}

fn width(text: &str) -> usize {
    text.trim_end().chars().map(|c| 1 + usize::from(wide(c))).sum()
}

/// Cuts what was said into pieces that can be read in time, one after the other.
pub fn cues(mut lines: Vec<Said>) -> Vec<Cue> {
    let ms = |secs: f32| (f64::from(secs.max(0.0)) * 1000.0).round() as i64;
    lines.retain(|l| !l.text.trim().is_empty());
    lines.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut out = Vec::new();
    let mut free = 0;
    for (i, l) in lines.iter().enumerate() {
        let (start, text) = (ms(l.start).max(free), l.text.trim());
        // When two speak at once, the first makes room for the second, but not before it can be read.
        let least = start + (width(text) as i64 * 30).max(400);
        let next = lines.get(i + 1).map_or(i64::MAX, |n| ms(n.start));
        let end = ms(l.end).min(next).max(least);
        free = end;
        let name = l.who.as_ref().filter(|w| !w.is_empty()).map(|w| shorten(w) + ": ").unwrap_or_default();
        let pieces = cut(text, width(&name), end - start);
        let all: usize = pieces.iter().map(|p| width(p).max(1)).sum();
        let (mut from, mut said) = (start, 0);
        for (n, piece) in pieces.iter().enumerate() {
            said += width(piece).max(1);
            let until = start + (end - start) * said as i64 / all as i64;
            let text = if n == 0 { format!("{name}{piece}") } else { (*piece).to_string() };
            out.push(Cue { start: from, end: until, text: rows(text.trim()) });
            from = until;
        }
    }
    out
}

fn shorten(name: &str) -> String {
    if width(name) <= NAME {
        return name.into();
    }
    let mut room = NAME;
    let short: String = name.chars().take_while(|c| { room = room.saturating_sub(1 + usize::from(wide(*c))); room > 0 }).collect();
    short.trim_end().to_string() + "…"
}

/// The places where a line may end, in every language, and at least after every row.
fn places(text: &str) -> Vec<usize> {
    let mut out = vec![0];
    for at in LineSegmenter::new_dictionary(LineBreakOptions::default()).segment_str(text).filter(|p| *p > 0) {
        // An address without an end, or somebody's typing.
        let from = out[out.len() - 1];
        if width(&text[from..at]) > ROW {
            let mut row = 0;
            for (i, c) in text[from..at].char_indices() {
                row += 1 + usize::from(wide(c));
                if row > ROW {
                    out.push(from + i);
                    row = 1 + usize::from(wide(c));
                }
            }
        }
        out.push(at);
    }
    out
}

/// Pieces of about the same length, that rather end where a sentence does. `before` is what stands
/// in front of the first one.
fn cut(text: &str, before: usize, ms: i64) -> Vec<&str> {
    let all = width(text) + before;
    let in_time = (all as i64 * MOST_MS / ms.max(1)) as usize;
    let most = in_time.clamp(LEAST, 2 * ROW);
    if all <= most {
        return vec![text];
    }
    let target = all as f32 / all.div_ceil(most) as f32;
    let places = places(text);
    // The best way to get to each place, and where the piece before it begins.
    let mut best: Vec<(f32, usize)> = vec![(f32::MAX, 0); places.len()];
    best[0].0 = 0.0;
    for to in 1..places.len() {
        for from in (0..to).rev() {
            let piece = &text[places[from]..places[to]];
            let size = width(piece) + if from == 0 { before } else { 0 };
            // One that is too long all by itself has to be taken as it is.
            if size > 2 * ROW && from + 1 < to {
                break;
            }
            let ends = match piece.trim_end().chars().next_back() {
                Some('.' | '!' | '?' | '…' | '。' | '！' | '？' | '؟' | '।') => 0.0,
                Some(',' | ';' | ':' | '،' | '、' | '，' | '；' | '：') => 0.1,
                _ => 0.3,
            };
            let cost = best[from].0 + ((size as f32 - target) / target).powi(2) + if to + 1 == places.len() { 0.0 } else { ends };
            if cost < best[to].0 {
                best[to] = (cost, from);
            }
        }
    }
    let mut out = Vec::new();
    let mut to = places.len() - 1;
    while to > 0 {
        let from = best[to].1;
        out.push(text[places[from]..places[to]].trim());
        to = from;
    }
    out.reverse();
    out.retain(|p| !p.is_empty());
    out
}

/// In two rows if it doesn't fit into one, the lower one rather the longer.
fn rows(text: &str) -> String {
    if width(text) <= ROW {
        return text.into();
    }
    let uneven = |at: &usize| {
        let (a, b) = (width(&text[..*at]), width(&text[*at..]));
        a.max(b) * 2 + usize::from(a > b)
    };
    match places(text).into_iter().filter(|p| (1..text.len()).contains(p)).min_by_key(uneven) {
        Some(at) => format!("{}\n{}", text[..at].trim_end(), text[at..].trim_start()),
        None => text.into(),
    }
}

fn stamp(ms: i64, point: char) -> String {
    format!("{:02}:{:02}:{:02}{point}{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

pub fn srt(cues: &[Cue]) -> String {
    let cue = |(i, c): (usize, &Cue)| format!("{}\n{} --> {}\n{}\n\n", i + 1, stamp(c.start, ','), stamp(c.end, ','), c.text.replace("-->", "→"));
    cues.iter().enumerate().map(cue).collect()
}

pub fn vtt(cues: &[Cue]) -> String {
    let escape = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let cue = |c: &Cue| format!("{} --> {}\n{}\n\n", stamp(c.start, '.'), stamp(c.end, '.'), escape(&c.text));
    "WEBVTT\n\n".to_string() + &cues.iter().map(cue).collect::<String>()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(start: f32, end: f32, who: &str, text: &str) -> Said {
        Said { start, end, who: (!who.is_empty()).then(|| who.into()), text: text.into() }
    }

    fn check(cues: &[Cue]) {
        for c in cues {
            assert!(c.end > c.start, "{c:?}");
            let rows: Vec<&str> = c.text.split('\n').collect();
            assert!(rows.len() <= 2 && rows.iter().all(|r| !r.is_empty() && width(r) <= ROW + 14), "{c:?}");
        }
        assert!(cues.windows(2).all(|w| w[0].end <= w[1].start), "{cues:?}");
    }

    #[test]
    fn export_cuts_subtitles() {
        let long = "Bence tarihi ertelemeliyiz, çünkü testler daha bitmedi. Selin bu hafta raporu yazacak, ben de müşteriyi arayıp durumu anlatacağım. Cuma günü tekrar bakarız ve o zaman karar veririz.";
        let found = cues(vec![said(0.0, 2.0, "Ada", "Merhaba."), said(2.0, 14.0, "Can", long)]);
        check(&found);
        assert_eq!(found[0], Cue { start: 0, end: 2000, text: "Ada: Merhaba.".into() });
        assert!(found.len() >= 4 && found[1].text.starts_with("Can: Bence") && !found[2].text.contains("Can:"));
        assert_eq!((found[1].start, found[found.len() - 1].end), (2000, 14_000));
        assert!(found.iter().all(|c| c.end - c.start <= 7000));
        // Nothing gets lost, and no word is cut in two.
        let whole: Vec<String> = found[1..].iter().map(|c| c.text.replace('\n', " ")).collect();
        assert_eq!(whole.join(" "), format!("Can: {long}"));
    }

    #[test]
    fn export_cuts_subtitles_without_spaces() {
        let chinese = "我们今天先讨论一下发布日期的问题，然后再看看测试的结果，因为上个星期有几个客户告诉我们，新的版本在他们的电脑上打不开，所以我们必须先解决这个问题。";
        let thai = "วันนี้เราจะคุยกันเรื่องกำหนดการเปิดตัวผลิตภัณฑ์ใหม่และผลการทดสอบของสัปดาห์ที่แล้วเพราะลูกค้าหลายคนบอกว่ายังใช้งานไม่ได้";
        for text in [chinese, thai, &"x".repeat(400), "https://example.org/a/very/long/address/that/goes/on/and/on/and/on?and=on&and=on&and=on"] {
            let found = cues(vec![said(1.0, 21.0, "", text)]);
            check(&found);
            assert!(found.len() > 1, "{found:?}");
            assert_eq!(found.iter().map(|c| c.text.replace('\n', "")).collect::<String>(), text);
            // No row begins with what belongs to the one before.
            assert!(found.iter().flat_map(|c| c.text.split('\n')).all(|r| !r.starts_with(['，', '。', 'ั', 'ี', 'ำ', '่'])), "{found:?}");
        }
    }

    #[test]
    fn export_keeps_subtitles_apart() {
        // Two at once, one within the other, no length, backwards, no number, and nothing said.
        let found = cues(vec![
            said(5.0, 9.0, "", "Later."),
            said(0.0, 10.0, "", "All the time."),
            said(5.0, 5.0, "", "No time at all."),
            said(6.0, 3.0, "", "Backwards."),
            said(7.0, f32::NAN, "", "Nobody knows."),
            said(8.0, 9.0, "", "  "),
            said(9.0, 9.1, "Dr. Konstantinos Alexandros Papadopoulos-Winterbottom", &"Quickly said, and a lot of it. ".repeat(8)),
        ]);
        check(&found);
        assert!(found.iter().all(|c| !c.text.contains('\0')) && found.len() > 6);
        assert!(found.iter().any(|c| c.text.starts_with("Dr. Konstantinos Alexan…: ")), "{found:?}");
        assert_eq!(cues(vec![]), []);
    }

    #[test]
    fn export_writes_subtitles() {
        let found = cues(vec![said(3661.5, 3663.25, "R&D", "a --> <b>")]);
        assert_eq!(srt(&found), "1\n01:01:01,500 --> 01:01:03,250\nR&D: a → <b>\n\n");
        assert_eq!(vtt(&found), "WEBVTT\n\n01:01:01.500 --> 01:01:03.250\nR&amp;D: a --&gt; &lt;b&gt;\n\n");
        assert_eq!((srt(&[]), vtt(&[])), (String::new(), "WEBVTT\n\n".into()));
    }
}
