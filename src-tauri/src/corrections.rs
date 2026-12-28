//! Whether somebody put right a word that was misheard. Changing what one wants to say is something
//! else, so only words that sound alike count: "Pria" and "Priya", but not "ten" and "noon".

/// How much two words may differ, for every letter of the longer one.
const APART: f32 = 0.34;
/// Words in a row that are replaced by as many others at most.
const MOST: usize = 3;
/// Longer than any name.
const LONG: usize = 40;

struct Word<'a> {
    /// Without the signs around it.
    core: &'a str,
    /// Whether a sentence begins with it.
    first: bool,
}

fn words(text: &str) -> Vec<Word<'_>> {
    let mut out = vec![];
    for line in text.lines() {
        let mut first = true;
        for word in line.split_whitespace() {
            let core = word.trim_matches(|c: char| !c.is_alphanumeric());
            if !core.is_empty() {
                out.push(Word { core, first });
                first = false;
            }
            first |= word.trim_end_matches(['"', '\'', '”', '’', '»', ')']).ends_with(['.', '!', '?', '…', ':']);
        }
    }
    out
}

/// The one thing that was put right in `typed`, as it was and as it is `now`. `None` when nothing was,
/// or when it is something else that happened.
pub fn corrected(typed: &str, now: &str) -> Option<(String, String)> {
    let (old, new) = (words(typed), words(now));
    let same = |(a, b): &(&Word, &Word)| a.core == b.core;
    let head = old.iter().zip(&new).take_while(same).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(same).count();
    let (a, b) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    if !(1..=MOST).contains(&a.len()) || !(1..=MOST).contains(&b.len()) {
        return None;
    }
    // A word in between that stayed: these are two changes.
    if a.iter().any(|x| b.iter().any(|y| x.core == y.core)) {
        return None;
    }
    let join = |words: &[Word]| words.iter().map(|w| w.core).collect::<Vec<_>>().join(" ");
    let (before, after) = without_ending(join(a), join(b));
    is_misheard(&before, &after, a[0].first).then_some((before, after))
}

/// "Pria's" and "Priya's" are about Pria and Priya. Turkish has "Ahmed'e" and "Ahmet'e".
fn without_ending(before: String, after: String) -> (String, String) {
    fn parts(word: &str) -> Option<(&str, &str)> {
        let (stem, end) = word.rsplit_once(['\'', '’'])?;
        // "can't" isn't about somebody called Can.
        (stem.chars().count() > 1 && (1..=4).contains(&end.chars().count()) && end.chars().all(char::is_alphabetic) && end != "t").then_some((stem, end))
    }
    match (parts(&before), parts(&after)) {
        (Some((a, x)), Some((b, y))) if x == y => (a.into(), b.into()),
        _ => (before, after),
    }
}

fn is_misheard(before: &str, after: &str, first: bool) -> bool {
    let long = |t: &str| t.chars().count() > LONG;
    if long(before) || long(after) || before.chars().chain(after.chars()).any(is_without_spaces) {
        return false;
    }
    let letters = |t: &str| t.chars().filter(|c| c.is_alphabetic()).collect::<String>();
    let digits = |t: &str| t.chars().filter(|c| c.is_numeric()).collect::<String>();
    let (a, b) = (letters(before), letters(after));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let same = a.to_lowercase() == b.to_lowercase();
    // Another number is another number: "v2" and "v3".
    if same && digits(before) != digits(after) {
        return false;
    }
    // "well known" and "well-known".
    let signs = |t: &str| t.chars().any(|c| !c.is_alphanumeric() && c != ' ');
    if a == b && (signs(before) || signs(after)) {
        return false;
    }
    if before.to_lowercase() == after.to_lowercase() {
        // A capital is worth remembering in the middle of a sentence, or in the middle of a word.
        let rest = |t: &str| t.chars().skip(1).collect::<String>();
        return b.chars().any(char::is_uppercase) && !(first && rest(before) == rest(after));
    }
    // "can" and "can't" sound alike, but mean the opposite.
    let not = |t: &str| t.replace('’', "'").to_lowercase().ends_with("n't");
    if not(before) != not(after) {
        return false;
    }
    // Short everyday words are like many others.
    if b.chars().count() < 4 && !b.chars().any(char::is_uppercase) {
        return false;
    }
    let (a, b) = (plain(before), plain(after));
    distance(&a, &b) <= APART * a.len().max(b.len()) as f32
}

/// Scripts in which nobody can tell where a word ends: Chinese, Japanese, Thai, Lao, Burmese and Khmer.
fn is_without_spaces(c: char) -> bool {
    matches!(u32::from(c), 0x0e00..=0x0eff | 0x1000..=0x109f | 0x1780..=0x17ff | 0x3040..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0xff66..=0xff9f | 0x20000..=0x3ffff)
}

/// Letters and digits, small and without what is above or below them.
fn plain(text: &str) -> Vec<char> {
    let mut out = vec![];
    for c in text.chars().flat_map(char::to_lowercase).filter(|c| c.is_alphanumeric()) {
        match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ạ'..='ặ' => out.push('a'),
            'æ' => out.extend(['a', 'e']),
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => out.push('c'),
            'ð' | 'ď' | 'đ' => out.push('d'),
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ẹ'..='ệ' => out.push('e'),
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => out.push('g'),
            'ĥ' | 'ħ' => out.push('h'),
            'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ỉ' | 'ị' => out.push('i'),
            'ĵ' => out.push('j'),
            'ķ' => out.push('k'),
            'ĺ' | 'ļ' | 'ľ' | 'ł' => out.push('l'),
            'ñ' | 'ń' | 'ņ' | 'ň' => out.push('n'),
            'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ơ' | 'ọ'..='ợ' => out.push('o'),
            'œ' => out.extend(['o', 'e']),
            'ŕ' | 'ŗ' | 'ř' => out.push('r'),
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => out.push('s'),
            'ß' => out.extend(['s', 's']),
            'ţ' | 'ť' | 'ŧ' | 'ț' => out.push('t'),
            'þ' => out.extend(['t', 'h']),
            'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' | 'ụ'..='ự' => out.push('u'),
            'ŵ' => out.push('w'),
            'ý' | 'ÿ' | 'ŷ' | 'ỳ'..='ỹ' => out.push('y'),
            'ź' | 'ż' | 'ž' => out.push('z'),
            'ё' => out.push('е'),
            'й' => out.push('и'),
            _ => out.push(c),
        }
    }
    out
}

fn is_vowel(c: char) -> bool {
    "aeiouyаеиоуыэюяαεηιουω".contains(c)
}

/// Letters that are often written for the same sound.
fn is_near(a: char, b: char) -> bool {
    ["ckqg", "szcx", "dt", "bp", "fvw", "mn", "gj", "jy", "сз", "дт", "бп", "вф", "гк", "мн"].iter().any(|group| group.contains(a) && group.contains(b))
}

/// The changes that make one word the other. Vowels weigh less, as they are what is misheard, and the
/// beginning more, as it is what is heard best.
fn distance(a: &[char], b: &[char]) -> f32 {
    let instead = |i: usize, j: usize| match (a[i], b[j]) {
        (x, y) if x == y => 0.0,
        (x, y) if is_near(x, y) => 0.4,
        (x, y) if is_vowel(x) && is_vowel(y) => 0.5,
        _ if i == 0 && j == 0 => 2.0,
        _ => 1.0,
    };
    let extra = |word: &[char], i: usize| match word[i] {
        c if i > 0 && word[i - 1] == c => 0.3,
        c if is_vowel(c) || matches!(c, 'h' | 'w') => 0.5,
        _ if i == 0 => 2.0,
        _ => 1.0,
    };
    let mut row = vec![0.0f32];
    for j in 0..b.len() {
        row.push(row[j] + extra(b, j));
    }
    for i in 0..a.len() {
        let mut next = vec![row[0] + extra(a, i)];
        for j in 0..b.len() {
            next.push((row[j] + instead(i, j)).min(row[j + 1] + extra(a, i)).min(next[j] + extra(b, j)));
        }
        row = next;
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(typed: &str, now: &str) -> Option<(String, String)> {
        corrected(typed, now)
    }

    fn is(typed: &str, now: &str, before: &str, after: &str) {
        assert_eq!(pair(typed, now), Some((before.into(), after.into())), "{typed} → {now}");
    }

    fn none(typed: &str, now: &str) {
        assert_eq!(pair(typed, now), None, "{typed} → {now}");
    }

    #[test]
    fn notices_a_name_put_right() {
        is("Ask Pria about it.", "Ask Priya about it.", "Pria", "Priya");
        is("I asked Klod, and he knew.", "I asked Claude, and he knew.", "Klod", "Claude");
        is("we use cloud code here", "we use Claude Code here", "cloud code", "Claude Code");
        is("Try open ai today", "Try OpenAI today", "open ai", "OpenAI");
        is("Ask chat GBT", "Ask ChatGPT", "chat GBT", "ChatGPT");
        is("Call Jon", "Call John", "Jon", "John");
        is("with Shawn and me", "with Sean and me", "Shawn", "Sean");
        is("Hello Anna!", "Hello Hannah!", "Anna", "Hannah");
        is("(Gonul)", "(Gönül)", "Gonul", "Gönül");
        is("Это Наталия.", "Это Наталья.", "Наталия", "Наталья");
    }

    #[test]
    fn leaves_endings_out() {
        is("This is Pria's desk", "This is Priya's desk", "Pria", "Priya");
        is("Ahmed'e sor", "Ahmet'e sor", "Ahmed", "Ahmet");
        is("Pria’s desk", "Priya’s desk", "Pria", "Priya");
    }

    #[test]
    fn a_capital_counts_where_no_sentence_begins() {
        is("on github today", "on GitHub today", "github", "GitHub");
        is("Github is down", "GitHub is down", "Github", "GitHub");
        is("I met burak", "I met Burak", "burak", "Burak");
        none("hello there", "Hello there");
        none("It works. thanks a lot", "It works. Thanks a lot");
        none("one\ntwo", "one\nTwo");
        none("a Meeting today", "a meeting today");
    }

    #[test]
    fn another_meaning_is_no_correction() {
        none("Let's meet at ten", "Let's meet at noon");
        none("See you Monday", "See you Sunday");
        none("See you Monday", "See you Tuesday");
        none("That is good", "That is great");
        none("I can come", "I can't come");
        none("I will come", "I would come");
        none("he is here", "he was here");
        none("Ask Pria", "Ask Tom");
    }

    #[test]
    fn neither_signs_nor_numbers_count() {
        none("Yes, it is", "Yes it is!");
        none("a well known man", "a well-known man");
        none("its here", "it's here");
        none("at 10 today", "at 11 today");
        none("version v2 is out", "version v3 is out");
        none("three of them", "3 of them");
    }

    #[test]
    fn only_one_thing_may_change() {
        none("Ask Pria", "Ask Pria");
        none("Ask Pria", "Ask");
        none("Ask Pria", "Ask Pria today");
        none("Ask Pria", "Please ask Priya today");
        none("Pria and Klod", "Priya and Claude");
        none("one two three four five", "won too tree for five");
        none("Ask Pria", "Ask Priya Sharma");
        none("", "Priya");
        none("Pria", "");
        none("", "");
    }

    #[test]
    fn needs_spaces_between_words() {
        none("今天天气很好", "今天天汽很好");
        none(&"a".repeat(60), &"a".repeat(61));
    }
}
