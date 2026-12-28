//! What was said and what is typed, word by word: for the strip, which shows the one turn into the
//! other.

use serde::Serialize;

/// A word as it was said, and as it is typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Word {
    pub said: String,
    /// Nothing, when it was left out.
    pub typed: String,
    /// The next one follows without a space, as in Chinese.
    pub tight: bool,
}

/// There is no room for more than the last few.
const MOST: usize = 60;
/// A longer word is only seen from its end.
const LONG: usize = 40;

/// As in 漢字, かな and カナ: every sign may stand on its own, and there are no spaces.
fn is_tight(c: char) -> bool {
    matches!(u32::from(c), 0x3000..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xff9f | 0x20000..=0x3ffff)
}

/// As in Arabic and Hebrew. The strip runs the other way, so it doesn't show them.
pub fn runs_left(c: char) -> bool {
    matches!(u32::from(c), 0x0590..=0x08ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff)
}

/// The words of a text, and whether the next one follows without a space.
fn split(text: &str) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = vec![];
    for word in text.split_whitespace() {
        let mut own = String::new();
        for c in word.chars() {
            // What closes a sentence stays with the sign before it.
            let ends = !own.is_empty() && !c.is_alphanumeric();
            if (is_tight(c) || own.chars().last().is_some_and(is_tight)) && !ends && !own.is_empty() {
                out.push((std::mem::take(&mut own), true));
            }
            own.push(c);
        }
        out.push((own, false));
    }
    for (word, _) in &mut out {
        let n = word.chars().count();
        if n > LONG {
            let end: String = word.chars().skip(n - LONG).skip_while(|c| !c.is_alphanumeric()).collect();
            *word = format!("…{end}");
        }
    }
    out
}

/// What makes two words the same: neither commas nor capitals.
fn plain(word: &str) -> String {
    word.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// How little two words have in common: 0 for the same, up to 1.
fn unlike(a: &str, b: &str) -> f32 {
    if a == b {
        return 0.0;
    }
    let same = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count() as f32;
    let long = a.chars().count().max(b.chars().count()).max(1) as f32;
    1.0 - same / long
}

/// The words of what has been understood so far, for the strip.
pub fn apart(text: &str) -> Vec<String> {
    split(text).into_iter().map(|(word, _)| word).collect()
}

/// The words of what was said. Empty, if they can't be shown.
pub fn said(text: &str) -> Vec<Word> {
    if text.chars().any(runs_left) {
        return vec![];
    }
    let all = split(text);
    all[all.len().saturating_sub(MOST)..].iter().map(|(w, tight)| Word { said: w.clone(), typed: w.clone(), tight: *tight }).collect()
}

/// The words of what was said, as in [`said`], each with what is typed for it.
pub fn typed(before: &str, after: &str) -> Vec<Word> {
    let mut words = said(before);
    if words.is_empty() || before.trim() == after.trim() || after.chars().any(runs_left) {
        return words;
    }
    // Only the end of a long text is compared, with some room for what came in between.
    let all = split(after);
    let b = &all[all.len().saturating_sub(MOST + 20)..];
    let (n, m) = (words.len(), b.len());
    let key_a: Vec<String> = words.iter().map(|w| plain(&w.said)).collect();
    let key_b: Vec<String> = b.iter().map(|(w, _)| plain(w)).collect();
    // The way from the end to the beginning that changes least.
    const GONE: f32 = 0.7;
    let mut cost = vec![vec![0f32; m + 1]; n + 1];
    for i in (0..=n).rev() {
        for j in (0..=m).rev() {
            cost[i][j] = if i == n {
                (m - j) as f32 * GONE
            } else if j == m {
                (n - i) as f32 * GONE
            } else {
                let both = cost[i + 1][j + 1] + unlike(&key_a[i], &key_b[j]) * 1.3;
                both.min(cost[i + 1][j] + GONE).min(cost[i][j + 1] + GONE)
            };
        }
    }
    // A text that was only shown from its end: what comes before the first word said isn't missed.
    let mut j = (0..=m).min_by(|x, y| cost[0][*x].total_cmp(&cost[0][*y])).unwrap_or(0);
    if all.len() <= MOST + 20 && before.split_whitespace().count() <= MOST {
        j = 0;
    }
    let mut first = String::new();
    let mut last: Option<usize> = None;
    let mut add = |words: &mut Vec<Word>, last: Option<usize>, (w, _): &(String, bool)| match last {
        // Nobody said it, so it comes with the word before it.
        Some(k) => {
            let gap = if words[k].typed.is_empty() || words[k].tight { "" } else { " " };
            words[k].typed = format!("{}{gap}{w}", words[k].typed);
        }
        None => first = if first.is_empty() { w.clone() } else { format!("{first} {w}") },
    };
    let mut i = 0;
    while i < n {
        let near = |x: f32, y: f32| (x - y).abs() < 1e-4;
        if j < m && near(cost[i][j], cost[i + 1][j + 1] + unlike(&key_a[i], &key_b[j]) * 1.3) {
            words[i].typed = b[j].0.clone();
            last = Some(i);
            (i, j) = (i + 1, j + 1);
        } else if near(cost[i][j], cost[i + 1][j] + GONE) {
            words[i].typed.clear();
            i += 1;
        } else {
            add(&mut words, last, &b[j]);
            j += 1;
        }
    }
    for w in &b[j.min(m)..] {
        add(&mut words, last, w);
    }
    if !first.is_empty() {
        match words.iter_mut().find(|w| !w.typed.is_empty()) {
            Some(w) => w.typed = format!("{first} {}", w.typed),
            None => words[0].typed = first,
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(before: &str, after: &str) -> Vec<String> {
        typed(before, after).iter().map(|w| if w.said == w.typed { w.said.clone() } else { format!("{}>{}", w.said, w.typed) }).collect()
    }

    #[test]
    fn what_is_left_out_and_what_is_put_right() {
        assert_eq!(
            pairs("Um, running ten minutes late uh please start without me", "Running 10 minutes late. Please start without me."),
            ["Um,>", "running>Running", "ten>10", "minutes", "late>late.", "uh>", "please>Please", "start", "without", "me>me."]
        );
        assert_eq!(pairs("Hello there.", "Hello there. "), ["Hello", "there."]);
        assert_eq!(pairs("remind me on tuesday no wait on friday", "Remind me on Friday."), ["remind>Remind", "me", "on", "tuesday>", "no>", "wait>", "on>", "friday>Friday."]);
    }

    #[test]
    fn what_nobody_said_comes_with_the_word_before() {
        assert_eq!(pairs("bullet milk bullet eggs", "- Milk\n- Eggs"), ["bullet>-", "milk>Milk", "bullet>-", "eggs>Eggs"]);
        assert_eq!(pairs("dear ines thanks", "Dear Ines, many thanks"), ["dear>Dear", "ines>Ines, many", "thanks"]);
        assert_eq!(pairs("thanks", "Many thanks"), ["thanks>Many thanks"]);
        assert_eq!(pairs("um", "Nothing."), ["um>Nothing."]);
    }

    #[test]
    fn only_the_end_of_a_long_text() {
        let long: Vec<String> = (0..300).map(|i| format!("w{i}")).collect();
        let before = long.join(" ");
        let after = format!("{}.", before.replace("w299", "end"));
        let all = typed(&before, &after);
        assert_eq!((all.len(), all[0].said.as_str(), all[0].typed.as_str()), (60, "w240", "w240"));
        assert_eq!((all[59].said.as_str(), all[59].typed.as_str()), ("w299", "end."));
        assert!(all[..59].iter().all(|w| w.said == w.typed), "{all:?}");
    }

    #[test]
    fn other_ways_to_write() {
        let zh = said("今天下雨。 OK 吗");
        assert_eq!(zh.iter().map(|w| w.said.as_str()).collect::<Vec<_>>(), ["今", "天", "下", "雨。", "OK", "吗"]);
        assert_eq!(zh.iter().map(|w| w.tight).collect::<Vec<_>>(), [true, true, true, false, false, false]);
        assert_eq!(said("مرحبا بك"), []);
        assert_eq!(typed("hello", "שלום"), said("hello"));
        let one = said(&"ก".repeat(90));
        assert_eq!((one.len(), one[0].said.chars().count()), (1, LONG + 1));
        assert_eq!(said("  \n "), []);
        assert_eq!(typed("", "x"), []);
    }
}
