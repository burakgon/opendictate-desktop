//! What a model has passed over is listened to again. Whisper leaves out a sentence now and then,
//! most often at the end of the 30 seconds it takes in at a time, and doesn't say so.

use std::ops::Range;

use super::protocol::{unspaced, Part, Text};
use crate::{engine::is_credit, meetings::speech};

/// Models are only roughly right about when something begins and ends.
const ROUGHLY: f32 = 0.5;
/// Seconds of speech that nothing is written down for, until it is worth another try.
const MISSING: f32 = 1.8;

/// Where somebody speaks, and nothing is written down.
pub fn passed_over(samples: &[f32], text: &Text) -> Vec<Range<usize>> {
    // Whoever hears nothing at all won't hear more the second time.
    if text.parts.is_empty() {
        return vec![];
    }
    let known: Vec<Range<f32>> = text.parts.iter().map(|p| p.start - ROUGHLY..p.end + ROUGHLY).collect();
    speech::find_beyond(samples, &known)
}

/// Where far less is written down than this person says in that time, the worst first.
pub fn too_short(samples: &[f32], text: &Text) -> Vec<Range<usize>> {
    let exact: Vec<Range<f32>> = text.parts.iter().map(|p| p.start..p.end).collect();
    let spoken = speech::spoken(samples, &exact);
    let letters: Vec<f32> = text.parts.iter().map(|p| p.text.chars().filter(|c| c.is_alphanumeric()).count() as f32).collect();
    // Seconds per letter, as this person speaks.
    let mut paces: Vec<f32> = spoken.iter().zip(&letters).filter(|(s, n)| **s > 1.0 && **n > 0.0).map(|(s, n)| s / n).collect();
    paces.sort_by(f32::total_cmp);
    // With one or two there is nothing to compare.
    if paces.len() < 3 {
        return vec![];
    }
    let pace = paces[paces.len() / 2];
    let mut out: Vec<(f32, Range<usize>)> = vec![];
    for (i, at) in exact.iter().enumerate() {
        let (usual, range) = (letters[i] * pace, speech::samples(at.start)..speech::samples(at.end).min(samples.len()));
        if spoken[i] > usual * 1.4 && spoken[i] - usual > MISSING && !range.is_empty() {
            out.push((spoken[i] - usual, range));
        }
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|(_, r)| r).collect()
}

/// Takes in what was heard in `at` the second time. `false` if there is nothing new in it.
pub fn add(text: &mut Text, mut more: Text, at: &Range<usize>) -> bool {
    let (start, end) = (speech::secs(at.start), speech::secs(at.end));
    more.parts.retain(|p| !is_credit(&p.text));
    let inside = |p: &Part| p.start > start - 0.1 && p.end < end + 0.1;
    let new = tokens(&Text::joined(&more.parts));
    let of = |which: &dyn Fn(&Part) -> bool| tokens(&Text::joined(&text.parts.iter().filter(|p| which(p)).cloned().collect::<Vec<_>>()));
    let old = of(&inside);
    let near = of(&|p| !inside(p) && p.end > start - 4.0 && p.start < end + 4.0);
    // What stands beside it already was only given a wrong time.
    if new.is_empty() || contained(&new, &near) > 0.5 {
        return false;
    }
    let fuller = if old.is_empty() {
        // A single word is what models make of a noise.
        let letters = |c: char| if unspaced(c) { 2.5 } else { 1.0 };
        new.iter().flat_map(|t| t.chars()).map(letters).sum::<f32>() > (end - start) * 4.0
    } else {
        // More than before, and not something else.
        new.len() * 5 >= old.len() * 7 && contained(&old, &new) > 0.7
    };
    if !fuller {
        return false;
    }
    let moved = |p: Part| Part { start: p.start + start, end: (p.end + start).min(end), ..p };
    for (all, more) in [(&mut text.parts, more.parts), (&mut text.words, more.words)] {
        all.retain(|p| !inside(p));
        all.extend(more.into_iter().map(moved));
        all.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
    text.text = Text::joined(&text.parts);
    true
}

/// Puts what comes `from` seconds later after it.
pub fn append(text: &mut Text, next: Text, from: f32) {
    let moved = |p: Part| Part { start: p.start + from, end: p.end + from, ..p };
    let whole = |text: &str| Part { text: text.into(), ..Default::default() };
    text.text = Text::joined(&[whole(&text.text), whole(&next.text)]);
    text.parts.extend(next.parts.into_iter().map(moved));
    text.words.extend(next.words.into_iter().map(moved));
    text.language = text.language.take().or(next.language);
}

/// Words, or letters where there are none.
fn tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut word = String::new();
    for c in text.chars().chain([' ']) {
        if c.is_alphanumeric() && !unspaced(c) {
            word.extend(c.to_lowercase());
        } else if c.is_alphanumeric() || c.is_whitespace() {
            out.extend(Some(std::mem::take(&mut word)).filter(|w| !w.is_empty()));
            out.extend(c.is_alphanumeric().then(|| c.to_string()));
        }
    }
    out
}

/// How many of these tokens stand side by side with the same neighbour in `there` (0 to 1).
fn contained(new: &[String], there: &[String]) -> f32 {
    if new.len() < 2 {
        return if new.iter().all(|n| there.contains(n)) { 1.0 } else { 0.0 };
    }
    let same = new.windows(2).filter(|pair| there.windows(2).any(|t| t == *pair)).count();
    same as f32 / (new.len() - 1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(start: f32, end: f32, text: &str) -> Part {
        Part { start, end, text: text.into() }
    }

    fn text(parts: &[Part]) -> Text {
        Text { text: Text::joined(parts), parts: parts.to_vec(), ..Default::default() }
    }

    fn at(start: f32, end: f32) -> Range<usize> {
        speech::samples(start)..speech::samples(end)
    }

    #[test]
    fn puts_what_was_passed_over_where_it_belongs() {
        let mut t = text(&[part(0.0, 5.0, "We begin."), part(12.0, 15.0, "Good.")]);
        assert!(!add(&mut t, text(&[part(0.2, 0.6, "Go!")]), &at(6.0, 10.0)));
        assert!(!add(&mut t, text(&[part(0.0, 4.0, "Thank you for watching.")]), &at(6.0, 10.0)));
        assert!(add(&mut t, text(&[part(0.2, 4.0, "The timer comes first.")]), &at(6.0, 10.0)));
        assert_eq!(t.text, "We begin. The timer comes first. Good.");
        assert_eq!(t.parts[1], part(6.2, 10.0, "The timer comes first."));
        // What is there already was only given a wrong time.
        assert!(!add(&mut t, text(&[part(0.0, 1.0, "comes first.")]), &at(10.5, 11.5)));
        assert!(!add(&mut t, text(&[]), &at(20.0, 22.0)));
        let mut t = text(&[part(0.0, 5.0, "場所を探します。")]);
        assert!(!add(&mut t, text(&[part(0.0, 1.0, "探します")]), &at(5.5, 6.5)));
        assert!(add(&mut t, text(&[part(0.0, 1.0, "ご視聴ありがとうございました"), part(1.0, 2.0, "そうですね。")]), &at(5.5, 7.5)));
        assert_eq!(t.text, "場所を探します。そうですね。");
    }

    #[test]
    fn takes_the_fuller_version() {
        let mut t = text(&[part(0.0, 5.0, "We begin."), part(5.0, 15.0, "Skiing is known to many."), part(15.0, 18.0, "Good.")]);
        let full = "Water is spilling over the wall. Skiing is known to many people.";
        assert!(add(&mut t, text(&[part(0.2, 9.8, full)]), &at(5.0, 15.0)));
        assert_eq!(t.text, format!("We begin. {full} Good."));
        assert_eq!(t.parts.len(), 3);
        // Less than before, the same again, or something else altogether.
        for other in ["Skiing is known.", full, "Thank you very much for watching this video, and please subscribe to the channel."] {
            assert!(!add(&mut t, text(&[part(0.0, 9.0, other)]), &at(5.0, 15.0)), "{other}");
        }
        assert_eq!(t.text, format!("We begin. {full} Good."));
    }

    #[test]
    fn doubts_what_is_too_short_for_its_time() {
        let samples: Vec<f32> = (0..speech::samples(30.0)).map(|i| (i as f32 * 0.05).sin() * 0.2).collect();
        let sentence = "Somebody says about this much in five seconds, and more or less so in the next five.";
        let mut parts: Vec<Part> = (0..3).map(|i| part(i as f32 * 5.0, i as f32 * 5.0 + 5.0, sentence)).collect();
        parts.push(part(15.0, 25.0, sentence));
        parts.push(part(25.0, 30.0, sentence));
        assert_eq!(too_short(&samples, &text(&parts)), [at(15.0, 25.0)]);
        assert!(passed_over(&samples, &text(&parts)).is_empty());
        // Somebody who only pauses says no less.
        let mut pausing = samples.clone();
        pausing[speech::samples(18.0)..speech::samples(23.0)].fill(0.0);
        assert!(too_short(&pausing, &text(&parts)).is_empty());
        assert!(too_short(&samples, &text(&[])).is_empty() && passed_over(&samples, &text(&[])).is_empty());
        // And where nothing is written down at all.
        parts.remove(3);
        let missing = passed_over(&samples, &text(&parts));
        assert_eq!(missing.len(), 1, "{missing:?}");
        assert!(missing[0].start.abs_diff(at(15.5, 24.5).start) < 8000 && missing[0].end.abs_diff(at(15.5, 24.5).end) < 8000, "{missing:?}");
    }

    #[test]
    fn puts_two_halves_together() {
        let mut t = text(&[part(0.0, 5.0, "One,")]);
        append(&mut t, text(&[part(1.0, 2.0, "two.")]), 10.0);
        assert_eq!((t.text.as_str(), t.parts[1].start), ("One, two.", 11.0));
    }

    #[test]
    fn knows_words_and_letters() {
        assert_eq!(tokens("It’s 10 o'clock, はい。"), ["its", "10", "oclock", "は", "い"]);
        assert!(contained(&tokens("and goodbye"), &tokens("Thank you, and goodbye.")) > 0.9);
        assert!(contained(&tokens("goodbye and then"), &tokens("Thank you, and goodbye.")) < 0.5);
    }
}
