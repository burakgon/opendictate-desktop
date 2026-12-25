//! What a model has passed over is listened to again. Whisper leaves out a sentence now and then,
//! most often at the end of the 30 seconds it takes in at a time, and doesn't say so. But it also
//! makes something up when it hears a mere noise, or the last syllable of a sentence. So what is new
//! has to be heard twice.

use std::ops::Range;

use super::protocol::{unspaced, Part, Text};
use crate::meetings::speech;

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

/// The text with what was heard in `at` the second time. `None` if there is nothing new in it.
pub fn add(text: &Text, mut more: Text, at: &Range<usize>) -> Option<Text> {
    let (start, end) = (speech::secs(at.start), speech::secs(at.end));
    keep(&mut more, |p| !mere_thanks(&p.text));
    let inside = |p: &Part| p.start > start - 0.1 && p.end < end + 0.1;
    let of = |which: &dyn Fn(&Part) -> bool| tokens(&Text::joined(&text.parts.iter().filter(|p| which(p)).cloned().collect::<Vec<_>>()));
    // The sound is cut where the model is only roughly right about: the last words before that
    // and the first ones after it may be heard once more.
    let new = tokens(&Text::joined(&more.parts));
    let first = overlap(&of(&|p| !inside(p) && p.start <= start), &new);
    let last = overlap(&new[first..], &of(&|p| !inside(p) && p.start > start));
    let new = &new[first..new.len() - last];
    let old = of(&inside);
    let near = of(&|p| !inside(p) && p.end > start - 4.0 && p.start < end + 4.0);
    // What stands beside it already was only given a wrong time.
    if new.is_empty() || contained(new, &near) > 0.5 {
        return None;
    }
    let fuller = if old.is_empty() {
        // A single word is what models make of a noise. Letters that are whole syllables count for
        // more.
        let letters = |c: char| if unspaced(c) || ('가'..='힣').contains(&c) { 2.5 } else { 1.0 };
        new.iter().flat_map(|t| t.chars()).map(letters).sum::<f32>() > (end - start) * 4.0
    } else {
        // More than before, and not something else.
        new.len() * 5 >= old.len() * 7 && contained(&old, new) > 0.7
    };
    if !fuller {
        return None;
    }
    let mut all = text.clone();
    for (all, mut more) in [(&mut all.parts, more.parts), (&mut all.words, more.words)] {
        cut_first(&mut more, first);
        cut_last(&mut more, last);
        all.retain(|p| !inside(p));
        let place = all.iter().position(|p| p.start > start).unwrap_or(all.len());
        let moved = |p: Part| Part { start: (p.start + start).min(end), end: (p.end + start).min(end), ..p };
        all.splice(place..place, more.into_iter().map(moved));
    }
    all.text = Text::joined(&all.parts);
    Some(all)
}

/// Keeps only what was heard the other time as well. What was said is there however the sound is
/// cut, and what a model makes of a noise is something else every time.
pub fn agree(more: &mut Text, other: &Text) {
    let there = tokens(&other.text);
    keep(more, |p| {
        let these = tokens(&p.text);
        !these.is_empty() && contained(&these, &there) > 0.5
    });
}

/// Leaves out all other parts, and the words in them.
fn keep(text: &mut Text, which: impl Fn(&Part) -> bool) {
    let gone: Vec<Range<f32>> = text.parts.iter().filter(|p| !which(p)).map(|p| p.start..p.end).collect();
    text.parts.retain(which);
    text.words.retain(|w| !gone.iter().any(|g| g.contains(&w.start.midpoint(w.end))));
}

/// The end of a film, which Whisper has learned from: that is what it hears most often where there
/// is nothing.
fn mere_thanks(text: &str) -> bool {
    /// How words begin that mean thanks.
    const WORDS: &[&str] = &[
        "thank", "dank", "bedankt", "merci", "gracias", "grazie", "obrigad", "teşekkür", "спасибо", "дякую", "dziękuj", "děkuj", "takk", "kiitos", "köszön", "mulțumesc", "ευχαριστ", "شكرا",
        "धन्यवाद", "감사", "고맙", "terima", "cảm",
    ];
    /// Where there are no words.
    const LETTERS: &[&str] = &["ありがとう", "谢谢", "謝謝", "感谢", "感謝", "ขอบคุณ"];
    let words = tokens(text);
    let short = words.iter().map(|w| w.chars().count()).sum::<usize>() <= 17;
    crate::engine::is_credit(text) || short && (words.iter().any(|w| WORDS.iter().any(|t| w.starts_with(t))) || LETTERS.iter().any(|t| text.contains(t)))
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
    places(text).into_iter().map(|(token, _)| token).collect()
}

/// The same, and where in the text they are.
fn places(text: &str) -> Vec<(String, Range<usize>)> {
    let mut out: Vec<(String, Range<usize>)> = vec![];
    let mut word = (String::new(), 0..0);
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        let here = i..i + c.len_utf8();
        if c.is_alphanumeric() && !unspaced(c) {
            if word.0.is_empty() {
                word.1.start = here.start;
            }
            word.0.extend(c.to_lowercase());
            word.1.end = here.end;
        } else if c.is_alphanumeric() || c.is_whitespace() {
            out.extend(Some(std::mem::take(&mut word)).filter(|w| !w.0.is_empty()));
            out.extend(c.is_alphanumeric().then(|| (c.to_string(), here)));
        }
    }
    out
}

/// With how many tokens `a` ends that `b` begins with. A letter or two are nothing but chance.
fn overlap(a: &[String], b: &[String]) -> usize {
    let long = |n: &usize| b[..*n].iter().map(|t| t.chars().count()).sum::<usize>() >= 5;
    (1..=a.len().min(b.len())).rev().filter(long).find(|n| a.ends_with(&b[..*n])).unwrap_or(0)
}

/// Cuts off the first `n` tokens.
fn cut_first(parts: &mut Vec<Part>, mut n: usize) {
    while let Some(p) = parts.first_mut().filter(|_| n > 0) {
        let there = places(&p.text);
        if n < there.len() {
            let rest = p.text[there[n - 1].1.end..].trim_start_matches(|c: char| c.is_whitespace() || ".,;:!?…、。，！？".contains(c));
            p.text = rest.into();
            return;
        }
        n -= there.len();
        parts.remove(0);
    }
}

/// Cuts off the last `n` tokens.
fn cut_last(parts: &mut Vec<Part>, mut n: usize) {
    while let Some(p) = parts.last_mut().filter(|_| n > 0) {
        let there = places(&p.text);
        if n < there.len() {
            let rest = p.text[..there[there.len() - n].1.start].trim_end_matches(|c: char| c.is_whitespace() || "([«“„‘¿¡「『（".contains(c));
            p.text = rest.into();
            return;
        }
        n -= there.len();
        parts.pop();
    }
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
        let t = text(&[part(0.0, 5.0, "We begin."), part(12.0, 15.0, "Good.")]);
        let new = |more: &[Part]| add(&t, text(more), &at(6.0, 10.0));
        assert_eq!(new(&[part(0.2, 0.6, "Go!")]), None);
        assert_eq!(new(&[part(0.0, 4.0, "Thank you for watching.")]), None);
        assert_eq!(new(&[part(0.0, 2.0, "Thank you very much."), part(2.0, 4.0, "Bye.")]), None);
        // The model may be wrong about the time, but nothing is said after what comes next.
        let t = new(&[part(0.2, 2.0, "The timer comes first."), part(4.6, 5.2, "Then the release.")]).unwrap();
        assert_eq!(t.text, "We begin. The timer comes first. Then the release. Good.");
        assert_eq!(t.parts[1..3], [part(6.2, 8.0, "The timer comes first."), part(10.0, 10.0, "Then the release.")]);
        // What is there already was only given a wrong time.
        assert_eq!(add(&t, text(&[part(0.0, 1.0, "the release.")]), &at(10.5, 11.5)), None);
        assert_eq!(add(&t, text(&[]), &at(20.0, 22.0)), None);
        let t = text(&[part(0.0, 5.0, "場所を探します。")]);
        assert_eq!(add(&t, text(&[part(0.0, 1.0, "探します")]), &at(5.5, 6.5)), None);
        let t = add(&t, text(&[part(0.0, 1.0, "ご視聴ありがとうございました"), part(1.0, 2.0, "そうですね。")]), &at(5.5, 7.5)).unwrap();
        assert_eq!(t.text, "場所を探します。そうですね。");
        // In four seconds nobody says more than that in Korean.
        assert!(add(&text(&[part(0.0, 5.0, "안녕하세요.")]), text(&[part(0.2, 3.8, "다음 주까지 보고서를 보내 주세요.")]), &at(6.0, 10.0)).is_some());
    }

    #[test]
    fn takes_the_fuller_version() {
        let t = text(&[part(0.0, 5.0, "We begin."), part(5.0, 15.0, "Skiing is known to many."), part(15.0, 18.0, "Good.")]);
        let full = "Water is spilling over the wall. Skiing is known to many people.";
        let t = add(&t, text(&[part(0.2, 9.8, full), part(9.9, 10.4, "Really.")]), &at(5.0, 15.0)).unwrap();
        assert_eq!(t.text, format!("We begin. {full} Really. Good."));
        assert_eq!(t.parts.len(), 4);
        // Less than before, the same again, or something else altogether.
        for other in ["Skiing is known.", full, "Thank you very much for watching this video, and please subscribe to the channel."] {
            assert_eq!(add(&t, text(&[part(0.0, 9.0, other)]), &at(5.0, 15.0)), None, "{other}");
        }
    }

    #[test]
    fn says_nothing_twice_where_it_was_cut() {
        let words = |all: &str, from: f32| all.split(' ').enumerate().map(|(i, w)| part(from + i as f32 * 0.3, from + i as f32 * 0.3 + 0.2, w)).collect::<Vec<_>>();
        let heard = "in Berlin. They have done this twice before, “Then we";
        let t = text(&[part(0.0, 5.0, "We should ask the team in Berlin."), part(11.0, 14.0, "Then we can decide on Friday.")]);
        let more = Text { words: words(heard, 0.0), ..text(&[part(0.0, 5.4, heard)]) };
        let t = add(&t, more, &at(5.3, 10.9)).unwrap();
        assert_eq!(t.text, "We should ask the team in Berlin. They have done this twice before, Then we can decide on Friday.");
        assert_eq!(Text::joined(&t.words), "They have done this twice before,");
        let t = text(&[part(0.0, 5.0, "We begin."), part(5.0, 15.0, "It is known to many"), part(15.0, 18.0, "people in the world.")]);
        let more = text(&[part(0.0, 5.0, "Water is spilling over the wall."), part(5.0, 9.0, "It is known to many"), part(9.0, 9.9, "people in the")]);
        assert_eq!(add(&t, more, &at(5.0, 15.0)).unwrap().text, "We begin. Water is spilling over the wall. It is known to many people in the world.");
        // One short word is no proof.
        let t = text(&[part(0.0, 5.0, "I know that."), part(12.0, 15.0, "Good.")]);
        assert_eq!(add(&t, text(&[part(0.0, 3.0, "That man was here before.")]), &at(6.0, 10.0)).unwrap().text, "I know that. That man was here before. Good.");
        assert_eq!(overlap(&tokens("場所を探しています"), &tokens("探しています。はい")), 6);
        assert_eq!(overlap(&tokens("そうです"), &tokens("ですから")), 0);
    }

    #[test]
    fn believes_only_what_is_heard_twice() {
        let mut more = text(&[part(0.0, 2.0, "Water is spilling over."), part(2.0, 4.0, "Thanks for being here!"), part(4.0, 4.5, "…")]);
        more.words = vec![part(0.0, 0.5, "Water"), part(2.1, 2.5, "Thanks")];
        agree(&mut more, &text(&[part(0.0, 6.0, "and the water is spilling over the wall, being")]));
        assert_eq!((more.parts, more.words), (vec![part(0.0, 2.0, "Water is spilling over.")], vec![part(0.0, 0.5, "Water")]));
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
    fn knows_thanks_from_what_matters() {
        for text in ["Thank you.", "Thank you very much!", "Vielen Dank.", "Teşekkür ederim.", "ありがとうございました", "見てくれてありがとう!", "ご視聴ありがとうございました。", "谢谢大家", "감사합니다."] {
            assert!(mere_thanks(text), "{text}");
        }
        for text in ["Thank the team in Berlin for the timer.", "A commercial break.", "Ein guter Gedanke.", "場所を探します。", "お母さんにありがとうと伝えておいてください。"] {
            assert!(!mere_thanks(text), "{text}");
        }
    }

    #[test]
    fn knows_words_and_letters() {
        assert_eq!(tokens("It’s 10 o'clock, はい。"), ["its", "10", "oclock", "は", "い"]);
        assert!(contained(&tokens("and goodbye"), &tokens("Thank you, and goodbye.")) > 0.9);
        assert!(contained(&tokens("goodbye and then"), &tokens("Thank you, and goodbye.")) < 0.5);
    }
}
