//! Who said what, and when: puts together what one model wrote down and the voices another one
//! heard.

use std::ops::Range;

use super::protocol::{Part, Text, Turn};
use crate::meetings::stt::Spoken;

/// Somebody speaks, without a long pause.
#[derive(Debug, Clone, PartialEq)]
struct Run {
    start: f32,
    end: f32,
    voice: Option<u32>,
}

impl Run {
    fn secs(&self) -> f32 {
        self.end - self.start
    }
}

/// Seconds of silence after which something new begins, also when the same person goes on.
const PAUSE: f32 = 1.0;

/// Everything that was said, with the voice it was said by, and whether some of that is word by
/// word. `found` is where there is speech.
pub fn attribute(text: &Text, turns: &[Turn], found: &[Range<f32>]) -> (Vec<Spoken>, bool) {
    let runs = runs(turns, found);
    let (mut out, mut by_word) = (vec![], false);
    let mut words = text.words.as_slice();
    for part in &text.parts {
        let (own, later) = words.split_at(words.partition_point(|w| w.start.midpoint(w.end) < part.end));
        words = later;
        match in_full(&part.text, own) {
            Some(own) => {
                by_word = true;
                out.extend(own.into_iter().map(|w| Spoken { voice: loudest(turns, w.start, w.end).map(|v| v.to_string()), start: w.start, end: w.end, text: w.text }));
            }
            None => out.extend(share_out(part, &runs, turns)),
        }
    }
    (out, by_word)
}

/// The words as they stand in `text`, each with what comes before the next one: what models say
/// about single words lacks marks, and in some languages a letter here and there. `None` if they
/// don't say when most of it was said.
fn in_full(text: &str, words: &[Part]) -> Option<Vec<Part>> {
    /// No word takes that many seconds: it is all of what was said.
    const ALL: f32 = 5.0;
    /// So many letters without a time are nothing unusual.
    const FEW: usize = 24;
    let mut found: Vec<(Range<usize>, &Part)> = Vec::new();
    for w in words.iter().filter(|w| w.end - w.start < ALL) {
        let from = found.last().map_or(0, |(at, _)| at.end);
        let near = text[from..].char_indices().nth(FEW + w.text.chars().count()).map_or(text.len(), |(i, _)| from + i);
        if let Some(at) = text[from..near].find(&w.text) {
            found.push((from + at..from + at + w.text.len(), w));
        }
    }
    let mut out: Vec<Part> = Vec::new();
    let mut from = 0;
    for (i, (at, w)) in found.iter().enumerate() {
        let between = &text[at.end..found.get(i + 1).map_or(text.len(), |(next, _)| next.start)];
        if between.chars().count() > FEW || i == 0 && text[..at.start].chars().count() > FEW {
            return None;
        }
        // What opens a quotation or a question belongs to the word after it.
        let last = i + 1 == found.len();
        let opens = between.trim_end_matches(['(', '[', '«', '“', '„', '‘', '¿', '¡', '「', '『', '（', '"', '\'']);
        let to = if last || opens.len() == between.len() || opens.is_empty() { at.end + between.len() } else { at.end + opens.len() };
        out.push(Part { start: w.start, end: w.end, text: text[from..to].trim().into() });
        from = to;
    }
    Some(out).filter(|o| !o.is_empty())
}

/// Who speaks one after the other.
fn runs(turns: &[Turn], found: &[Range<f32>]) -> Vec<Run> {
    if turns.is_empty() {
        return found.iter().map(|r| Run { start: r.start, end: r.end, voice: None }).collect();
    }
    let mut turns = turns.to_vec();
    turns.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut out: Vec<Run> = Vec::new();
    for t in turns {
        let inside = |r: &Run| t.end <= r.end;
        match out.last_mut() {
            // A word thrown in while somebody else goes on speaking: the model has written down
            // the one who goes on.
            Some(last) if inside(last) && t.end - t.start < 1.0 => {}
            Some(last) if last.voice == Some(t.voice) && t.start - last.end < PAUSE => last.end = last.end.max(t.end),
            _ => out.push(Run { start: t.start, end: t.end, voice: Some(t.voice) }),
        }
    }
    out
}

/// A few sentences, given to those who spoke at the time. The model says only roughly when they
/// began and ended, often in the middle of what was said before; and it doesn't care when
/// somebody else goes on.
fn share_out(part: &Part, runs: &[Run], turns: &[Turn]) -> Vec<Spoken> {
    let spoken = |start: f32, end: f32, text: String, voice: Option<u32>| Spoken { start, end, text, voice: voice.map(|v| v.to_string()) };
    let here: Vec<Run> = runs
        .iter()
        .map(|r| (r, Run { start: r.start.max(part.start), end: r.end.min(part.end), voice: r.voice }))
        // Not the last moment of what was said before.
        .filter(|(whole, here)| here.secs() > 0.6 || here.secs() > whole.secs() * 0.5)
        .map(|(_, here)| here)
        .collect();
    let clauses = clauses(&part.text);
    let pieces = match here.len() {
        0 => return vec![spoken(part.start, part.end, part.text.clone(), loudest(turns, part.start, part.end))],
        1 => vec![part.text.clone()],
        _ => fit(&clauses, &here),
    };
    here.iter().zip(pieces).filter(|(_, text)| !text.is_empty()).map(|(r, text)| spoken(r.start, r.end, text, r.voice)).collect()
}

/// Cuts a text into as many pieces as there are runs, so that the length of each fits how long
/// was spoken. Pieces may be empty.
fn fit(clauses: &[Clause], runs: &[Run]) -> Vec<String> {
    let letters: f32 = clauses.iter().map(Clause::len).sum::<f32>().max(1.0);
    let secs: f32 = runs.iter().map(Run::secs).sum::<f32>().max(0.01);
    // How well the first runs fit the first clauses, for every number of them, and where the last
    // of these runs begins.
    let mut best = vec![vec![(f32::INFINITY, 0); clauses.len() + 1]; runs.len() + 1];
    best[0][0].0 = 0.0;
    for (i, run) in runs.iter().enumerate() {
        for from in 0..=clauses.len() {
            let before = best[i][from].0;
            let mut share = 0.0;
            for to in from..=clauses.len() {
                if to > from {
                    share += clauses[to - 1].len() / letters;
                }
                // Somebody else rarely begins in the middle of a sentence.
                let cut = if to > from && to < clauses.len() && !clauses[to - 1].ends { 0.01 } else { 0.0 };
                let cost = before + (share - run.secs() / secs).powi(2) + cut;
                if cost < best[i + 1][to].0 {
                    best[i + 1][to] = (cost, from);
                }
            }
        }
    }
    let mut pieces = vec![String::new(); runs.len()];
    let mut to = clauses.len();
    for i in (0..runs.len()).rev() {
        let from = best[i + 1][to].1;
        pieces[i] = clauses[from..to].iter().map(|c| c.text.as_str()).collect::<String>().trim().into();
        to = from;
    }
    pieces
}

/// Something that somebody else could go on after.
struct Clause {
    /// With the space after it, if there is one.
    text: String,
    /// It ends a sentence.
    ends: bool,
}

impl Clause {
    fn len(&self) -> f32 {
        self.text.trim().chars().count() as f32
    }
}

fn clauses(text: &str) -> Vec<Clause> {
    let mut out = vec![Clause { text: String::new(), ends: false }];
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        let space = letters.peek().is_some_and(|n| n.is_whitespace());
        let ends = matches!(c, '。' | '？' | '！') || space && matches!(c, '.' | '?' | '!' | '…' | '؟' | '।');
        let pauses = matches!(c, '，' | '、') || space && matches!(c, ',' | ';' | ':' | '،' | '–' | '—');
        let Some(last) = out.last_mut() else { break };
        last.text.push(c);
        if ends || pauses {
            last.ends = ends;
            while let Some(space) = letters.next_if(|n| n.is_whitespace()) {
                last.text.push(space);
            }
            out.push(Clause { text: String::new(), ends: false });
        }
    }
    out.retain(|c| !c.text.trim().is_empty());
    out
}

/// The voice that speaks most between two moments, or the nearest one: both models are only
/// roughly right about when something begins.
fn loudest(turns: &[Turn], start: f32, end: f32) -> Option<u32> {
    const NEAR: f32 = 0.6;
    let mut heard: Vec<(u32, f32)> = Vec::new();
    for t in turns {
        let secs = t.end.min(end) - t.start.max(start);
        if secs > 0.0 {
            match heard.iter_mut().find(|(v, _)| *v == t.voice) {
                Some((_, sum)) => *sum += secs,
                None => heard.push((t.voice, secs)),
            }
        }
    }
    let away = |t: &Turn| (t.start - end).max(start - t.end);
    let most = heard.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|(v, _)| *v);
    most.or_else(|| turns.iter().min_by(|a, b| away(a).total_cmp(&away(b))).filter(|t| away(t) < NEAR).map(|t| t.voice))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(start: f32, end: f32, voice: u32) -> Turn {
        Turn { start, end, voice }
    }

    fn part(start: f32, end: f32, text: &str) -> Part {
        Part { start, end, text: text.into() }
    }

    fn parts(parts: &[Part]) -> Text {
        Text { parts: parts.to_vec(), ..Default::default() }
    }

    fn said(spoken: &[Spoken]) -> Vec<(f32, &str, &str)> {
        spoken.iter().map(|s| (s.start, s.voice.as_deref().unwrap_or("?"), s.text.as_str())).collect()
    }

    #[test]
    fn gives_every_word_its_voice() {
        let words = vec![part(0.1, 0.4, "Hi"), part(0.5, 0.9, "Ada."), part(1.2, 1.5, "Hello."), part(9.0, 9.2, "What?")];
        let text = Text { parts: vec![part(0.0, 10.0, "Hi Ada. Hello. What?")], words, ..Default::default() };
        let (spoken, by_word) = attribute(&text, &[turn(0.0, 1.0, 1), turn(1.3, 2.0, 2)], &[]);
        // Nobody was heard anywhere near the last one.
        assert_eq!(spoken.iter().map(|s| s.voice.as_deref()).collect::<Vec<_>>(), [Some("1"), Some("1"), Some("2"), None]);
        assert!(by_word);
    }

    #[test]
    fn leaves_nothing_out() {
        let of = |text: &str, words: &[&str]| {
            let words: Vec<Part> = words.iter().enumerate().map(|(i, w)| part(i as f32, i as f32 + 0.4, w)).collect();
            in_full(text, &words).map(|w| w.iter().map(|w| w.text.clone()).collect::<Vec<_>>().join("|"))
        };
        assert_eq!(of("About 15 % of it. Ça va ? Oui.", &["About", "15", "of", "it.", "Ça", "va", "Oui."]).as_deref(), Some("About|15 %|of|it.|Ça|va ?|Oui."));
        assert_eq!(of("Hola. ¿Qué tal? (Bien)", &["Hola", "Qué", "tal", "Bien"]).as_deref(), Some("Hola.|¿Qué|tal?|(Bien)"));
        // Letters that take more than one token have no time, and neither have marks.
        assert_eq!(of("歌手が、聖火を捧げた。", &["歌", "手", "が", "火", "を", "げ", "た"]).as_deref(), Some("歌|手|が、聖|火|を捧|げ|た。"));
        // Where the times fail, it is a matter for the voices.
        assert_eq!(of("Nothing is known about any of these words here.", &["these"]), None);
        assert_eq!(of("Nothing at all.", &[]), None);
        assert_eq!(in_full("はい、そうです。", &[part(0.0, 7.0, "はい、そうです。")]), None);
    }

    #[test]
    fn goes_by_the_voices_where_the_words_have_no_times() {
        let text = Text {
            parts: vec![part(0.0, 12.0, "始めましょうか？はい、そうしましょう。"), part(12.0, 14.0, "Good idea.")],
            words: vec![part(0.0, 12.0, "始めましょうか？はい、そうしましょう。"), part(12.1, 12.5, "Good"), part(12.6, 13.0, "idea.")],
            ..Default::default()
        };
        let (spoken, by_word) = attribute(&text, &[turn(0.5, 5.0, 1), turn(6.0, 11.5, 2), turn(12.0, 13.2, 1)], &[]);
        assert_eq!(said(&spoken), [(0.5, "1", "始めましょうか？"), (6.0, "2", "はい、そうしましょう。"), (12.1, "1", "Good"), (12.6, "1", "idea.")]);
        assert!(by_word);
    }

    #[test]
    fn cuts_where_somebody_else_goes_on() {
        let text = parts(&[part(0.0, 6.0, "Shall we ship it on Friday? Yes, if the tests are green.")]);
        let (spoken, by_word) = attribute(&text, &[turn(0.0, 2.9, 1), turn(3.1, 6.0, 2)], &[]);
        assert!(!by_word);
        assert_eq!(said(&spoken), [(0.0, "1", "Shall we ship it on Friday?"), (3.1, "2", "Yes, if the tests are green.")]);
        // Also after a comma, if that is where it fits.
        let text = parts(&[part(0.0, 4.4, "All right, that was everything from my side.")]);
        let (spoken, _) = attribute(&text, &[turn(0.0, 0.8, 1), turn(1.0, 4.4, 2)], &[]);
        assert_eq!(said(&spoken), [(0.0, "1", "All right,"), (1.0, "2", "that was everything from my side.")]);
        // A word thrown in is no reason to.
        let text = parts(&[part(0.0, 6.0, "First we fix the timer. Then we release it.")]);
        let (spoken, _) = attribute(&text, &[turn(0.0, 6.0, 1), turn(3.1, 3.5, 2)], &[]);
        assert_eq!(said(&spoken), [(0.0, "1", "First we fix the timer. Then we release it.")]);
    }

    #[test]
    fn begins_when_it_was_said() {
        // The model lets every part begin where the one before it ended.
        let text = parts(&[part(0.0, 3.0, "Who writes it?"), part(3.0, 12.0, "I can do that.")]);
        let turns = [turn(0.2, 3.4, 1), turn(9.0, 11.8, 2)];
        assert_eq!(said(&attribute(&text, &turns, &[]).0), [(0.2, "1", "Who writes it?"), (9.0, "2", "I can do that.")]);
        // With only one person to hear there are no voices, but still the sound.
        let text = parts(&[part(0.0, 9.0, "Quite sure. Nobody will notice that.")]);
        let (spoken, _) = attribute(&text, &[], &[0.1..1.2, 6.0..8.8]);
        assert_eq!(said(&spoken), [(0.1, "?", "Quite sure."), (6.0, "?", "Nobody will notice that.")]);
        // Where nothing was found, it stays as it is.
        assert_eq!(said(&attribute(&text, &[], &[]).0), [(0.0, "?", "Quite sure. Nobody will notice that.")]);
    }

    #[test]
    fn leaves_a_single_sentence_whole() {
        let text = parts(&[part(0.0, 4.0, "Version 0.4 is out.")]);
        let (spoken, _) = attribute(&text, &[turn(0.0, 2.5, 1), turn(2.5, 4.0, 2)], &[]);
        assert_eq!(said(&spoken), [(0.0, "1", "Version 0.4 is out.")]);
    }

    #[test]
    fn finds_clauses() {
        let of = |t: &str| clauses(t).iter().map(|c| (c.text.trim().to_string(), c.ends)).collect::<Vec<_>>();
        assert_eq!(of("Good, at 10:30. Bye"), [("Good,".into(), false), ("at 10:30.".into(), true), ("Bye".into(), false)]);
        // Scripts without spaces.
        assert_eq!(of("はい。そうです。").len(), 2);
        assert!(of(" ").is_empty());
    }
}
